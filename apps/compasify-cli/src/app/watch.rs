//! Local source watcher. Changes affect only the selected dev installation;
//! a reset is a one-shot option and is never replayed by a later save.
use super::{Result, cpk, project, upload::Options, wasm_manifest};
use integration_sdk::app_manifest::FILE_NAME;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

type Snapshot = BTreeMap<PathBuf, String>;

fn capture(path: &Path, snapshot: &mut Snapshot, budget: &mut usize, entries: &mut usize) -> Result<()> {
    let meta = path.symlink_metadata()?;
    if *entries >= 2048 || path.components().count() > 16 {
        return Err("too many watched files or directories".into());
    }
    *entries += 1;
    if meta.is_dir() {
        for item in fs::read_dir(path)? {
            capture(&item?.path(), snapshot, budget, entries)?;
        }
    } else if meta.is_file() {
        let data = cpk::read_file(path)?;
        *budget = budget.checked_sub(data.len()).ok_or("dev sources exceed 16 MiB")?;
        snapshot.insert(path.to_owned(), cpk::digest(&data));
    } else {
        return Err("dev inputs must be regular files or directories".into());
    }
    Ok(())
}

fn snapshot() -> Result<Snapshot> {
    let mut result = Snapshot::new();
    let mut entries = 0;
    let mut budget = 16 * 1024 * 1024;
    for file in ["Cargo.toml", "Cargo.lock", FILE_NAME, "src", "migrations", "ui/dist"] {
        let path = Path::new(file);
        if file == "ui/dist" && Path::new("ui").is_symlink() {
            return Err("dev UI directory cannot be a symlink".into());
        }
        match path.symlink_metadata() {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            _ => capture(path, &mut result, &mut budget, &mut entries)?,
        }
    }
    Ok(result)
}

async fn reload(settings: &Options, app: &str, inputs: &Snapshot, serial: &mut i64, initial: bool) -> Result<()> {
    let manifest = wasm_manifest()?;
    if manifest.id != app {
        return Err("app id changed; restart app dev".into());
    }
    // Dev versions are host envelopes. The canonical manifest and Cargo.toml
    // remain a stable semver triple, and unsigned bytes never enter dist/.
    let component = project::build(&manifest)?;
    let archive = cpk::pack_project(Path::new("."), &manifest, &component, None)?;
    if &snapshot()? != inputs {
        return Err("files changed while building; retry with a stable snapshot".into());
    }
    let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    *serial = now.max(serial.checked_add(1).ok_or("dev version overflow")?);
    let version = format!("{}-dev.{}", manifest.version, *serial);
    settings.send(&archive, app, &version, initial && settings.reset).await
}

pub(super) async fn run(args: &[&str]) -> Result<()> {
    let settings = Options::parse(args, true)?;
    if !project::is_project()? {
        return Err("app dev requires a trusted Cargo project".into());
    }
    let id = wasm_manifest()?.id;
    let mut last = snapshot()?;
    let mut serial = 0;
    reload(&settings, &id, &last, &mut serial, true).await?;
    if settings.once {
        return Ok(());
    }
    println!("Watching Rust, manifest, migrations and ui/dist. Stop with Ctrl+C.");
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let current = snapshot()?;
        if current == last {
            continue;
        }
        last = current;
        if let Err(err) = reload(&settings, &id, &last, &mut serial, false).await {
            eprintln!("dev reload not confirmed: {err}. Save again to retry.");
        }
    }
}
