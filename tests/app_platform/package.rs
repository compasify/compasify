//! Synthetic private package, never a deployed or runnable Component.
use super::*;
use app::{actions::apps::packages, jobs::scan_package::ScanPackage};
use base64::{Engine, engine::general_purpose::STANDARD};
use integration_sdk::app_package as cpk;
use laravel::{db, storage};
use serde_json::Value;
use std::fs;

const URL: &str = "/admin/system-apps/packages";

fn build(id: &str, version: &str, pem: &str, component: &[u8]) -> Vec<u8> {
    let root = std::env::temp_dir().join(format!("compasify-cpk-{:032x}", rand::random::<u128>()));
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("ui")).unwrap();
    fs::write(
        root.join("compasify-app.json"),
        json!({"manifest_version":1,"id":id,"version":version,
        "targets":["wasm"],"contract":{"entry":"panel","input":"read","output":"cases"},
        "slot":"issue_detail_panel","capabilities":["issue:read"]})
        .to_string(),
    )
    .unwrap();
    fs::write(root.join(cpk::PANEL), b"export {};").unwrap();
    fs::write(root.join(cpk::COMPONENT), component).unwrap();
    let signed = cpk::pack(&root, Some(pem)).unwrap();
    fs::remove_dir_all(&root).unwrap();
    signed
}

pub(super) fn fixture(id: &str) -> (String, Vec<u8>) {
    let (pem, key) = cpk::generate_key().unwrap();
    (key, build(id, "1.0.0", &pem, cpk::EMPTY_COMPONENT))
}

fn trust(key: &str, publisher: &str) -> Value {
    json!({"action":"trust","public_key":key,"publisher":publisher,"verified":true})
}

fn upload(raw: &[u8]) -> Value {
    json!({"action":"import","cpk":STANDARD.encode(raw)})
}

fn decision(action: &str, app: &str, hash: &str) -> Value {
    json!({"action":action,"app":app,"version":"1.0.0","digest":format!("sha256:{hash}")})
}

async fn send(admin: &User, input: Value) -> laravel::Result<Value> {
    Box::pin(packages::execute(admin, Source::Session, input)).await
}

#[laravel::test]
async fn package_private_only_and_digest_bound_across_ui_cli_worker(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _s3 = storage::fake("s3")?;
    let member = User::factory().create().await?;
    let admin = User::factory().super_admin().create().await?;
    let reviewer = User::factory().super_admin().create().await?;
    let (key, raw) = fixture("notes");
    let digest = cpk::digest(&raw);
    for input in [
        trust(&key, "acme"),
        upload(&raw),
        decision("approve", "notes", &digest),
        decision("deploy", "notes", &digest),
        decision("rollback", "notes", &digest),
    ] {
        app.post(URL).acting_as(&member).json(input).await.assert_forbidden();
    }
    app.assert_database_empty("app_packages").await;
    assert!(send(&admin, upload(&raw)).await.is_err());
    app.post(URL)
        .acting_as(&admin)
        .json(trust(&key, "acme"))
        .await
        .assert_ok();
    assert!(send(&admin, trust(&key, "other")).await.is_err());
    let mut public = upload(&raw);
    public["channel"] = json!("marketplace");
    app.post(URL).acting_as(&admin).json(public).await.assert_status(422);
    app.post(URL).acting_as(&admin).json(upload(&raw)).await.assert_ok();
    let duplicate = Box::pin(packages::execute(&admin, Source::Cli, upload(&raw))).await?;
    assert_eq!(duplicate["state"], "scanned");
    app.assert_database_count("app_packages", 1).await;
    assert!(
        send(&reviewer, decision("approve", "notes", &"0".repeat(64)))
            .await
            .is_err()
    );
    send(&reviewer, decision("approve", "notes", &digest)).await?;
    app.assert_database_has("app_package_audit",json!({"actor":reviewer.id,"action":"approve","outcome":"ok","digest":digest,"channel":"private","publisher":"acme"})).await;
    app.assert_database_has(
        "app_package_audit",
        json!({"source":"worker","actor":admin.id,"action":"scan","outcome":"ok","digest":digest}),
    )
    .await;
    for action in ["deploy", "rollback"] {
        assert!(send(&reviewer, decision(action, "notes", &digest)).await.is_err());
    }
    app.assert_database_missing("app_products", json!({"app":"notes"}))
        .await;
    let disk = storage::disk("local")?;
    let path = format!("app-releases/acme/notes/1.0.0/{digest}.cpk");
    assert_eq!(disk.get(&path).await?.as_ref(), raw.as_slice());
    disk.put(&path, "changed").await?;
    assert!(send(&admin, decision("deploy", "notes", &digest)).await.is_err());
    app.assert_database_has(
        "app_packages",
        json!({"app":"notes","state":"revoked","reason":"verification_failed"}),
    )
    .await;
    assert!(send(&admin, upload(&raw)).await.is_err());
    assert_eq!(disk.get(&path).await?.as_ref(), b"changed");
    Ok(())
}

#[laravel::test]
async fn package_unknown_validator_key_revocation_and_lost_requester(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _s3 = storage::fake("s3")?;
    let admin = User::factory().super_admin().create().await?;
    let reviewer = User::factory().super_admin().create().await?;
    let (pem, key) = cpk::generate_key().unwrap();
    send(&admin, trust(&key, "acme")).await?;
    let mut body = cpk::EMPTY_COMPONENT.to_vec();
    body.extend([0, 1, 0]);
    let raw = build("private-app", "1.0.0", &pem, &body);
    let digest = cpk::digest(&raw);
    assert_eq!(send(&admin, upload(&raw)).await?["state"], "pending");
    assert!(
        send(&reviewer, decision("approve", "private-app", &digest))
            .await
            .is_err()
    );
    let job = ScanPackage {
        actor: admin.id as i64,
        app: "private-app".into(),
        version: "1.0.0".into(),
        digest: digest.clone(),
    };
    let actor = job.actor;
    db::query!("UPDATE app_packages SET requested_by={actor} WHERE digest={digest}")
        .statement()
        .await?;
    db::query!("UPDATE users SET is_super_admin=false WHERE id={actor}")
        .statement()
        .await?;
    assert!(Box::pin(job.handle()).await.is_err());
    app.assert_database_has(
        "app_packages",
        json!({"app":"private-app","state":"pending","reason":"validator_unavailable"}),
    )
    .await;
    send(&reviewer, json!({"action":"revoke","public_key":key})).await?;
    assert!(send(&reviewer, upload(&raw)).await.is_err());
    assert!(send(&reviewer, trust(&key, "acme")).await.is_err());
    app.assert_database_has(
        "app_packages",
        json!({"app":"private-app","state":"revoked","reason":"key_revoked"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn package_owner_reserved_names_rejection_and_new_version(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _s3 = storage::fake("s3")?;
    let admin = User::factory().super_admin().create().await?;
    let (pem, key) = cpk::generate_key().unwrap();
    let (second, other) = cpk::generate_key().unwrap();
    send(&admin, trust(&key, "acme")).await?;
    send(&admin, trust(&other, "other")).await?;
    for id in ["test-cases", "sync-redmine", "dev-github"] {
        assert!(
            send(&admin, upload(&build(id, "1.0.0", &pem, cpk::EMPTY_COMPONENT)))
                .await
                .is_err()
        );
    }
    let raw = build("reports", "1.0.0", &pem, cpk::EMPTY_COMPONENT);
    send(&admin, upload(&raw)).await?;
    assert!(
        send(
            &admin,
            upload(&build("reports", "2.0.0", &second, cpk::EMPTY_COMPONENT))
        )
        .await
        .is_err()
    );
    let mut reject = decision("reject", "reports", &cpk::digest(&raw));
    reject["reason"] = json!("Release notes missing");
    send(&admin, reject).await?;
    assert!(
        send(&admin, decision("approve", "reports", &cpk::digest(&raw)))
            .await
            .is_err()
    );
    send(&admin, upload(&build("reports", "1.0.1", &pem, cpk::EMPTY_COMPONENT))).await?;
    app.assert_database_has(
        "app_packages",
        json!({"app":"reports","version":"1.0.0","reason":"Release notes missing"}),
    )
    .await;
    app.assert_database_has(
        "app_packages",
        json!({"app":"reports","version":"1.0.1","state":"scanned"}),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn package_policy_cli_reuses_catalog_and_requires_active_system_actor(app: Application) -> laravel::Result<()> {
    let admin = User::factory().super_admin().create().await?;
    let actor = admin.email.as_str();
    let install = || {
        app.command_args([
            "app:install-system",
            "sync-redmine",
            "--actor",
            actor,
            "--mode",
            "default",
        ])
    };
    for action in [
        json!({"action":"install_system","app":"sync-redmine","required":false,"auto_enable":false}),
        json!({"action":"withdraw","app":"sync-redmine"}),
        json!({"action":"uninstall_system","app":"sync-redmine","uninstall":true}),
    ] {
        app.post(URL).acting_as(&admin).json(action).await.assert_forbidden();
    }
    install().await.assert_successful();
    app.assert_database_has(
        "app_policies",
        json!({"app":"sync-redmine","mode":"default","actor":admin.id}),
    )
    .await;
    app.command_args([
        "app:uninstall-system",
        "sync-redmine",
        "--actor",
        actor,
        "--keep-installs",
    ])
    .await
    .assert_successful();
    app.assert_database_has(
        "app_package_audit",
        json!({"action":"uninstall_system","app":"sync-redmine","source":"cli","actor":admin.id,"outcome":"ok"}),
    )
    .await;
    let actor_id = admin.id as i64;
    db::query!("UPDATE users SET suspended_at=now() WHERE id={actor_id}")
        .statement()
        .await?;
    install().await.assert_failed();
    Ok(())
}

#[laravel::test]
async fn package_retryable_missing_blob_is_not_a_terminal_digest_change(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _s3 = storage::fake("s3")?;
    let admin = User::factory().super_admin().create().await?;
    let (public, raw) = fixture("retry");
    let hash = cpk::digest(&raw);
    send(&admin, trust(&public, "acme")).await?;
    send(&admin, upload(&raw)).await?;
    send(&admin, decision("approve", "retry", &hash)).await?;
    let disk = storage::disk("local")?;
    let path = format!("app-releases/acme/retry/1.0.0/{hash}.cpk");
    disk.delete(&path).await?;
    assert!(send(&admin, decision("rescan", "retry", &hash)).await.is_err());
    app.assert_database_has("app_packages", json!({"app":"retry","state":"approved"}))
        .await;
    disk.put(&path, raw.as_slice()).await?;
    assert_eq!(send(&admin, upload(&raw)).await?["state"], "approved");
    disk.put(&path, "changed").await?;
    assert!(send(&admin, upload(&raw)).await.is_err());
    app.assert_database_has(
        "app_packages",
        json!({"app":"retry","state":"revoked","reason":"verification_failed"}),
    )
    .await;
    Ok(())
}

fn schema_fixture(pem: &str, version: &str, revisions: &[&str]) -> Vec<u8> {
    let root = std::env::temp_dir().join(format!("cpk-schema-{:032x}", rand::random::<u128>()));
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("migrations")).unwrap();
    let mut history = Vec::new();
    let mut tables = Value::Null;
    for (index, name) in revisions.iter().enumerate() {
        tables =
            json!([{"name":name,"columns":[{"name":"id","data_type":"int64","nullable":false}],"primary_key":["id"]}]);
        let bytes = tables.to_string();
        let n = index + 1;
        fs::write(root.join(format!("migrations/{n}.json")), &bytes).unwrap();
        history.push(json!({"version":n,"digest":cpk::digest(bytes.as_bytes())}));
    }
    let manifest = json!({"manifest_version":1,"id":"schema-history","version":version,
        "targets":["wasm"],"contract":{"entry":"panel","input":"read","output":"cases"},
        "capabilities":["database:read","database:write"],
        "database":{"sdk_version":1,"version":revisions.len(),"tables":tables,"migrations":history}});
    fs::write(root.join("compasify-app.json"), manifest.to_string()).unwrap();
    fs::write(root.join(cpk::COMPONENT), cpk::EMPTY_COMPONENT).unwrap();
    let signed = cpk::pack(&root, Some(pem)).unwrap();
    fs::remove_dir_all(root).unwrap();
    signed
}

#[laravel::test]
async fn package_new_schema_preserves_older_approval_and_rejects_rewriting_history(
    app: Application,
) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _s3 = storage::fake("s3")?;
    let admin = User::factory().super_admin().create().await?;
    let (pem, key) = cpk::generate_key().unwrap();
    send(&admin, trust(&key, "acme")).await?;
    let old = schema_fixture(&pem, "1.0.0", &["cases"]);
    let next = schema_fixture(&pem, "10.0.0", &["cases", "runs"]);
    for (version, raw) in [("1.0.0", &old), ("10.0.0", &next)] {
        send(&admin, upload(raw)).await?;
        let mut pin = decision("approve", "schema-history", &cpk::digest(raw));
        pin["version"] = json!(version);
        send(&admin, pin).await?;
    }
    let changed = schema_fixture(&pem, "11.0.0", &["edited", "runs"]);
    assert!(send(&admin, upload(&changed)).await.is_err());
    assert_eq!(send(&admin, upload(&old)).await?["state"], "approved");
    assert!(
        send(&admin, decision("rollback", "schema-history", &cpk::digest(&old)))
            .await
            .is_err()
    );
    app.assert_database_has(
        "app_packages",
        json!({"app":"schema-history","version":"1.0.0","state":"approved"}),
    )
    .await;
    Ok(())
}
