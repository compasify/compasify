//! Exercise the installed binary from an empty project directory, without Cargo, keys or a service.
use integration_sdk::{
    app_manifest::{AppManifest, Capability, Runtime, Slot},
    app_package as cpk,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Scratch(PathBuf);
impl Scratch {
    fn create() -> Self {
        let root = std::env::temp_dir().join(format!(
            "compasify-new-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
    fn run(&self, args: &[&str], success: bool) -> String {
        let result = Command::new(env!("CARGO_BIN_EXE_compasify-cli"))
            .current_dir(&self.0)
            .env_remove("COMPASIFY_APP_SDK_PATH")
            .env_remove("COMPASIFY_TOKEN")
            .env_remove("COMPASIFY_URL")
            .args(["app", "new"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            result.status.success(),
            success,
            "{args:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        String::from_utf8(result.stdout).unwrap()
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn read(dir: &Path) -> AppManifest {
    let bytes = fs::read(dir.join("compasify-app.json")).unwrap();
    let app = AppManifest::parse(&bytes).unwrap();
    assert_eq!(serde_json::to_vec(&app).unwrap(), bytes);
    app
}

#[test]
fn default_template_is_portable_and_minimal() {
    let root = Scratch::create();
    let output = root.run(&["Bảng Chấm Công"], true);
    assert!(output.starts_with("App id: bang-cham-cong\n"));
    let dir = root.0.join("bang-cham-cong");
    let app = read(&dir);
    assert_eq!(app.targets, [Runtime::Native, Runtime::Wasm]);
    assert_eq!(app.capabilities, [Capability::IssueRead]);
    assert!(app.slot.is_none() && app.database.is_none() && app.outbound.is_empty());
    assert_eq!(app.contract.input, "starter-command-v1");
    let cargo = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("compasify-app-sdk = \"=0.1.0\"") && !cargo.contains("path ="));
    assert!(!dir.join("ui").exists() && !dir.join("migrations").exists());
    for name in [
        "src/lib.rs",
        "tests/contract.rs",
        ".github/workflows/app.yml",
        "README.md",
        ".gitignore",
    ] {
        assert!(dir.join(name).is_file(), "{name}");
    }
    let archive = cpk::pack_project(&dir, &app, cpk::EMPTY_COMPONENT, None).unwrap();
    assert_eq!(cpk::identity(&archive).unwrap().0, "bang-cham-cong");
}

#[test]
fn optional_inputs_are_canonical_and_publisher_is_not_a_trust_claim() {
    let root = Scratch::create();
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/compasify-app-sdk");
    root.run(
        &[
            "Ý tưởng",
            "--publisher",
            "Example \"Team\"",
            "--with-ui",
            "--with-data",
            "--with-http",
            "--sdk-path",
            sdk.to_str().unwrap(),
        ],
        true,
    );
    let dir = root.0.join("y-tuong");
    let app = read(&dir);
    let tables = fs::read(dir.join("migrations/1.json")).unwrap();
    let db = app.database.as_ref().unwrap();
    assert_eq!(db.migrations[0].digest, cpk::digest(&tables));
    assert_eq!(serde_json::to_vec(&db.tables).unwrap(), tables);
    assert_eq!(app.slot, Some(Slot::IssueDetailPanel));
    assert!(app.capabilities.contains(&Capability::HttpOutbound));
    assert_eq!(app.outbound.len(), 1);
    assert!(app.secrets.is_empty());
    assert!(dir.join(".cargo/config.toml").is_file() && dir.join("ui/dist/panel.js").is_file());
    assert!(
        fs::read_to_string(dir.join("Cargo.toml"))
            .unwrap()
            .contains("publisher = \"Example \\\"Team\\\"\"")
    );
    let (secret, _) = cpk::generate_key().unwrap();
    let archive = cpk::pack_project(&dir, &app, cpk::EMPTY_COMPONENT, Some(&secret)).unwrap();
    let checked = cpk::verify(&archive).unwrap();
    assert_eq!(checked.manifest, app);
    assert!(checked.panel.is_some());
    assert_eq!(checked.migrations, [tables]);
}

#[test]
fn native_only_is_not_packageable() {
    let root = Scratch::create();
    root.run(&["catalogue", "--native-only"], true);
    let dir = root.0.join("catalogue");
    let app = read(&dir);
    assert_eq!(app.targets, [Runtime::Native]);
    assert!(
        !fs::read_to_string(dir.join(".github/workflows/app.yml"))
            .unwrap()
            .contains("wasm32-wasip2")
    );
    assert!(cpk::pack_project(&dir, &app, cpk::EMPTY_COMPONENT, None).is_err());
}

#[test]
fn invalid_names_options_and_existing_paths_fail_before_writing() {
    let root = Scratch::create();
    for name in [
        "Compasify",
        "Test Cases",
        "SYNC GitHub",
        "native-apps",
        "COM1",
        "-option",
        "",
        "22 rooms",
        "a/b",
        "hello\\test",
        &"a".repeat(65),
    ] {
        root.run(&[name], false);
    }
    root.run(&["new-app", "--with-ui", "--with-ui"], false);
    root.run(&["new-app", "--publisher"], false);
    root.run(&["new-app", "--invalid"], false);
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 0);
    let existing = root.0.join("bang-cham-cong");
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("Cargo.toml"), "preserve").unwrap();
    root.run(&["Bảng Chấm Công"], false);
    assert_eq!(fs::read_to_string(existing.join("Cargo.toml")).unwrap(), "preserve");
    assert_eq!(fs::read_dir(existing).unwrap().count(), 1);
}
