use super::*;
use serde_json::json;

fn fixture() -> Files {
    let manifest = AppManifest::parse(
        &serde_json::to_vec(&json!({
            "manifest_version":1,"id":"acme-app","version":"1.0.0","targets":["wasm"],
            "contract":{"entry":"panel","input":"request","output":"response"},
            "slot":"issue_detail_panel","capabilities":["issue:read"]
        }))
        .unwrap(),
    )
    .unwrap();
    Files::from([
        (FILE_NAME.into(), serde_json::to_vec(&manifest).unwrap()),
        (COMPONENT.into(), EMPTY_COMPONENT.into()),
        (PANEL.into(), b"export {};".to_vec()),
    ])
}

#[test]
fn reproducible_signed_inventory_without_runtime_claims() {
    let (pem, key) = generate_key().unwrap();
    let unsigned = zip::encode(&fixture()).unwrap();
    assert!(verify(&unsigned).is_err());
    let bytes = sign(&unsigned, &pem).unwrap();
    assert_eq!(bytes, seal(fixture(), &pem).unwrap());
    let result = verify(&bytes).unwrap();
    assert_eq!(result.digest, digest(&bytes));
    assert_eq!(result.public_key, key);
    assert!(result.empty_component);
    assert!(sign(&bytes, &pem).is_err());
    let mut changed = zip::decode(&bytes).unwrap();
    changed.get_mut(PANEL).unwrap().push(b' ');
    assert!(matches!(verify(&zip::encode(&changed).unwrap()), Err(Signature)));
    let mut other = fixture();
    other.get_mut(COMPONENT).unwrap().extend([0, 1, 0]);
    assert!(!verify(&seal(other, &pem).unwrap()).unwrap().empty_component);
}

#[test]
fn canonical_headers_and_explicit_paths_only() {
    let (pem, _) = generate_key().unwrap();
    let canonical = seal(fixture(), &pem).unwrap();
    for at in [0, 8, 26, canonical.len() - 25, canonical.len() - 1] {
        let mut changed = canonical.clone();
        changed[at] ^= 1;
        assert!(verify(&changed).is_err());
    }
    for name in [
        "../outside",
        "ui\\panel.js",
        "UI/panel.js",
        "extra.txt",
        "/absolute",
        "secret.env",
    ] {
        let mut input = fixture();
        input.insert(name.into(), vec![1]);
        assert!(seal(input, &pem).is_err());
    }
    let mut secret = fixture();
    secret.insert(PANEL.into(), pem.as_bytes().into());
    assert!(seal(secret, &pem).is_err());
    assert!(verify(&vec![0; MAX_BYTES + 1]).is_err());
    let too_many = (0..=MAX_FILES).map(|n| (n.to_string(), vec![0])).collect();
    assert!(zip::encode(&too_many).is_err());
}

#[test]
fn declarative_snapshots_match_signed_manifest_and_each_migration() {
    let mut input = fixture();
    let mut spec: serde_json::Value = serde_json::from_slice(&input[FILE_NAME]).unwrap();
    let tables = json!([{"name":"cases","columns":[{"name":"issue","data_type":"int64","nullable":false,"reference":"issue"}],"primary_key":["issue"]}]);
    let bytes = serde_json::to_vec(&tables).unwrap();
    spec["database"] =
        json!({"sdk_version":1,"version":1,"migrations":[{"version":1,"digest":digest(&bytes)}],"tables":tables});
    spec["capabilities"] = json!(["issue:read", "database:read", "database:write"]);
    let raw = serde_json::to_vec(&AppManifest::parse(&serde_json::to_vec(&spec).unwrap()).unwrap()).unwrap();
    input.insert(FILE_NAME.into(), raw);
    assert!(manifest(&input).is_err());
    input.insert("migrations/1.json".into(), bytes);
    manifest(&input).unwrap();
    input.get_mut("migrations/1.json").unwrap().push(b' ');
    assert!(manifest(&input).is_err());
    spec["database"]["tables"][0]["indexes"] = json!([["missing"]]);
    assert!(AppManifest::parse(&serde_json::to_vec(&spec).unwrap()).is_err());
}

#[test]
fn unsigned_files_reserve_the_signature_and_zip_overhead() {
    let mut files = fixture();
    let available = MAX_BYTES - zip::encode(&files).unwrap().len();
    files.insert(PANEL.into(), vec![b' '; available]);
    assert!(zip::encode(&files).is_ok());
    assert!(matches!(unsigned(files), Err(Limit)));
    assert!(!valid_public_key(&"0".repeat(64)));
    let mut files = fixture();
    let tables =
        json!([{"name":"cases","columns":[{"name":"id","data_type":"int64","nullable":false}],"primary_key":["id"]}]);
    let bytes = serde_json::to_vec(&tables).unwrap();
    let mut spec: serde_json::Value = serde_json::from_slice(&files[FILE_NAME]).unwrap();
    spec["capabilities"] = json!(["issue:read", "database:read", "database:write"]);
    let migrations = (1..=MAX_FILES - 3)
        .map(|version| {
            files.insert(format!("migrations/{version}.json"), bytes.clone());
            json!({"version":version,"digest":digest(&bytes)})
        })
        .collect::<Vec<_>>();
    spec["database"] = json!({"sdk_version":1,"version":migrations.len(),"migrations":migrations,"tables":tables});
    let spec = AppManifest::parse(&serde_json::to_vec(&spec).unwrap()).unwrap();
    files.insert(FILE_NAME.into(), serde_json::to_vec(&spec).unwrap());
    assert!(zip::encode(&files).is_ok());
    assert!(matches!(unsigned(files), Err(Limit)));
}

#[test]
fn source_build_uses_dist_panel_and_exact_compiler_bytes_only() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("cpk-project-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(root.join("ui/dist")).unwrap();
    let mut app = AppManifest::parse(&fixture()[FILE_NAME]).unwrap();
    app.targets = vec![Runtime::Native, Runtime::Wasm];
    fs::write(root.join(FILE_NAME), serde_json::to_vec(&app).unwrap()).unwrap();
    fs::write(root.join(PANEL), b"old").unwrap();
    fs::write(root.join("ui/dist/panel.js"), b"export {};").unwrap();
    fs::write(root.join(COMPONENT), b"stale").unwrap();
    let (pem, _) = generate_key().unwrap();
    let bytes = pack_project(&root, &app, EMPTY_COMPONENT, Some(&pem)).unwrap();
    let checked = verify(&bytes).unwrap();
    assert_eq!(checked.component, EMPTY_COMPONENT);
    assert_eq!(checked.panel.unwrap(), b"export {};");
    assert_eq!(checked.manifest, app);
    assert_eq!(bytes, pack_project(&root, &app, EMPTY_COMPONENT, Some(&pem)).unwrap());
    let mut changed = app.clone();
    changed.version = "1.1.0".into();
    assert!(pack_project(&root, &changed, EMPTY_COMPONENT, None).is_err());
    app.targets = vec![Runtime::Native];
    fs::write(root.join(FILE_NAME), serde_json::to_vec(&app).unwrap()).unwrap();
    assert!(matches!(
        pack_project(&root, &app, EMPTY_COMPONENT, None),
        Err(NativeOnly)
    ));
    assert!(matches!(pack(&root, None), Err(NativeOnly)));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn dev_intake_is_disjoint_from_signed_packages_and_needs_an_actual_component() {
    let mut files = fixture();
    assert!(development(&zip::encode(&files).unwrap()).is_err());
    files.get_mut(COMPONENT).unwrap().extend([0, 1, 0]);
    let bytes = unsigned(files.clone()).unwrap();
    let parsed = development(&bytes).unwrap();
    assert_eq!(parsed.manifest.id, "acme-app");
    assert_eq!(parsed.component, files[COMPONENT]);
    assert_eq!(parsed.digest, digest(&bytes));
    assert!(verify(&bytes).is_err());
    let (pem, _) = generate_key().unwrap();
    assert!(development(&sign(&bytes, &pem).unwrap()).is_err());
    files.remove(PANEL);
    assert!(development(&zip::encode(&files).unwrap()).is_err());
}
