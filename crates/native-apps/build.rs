//! Even a direct cargo build must not reuse a stale digest or silently
//! ignore an added app. Do not run Node or invoke Cargo from build.rs.
use sha2::{Digest, Sha256};
use std::{fmt::Write, fs, path::Path};

const HINT: &str = "run node scripts/native-apps-sync.mjs before building";

fn add(hasher: &mut Sha256, base: &Path, file: &str) {
    let path = base.join(file);
    let meta = path.symlink_metadata().expect(HINT);
    if meta.is_dir() {
        let mut paths = fs::read_dir(&path)
            .expect(HINT)
            .map(|entry| entry.expect(HINT).file_name().into_string().expect(HINT))
            .collect::<Vec<_>>();
        paths.sort();
        for name in paths {
            add(hasher, base, &format!("{file}/{name}"));
        }
    } else {
        assert!(meta.is_file() && meta.len() <= 4 * 1024 * 1024, "{HINT}");
        let bytes = fs::read(&path).expect(HINT);
        hasher.update(format!("{file}\0{}\0", bytes.len()));
        hasher.update(bytes);
    }
}

fn main() {
    // Watch only the registry inputs and each registered native app's release files.
    // Watching `..` (`crates/`) recursively rebuilds `native-apps` (and its downstream
    // crates) on every edit to unrelated workspace crates.
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=inputs.rs");
    println!("cargo::rerun-if-changed=../../Cargo.toml");
    println!("cargo::rerun-if-changed=../../scripts/native-apps-sync.mjs");
    let inputs: &[(&str, &str)] = include!("inputs.rs");
    let mut found = 0;
    for entry in fs::read_dir("..").expect(HINT) {
        let entry = entry.expect(HINT);
        assert!(!entry.file_type().expect(HINT).is_symlink(), "{HINT}");
        let dir = entry.path();
        if !dir.join("compasify-app.json").exists() {
            continue;
        }
        let name = entry.file_name().into_string().expect(HINT);
        let (_, expected) = inputs.iter().find(|(n, _)| **n == name).expect(HINT);
        assert!(!dir.join("build.rs").exists(), "{HINT}");
        assert!(!dir.join("ui").is_symlink(), "{HINT}");
        let mut hasher = Sha256::new();
        for file in ["Cargo.toml", "compasify-app.json", "src", "migrations", "ui/dist"] {
            if dir.join(file).exists() {
                println!("cargo::rerun-if-changed=../{name}/{file}");
                add(&mut hasher, &dir, file);
            }
        }
        let mut actual = String::with_capacity(64);
        for byte in hasher.finalize() {
            write!(&mut actual, "{byte:02x}").expect(HINT);
        }
        assert_eq!(actual, *expected, "{HINT}");
        found += 1;
    }
    assert_eq!(found, inputs.len(), "{HINT}");
}
