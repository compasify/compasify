//! Never extract arbitrary paths. Developer builds use fixed, declared paths
//! only. Server directory intake additionally requires an exact signed tree.
use super::*;
use cap_std::{ambient_authority, fs::Dir};
use std::{io::Read, path::Path};

fn directory(path: &Path) -> Result<Dir> {
    if !path.symlink_metadata()?.is_dir() {
        return Err(Content);
    }
    Ok(Dir::open_ambient_dir(path, ambient_authority())?)
}

fn read(dir: &Dir, path: &Path, remaining: &mut usize) -> Result<Vec<u8>> {
    if !dir.symlink_metadata(path)?.is_file() {
        return Err(Content);
    }
    let file = dir.open(path)?;
    let info = file.metadata()?;
    if !info.is_file() || info.len() > *remaining as u64 {
        return Err(Limit);
    }
    #[cfg(unix)]
    {
        use cap_std::fs::MetadataExt;
        if info.nlink() != 1 {
            return Err(Content);
        }
    }
    let mut bytes = Vec::new();
    file.take(*remaining as u64 + 1).read_to_end(&mut bytes)?;
    *remaining = remaining.checked_sub(bytes.len()).ok_or(Limit)?;
    Ok(bytes)
}

pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    let name = path.file_name().ok_or(Content)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut budget = MAX_BYTES;
    read(&directory(parent)?, Path::new(name), &mut budget)
}

fn source(path: &Path, signed: bool, built: Option<(&AppManifest, &[u8])>) -> Result<Files> {
    let dir = directory(path)?;
    let mut budget = MAX_BYTES;
    let mut files = Files::new();
    let raw = read(&dir, Path::new(FILE_NAME), &mut budget)?;
    let spec = AppManifest::parse(&raw).map_err(|_| Schema)?;
    if !spec.targets.contains(&Runtime::Wasm) {
        return Err(NativeOnly);
    }
    let canonical = serde_json::to_vec(&spec).map_err(|_| Schema)?;
    if signed && canonical != raw {
        return Err(Schema);
    }
    files.insert(FILE_NAME.into(), canonical);
    let mut paths = Vec::new();
    if let Some((expected, component)) = built {
        if *expected != spec || signed {
            return Err(Schema);
        }
        budget = budget.checked_sub(component.len()).ok_or(Limit)?;
        files.insert(COMPONENT.to_owned(), component.to_vec());
    } else {
        paths.push(COMPONENT.to_owned());
    }
    if signed {
        paths.push(SIGNATURE.into());
    }
    if spec.slot.is_some() {
        paths.push(PANEL.into());
    }
    if let Some(db) = spec.database {
        for m in db.migrations {
            paths.push(format!("migrations/{}.json", m.version));
        }
    }
    if paths.len() + files.len() > MAX_FILES {
        return Err(Limit);
    }
    let mut dirs = BTreeSet::new();
    for name in paths {
        if let Some((folder, _)) = name.split_once('/') {
            if !dir.symlink_metadata(folder)?.is_dir() {
                return Err(Content);
            }
            dirs.insert(folder.to_owned());
        }
        // Project builds embed identical bytes in native and CPK1. The archive path
        // remains ui/panel.js for compatibility with signed output-only directories.
        let input = if built.is_some() && name == PANEL {
            if !dir.symlink_metadata("ui/dist")?.is_dir() {
                return Err(Content);
            }
            "ui/dist/panel.js"
        } else {
            &name
        };
        let bytes = read(&dir, Path::new(input), &mut budget)?;
        files.insert(name, bytes);
    }
    if signed {
        for entry in dir.entries()? {
            let name = entry?.file_name().into_string().map_err(|_| Content)?;
            if !dirs.contains(&name) && !files.contains_key(&name) {
                return Err(Content);
            }
        }
        for folder in dirs {
            for entry in dir.read_dir(&folder)? {
                let name = entry?.file_name().into_string().map_err(|_| Content)?;
                if !files.contains_key(&format!("{folder}/{name}")) {
                    return Err(Content);
                }
            }
        }
    }
    Ok(files)
}

pub fn pack(path: &Path, key: Option<&str>) -> Result<Vec<u8>> {
    encode_source(source(path, false, None)?, key)
}

/// Package a verified project selection, using the Component emitted by Cargo
/// rather than an independent, possibly stale file in the project directory.
pub fn pack_project(path: &Path, expected: &AppManifest, component: &[u8], key: Option<&str>) -> Result<Vec<u8>> {
    encode_source(source(path, false, Some((expected, component)))?, key)
}

fn encode_source(files: Files, key: Option<&str>) -> Result<Vec<u8>> {
    match key {
        Some(pem) => seal(files, pem),
        None => unsigned(files),
    }
}

pub fn import_path(path: &Path) -> Result<Vec<u8>> {
    let bytes = if path.symlink_metadata()?.is_dir() {
        zip::encode(&source(path, true, None)?)?
    } else {
        if path.extension().and_then(|s| s.to_str()) != Some("cpk") {
            return Err(Content);
        }
        read_file(path)?
    };
    verify(&bytes)?;
    Ok(bytes)
}
