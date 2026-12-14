use integration_sdk::app_package::{self as cpk, EMPTY_COMPONENT};
use std::{fs, path::Path, process::Command};

fn run(root: &Path, args: &[&str], success: bool) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_compasify-cli"))
        .current_dir(root)
        .arg("app")
        .args(args)
        .env_remove("COMPASIFY_URL")
        .env_remove("COMPASIFY_TOKEN")
        .output()
        .unwrap();
    assert_eq!(
        output.status.success(),
        success,
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn package_round_trip_in_new_directory_with_local_key() {
    let root = std::env::temp_dir().join(format!(
        "cpk-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("compasify-app.json"),r#"{"manifest_version":1,"id":"notes","version":"1.0.0","targets":["wasm"],"contract":{"entry":"notes","input":"read","output":"text"},"capabilities":["issue:read"]}"#).unwrap();
    fs::write(root.join("component.wasm"), EMPTY_COMPONENT).unwrap();
    let public = run(&root, &["keygen", "test.pem"], true);
    let public = public.split_whitespace().last().unwrap();
    run(&root, &["keygen", "test.pem"], false);
    run(&root, &["pack"], true);
    let dist = "dist/notes-1.0.0.cpk";
    run(&root, &["verify", dist], false);
    run(&root, &["sign", dist, "--key", "test.pem", "--out", "signed.cpk"], true);
    run(&root, &["verify", "signed.cpk", "--public-key", public], true);
    run(&root, &["verify", "signed.cpk", "--public-key", &"0".repeat(64)], false);
    let bytes = cpk::import_path(&root.join("signed.cpk")).unwrap();
    fs::remove_file(root.join(dist)).unwrap();
    run(&root, &["pack", "--sign", "test.pem"], true);
    assert_eq!(bytes, cpk::import_path(&root.join(dist)).unwrap());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join(dist), root.join("link.cpk")).unwrap();
        assert!(cpk::import_path(&root.join("link.cpk")).is_err());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn native_only_refused_before_build_or_signing() {
    let root = std::env::temp_dir().join(format!("cpk-native-only-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("compasify-app.json"),br#"{"manifest_version":1,"id":"notes","version":"1.0.0","targets":["native"],"contract":{"entry":"notes","input":"read","output":"text"},"capabilities":["issue:read"]}"#).unwrap();
    for args in [&["pack", "--sign", "missing.pem"][..], &["test", "--wasm"]] {
        let output = Command::new(env!("CARGO_BIN_EXE_compasify-cli"))
            .current_dir(&root)
            .arg("app")
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("native-only"));
    }
    assert!(!root.join("dist").exists());
    fs::remove_dir_all(root).unwrap();
}
