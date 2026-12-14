//! These fixtures use temporary package directories and private test databases only.
use super::*;
use app::actions::apps::wasm;
use integration_sdk::app_package as cpk;
use laravel::db;
use std::fs;

fn package(version: u32, component: &[u8], key: &str) -> Vec<u8> {
    let root = std::env::temp_dir().join(format!("test-cases-{:032x}", rand::random::<u128>()));
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("ui")).unwrap();
    fs::create_dir(root.join("migrations")).unwrap();
    let manifest = if version == 1 {
        include_bytes!("../../crates/test-cases/compasify-app.json").as_slice()
    } else {
        include_bytes!("../../crates/test-cases/compasify-app-v2.json").as_slice()
    };
    fs::write(root.join("compasify-app.json"), manifest).unwrap();
    fs::write(
        root.join("migrations/1.json"),
        include_bytes!("../../crates/test-cases/migrations/1.json"),
    )
    .unwrap();
    if version == 2 {
        fs::write(
            root.join("migrations/2.json"),
            include_bytes!("../../crates/test-cases/migrations/2.json"),
        )
        .unwrap();
    }
    fs::write(
        root.join(cpk::PANEL),
        include_bytes!("../../crates/test-cases/ui/panel.js"),
    )
    .unwrap();
    fs::write(root.join(cpk::COMPONENT), component).unwrap();
    let result = cpk::pack(&root, Some(key));
    fs::remove_dir_all(&root).unwrap();
    result.unwrap()
}

#[test]
fn wasm_profile_packages_preserve_signed_snapshots_and_ui_bytes() {
    let (pem, key) = cpk::generate_key().unwrap();
    let mut history = Vec::new();
    for v in [1, 2] {
        let bytes = package(v, cpk::EMPTY_COMPONENT, &pem);
        let artifact = cpk::verify(&bytes).unwrap();
        assert!(artifact.empty_component);
        assert_eq!(artifact.public_key, key);
        assert_eq!(artifact.digest, cpk::digest(&bytes));
        assert_eq!(artifact.component, cpk::EMPTY_COMPONENT);
        assert_eq!(
            artifact.panel.as_deref(),
            Some(include_bytes!("../../crates/test-cases/ui/panel.js").as_slice())
        );
        assert!(artifact.migrations.starts_with(&history));
        assert_eq!(artifact.migrations.len(), v as usize);
        history = artifact.migrations;
    }
}

#[laravel::test]
async fn wasm_no_implicit_schema_or_installation(_app: Application) -> laravel::Result<()> {
    let actor = User::factory().super_admin().create().await?;
    for table in [
        "app_wasm_frames",
        "app_wasm_schemas",
        "app_wasm_migrations",
        "app_wasm_receipts",
        "app_wasm_restore_checks",
    ] {
        let count = db::default_connection()?
            .query(db::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
            .scalar::<i64>()
            .await?;
        assert_eq!(count, Some(0));
    }
    assert!(Box::pin(wasm::retention(&actor, 1)).await.is_err());
    assert!(Box::pin(wasm::asset(&"0".repeat(64))).await.is_err());
    assert!(Box::pin(wasm::invoke(&actor, json!({"installation":1}))).await.is_err());
    #[cfg(not(feature = "wasm-apps"))]
    {
        assert!(!wasm::enabled());
        assert!(
            Box::pin(wasm::open(&actor, 1, "https://panel.example"))
                .await?
                .is_null()
        );
    }
    Ok(())
}

#[cfg(feature = "wasm-apps")]
mod enabled {
    use super::*;
    use app::{
        actions::apps::{catalog, packages},
        models::IssueType,
    };
    use base64::{Engine, engine::general_purpose::STANDARD};
    use laravel::storage;
    use serde_json::Value;

    async fn provision() -> laravel::Result<()> {
        assert_eq!(std::env::var("APP_ENV").as_deref(), Ok("testing"));
        assert_eq!(std::env::var("COMPASIFY_WASM_DB_TEST").as_deref(), Ok("1"));
        let connection = db::default_connection()?;
        let laravel::config::database::Source::Url(base) = &connection.configuration().source else {
            panic!("requires isolated PostgreSQL test URL")
        };
        let base = url::Url::parse(base).expect("database URL");
        assert!(matches!(base.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")));
        let prefix = format!("{}_", base.path().trim_start_matches('/'));
        let slot = db::query!("SELECT current_database()::text")
            .scalar::<String>()
            .await?
            .unwrap();
        assert!(slot.strip_prefix(&prefix).is_some_and(|s| s.parse::<u32>().is_ok()));
        assert_eq!(
            db::query!("SELECT rolsuper AND inet_server_addr() IN ('127.0.0.1'::inet,'::1'::inet) FROM pg_roles WHERE rolname=current_user")
                .scalar::<bool>()
                .await?,
            Some(true)
        );
        let store = db::query!("SELECT id::text FROM app_package_store WHERE singleton")
            .scalar::<String>()
            .await?
            .unwrap();
        let digest = cpk::digest(format!("compasify:wasm:v1:{store}:compasify:test-cases").as_bytes());
        let schema = format!("app_{}", &digest[..40]);
        for suffix in ["owner", "reader", "writer"] {
            // New NOLOGIN fixture roles exist only within the rollback-only
            // test transaction; do not reuse existing roles or grant logins.
            let sql = format!(
                "CREATE ROLE {schema}_{suffix} NOLOGIN NOINHERIT NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS"
            );
            connection.query(db::AssertSqlSafe(sql)).statement().await?;
        }
        Ok(())
    }

    async fn system(admin: &User, change: Value) -> laravel::Result<()> {
        let revision = db::query!("SELECT revision FROM app_products WHERE app='test-cases'")
            .scalar::<i64>()
            .await?
            .unwrap();
        let input = serde_json::from_value(json!({"app":"test-cases","revision":revision,"change":change})).unwrap();
        Box::pin(catalog::system(admin, input)).await
    }

    async fn view(owner: &User, p: &Project) -> laravel::Result<Value> {
        let catalog = Box::pin(catalog::tenant_catalog(
            owner,
            Scope {
                organization_id: p.organization_id,
                project_id: Some(p.id),
            },
        ))
        .await?;
        Ok(catalog["apps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["app"] == "test-cases")
            .unwrap()
            .clone())
    }

    async fn change(owner: &User, p: &Project, change: Value) -> laravel::Result<()> {
        let row = view(owner, p).await?;
        let input = serde_json::from_value(json!({"app":"test-cases","organization_id":p.organization_id,
            "project_id":p.id,"catalog_revision":row["catalog_revision"],"revision":row["revision"],
            "org_revision":row["org_revision"],"change":change}))
        .unwrap();
        Box::pin(catalog::tenant(owner, p.organization_id, input)).await
    }

    async fn org_change(owner: &User, org: u64, change: Value) -> laravel::Result<Value> {
        let catalog = Box::pin(catalog::tenant_catalog(
            owner,
            Scope {
                organization_id: org,
                project_id: None,
            },
        ))
        .await?;
        let row = catalog["apps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["app"] == "test-cases")
            .unwrap();
        if !change.is_null() {
            let input=serde_json::from_value(json!({"app":"test-cases","organization_id":org,"project_id":null,
                "catalog_revision":row["catalog_revision"],"revision":row["revision"],"org_revision":row["org_revision"],
                "change":change})).unwrap();
            Box::pin(catalog::tenant(owner, org, input)).await?;
        }
        Ok(row.clone())
    }

    async fn deploy(admin: &User, pem: &str, component: &[u8], v: u32) -> laravel::Result<i64> {
        let blob = package(v, component, pem);
        let digest = cpk::digest(&blob);
        let decision = |action: &str| json!({"app":"test-cases","version":format!("{v}.0.0"),"action":action,"digest":format!("sha256:{digest}")});
        let result = Box::pin(packages::execute(
            admin,
            Source::Session,
            json!({"action":"import","cpk":STANDARD.encode(blob)}),
        ))
        .await?;
        assert_eq!(result["state"], "scanned");
        Box::pin(packages::execute(admin, Source::Session, decision("approve"))).await?;
        assert!(
            Box::pin(packages::execute(admin, Source::Session, decision("deploy")))
                .await
                .is_err()
        );
        // Synthetic admission marker only, not a physical backup rehearsal.
        let marker = cpk::digest(b"isolated app platform fixture");
        db::query!(
            "INSERT INTO app_wasm_restore_checks(digest,backup_sha256,restored_sha256)
            VALUES({digest},{marker},{marker})"
        )
        .statement()
        .await?;
        let first = Box::pin(packages::execute(admin, Source::Cli, decision("deploy"))).await?;
        let second = Box::pin(packages::execute(admin, Source::Session, decision("deploy"))).await?;
        assert_eq!(first, second);
        Ok(first["release"].as_i64().unwrap())
    }

    async fn setup(app: &Application, owner: &User, org: u64, key: &str) -> laravel::Result<(Project, i64)> {
        app.post("/projects")
            .acting_as(owner)
            .json(json!({"key":key,"name":key,"template":"scrum"}))
            .await
            .assert_redirect();
        let p = Project::first_where(Project::organization_id.eq(org) & Project::key.eq(key))
            .await?
            .unwrap();
        let task = IssueType::first_where(IssueType::organization_id.eq(org) & IssueType::slug.eq("task"))
            .await?
            .unwrap();
        let issue: Value = app
            .post(format!("/projects/{}/issues", p.id))
            .acting_as(owner)
            .json(json!({"issue_type_id":task.id,"summary":"Test Cases scope"}))
            .await
            .assert_created()
            .json();
        change(owner, &p, json!({"action":"install"})).await?;
        assert_eq!(view(owner, &p).await?["binding"]["enabled"], false);
        change(
            owner,
            &p,
            json!({"action":"configure","settings":{"config":{},"secrets":{},"activate_required":false,
            "grants":["issue:read","issue:write","database:read","database:write"]}}),
        )
        .await?;
        change(owner, &p, json!({"action":"enable"})).await?;
        Ok((p, issue["id"].as_i64().unwrap()))
    }

    fn rpc(s: &Value, command: Value) -> Value {
        let key = format!("{:032x}", rand::random::<u128>());
        let key = format!(
            "{}-{}-{}-{}-{}",
            &key[..8],
            &key[8..12],
            &key[12..16],
            &key[16..20],
            &key[20..]
        );
        json!({"issue_id":s["issue_id"],"generation":s["generation"],"installation":s["installation"],
            "nonce":s["nonce"],"operation_key":key,"command":command})
    }

    #[laravel::test(app=app::testing::create)]
    async fn wasm_component_deploy_upgrade_rollback_and_scoped_replay(app: Application) -> laravel::Result<()> {
        assert!(
            wasm::enabled(),
            "Opt in only in the isolated test profile documented in app-packages.md"
        );
        provision().await?;
        let component =
            fs::read(std::env::var("COMPASIFY_TEST_COMPONENT").expect("build the Rust test-cases component first"))
                .unwrap();
        let _local = storage::fake("local")?;
        let _s3 = storage::fake("s3")?;
        let admin = User::factory().super_admin().create().await?;
        let owner = User::factory().create().await?;
        let org = create_organization_with_defaults(&owner, "Cases testing", None).await?;
        let (pem, key) = cpk::generate_key().unwrap();
        Box::pin(packages::execute(
            &admin,
            Source::Session,
            json!({"action":"trust","verified":true,"public_key":key,"publisher":"compasify"}),
        ))
        .await?;
        let first = Box::pin(deploy(&admin, &pem, &component, 1)).await?;
        Box::pin(system(&admin, json!({"action":"distribute","release":first}))).await?;
        let (a, ia) = Box::pin(setup(&app, &owner, org.id, "CASEA")).await?;
        let (b, ib) = Box::pin(setup(&app, &owner, org.id, "CASEB")).await?;
        let panel = "https://panel.example";
        let sa = Box::pin(wasm::open(&owner, ia, panel)).await?;
        let sb = Box::pin(wasm::open(&owner, ib, panel)).await?;
        let padded = rpc(&sa, json!({"kind":"create","title":" padded "}));
        assert!(Box::pin(wasm::invoke(&owner, padded)).await.is_err());
        let create = rpc(&sa, json!({"kind":"create","title":"Only A"}));
        let inserted = Box::pin(wasm::invoke(&owner, create.clone())).await?;
        assert_eq!(inserted["cases"][0]["title"], "Only A");
        assert_eq!(inserted, Box::pin(wasm::invoke(&owner, create.clone())).await?);
        let mut mismatch = create.clone();
        mismatch["command"]["title"] = json!("Changed");
        assert!(Box::pin(wasm::invoke(&owner, mismatch)).await.is_err());
        assert_eq!(
            db::query!(
                "SELECT count(*) FROM app_runs WHERE app='test-cases' AND status='error' AND elapsed_ms IS NOT NULL"
            )
            .scalar::<i64>()
            .await?,
            Some(1)
        );
        let mut stale = create;
        stale["issue_id"] = json!(ib);
        assert!(Box::pin(wasm::invoke(&owner, stale)).await.is_err());
        let list_b = rpc(&sb, json!({"kind":"list"}));
        assert_eq!(
            Box::pin(wasm::invoke(&owner, list_b.clone())).await?["cases"],
            json!([])
        );
        let case_id = &inserted["cases"][0]["id"];
        let run = rpc(
            &sa,
            json!({"kind":"run","id":case_id,"result":"failed","note":"first attempt"}),
        );
        assert_eq!(
            Box::pin(wasm::invoke(&owner, run)).await?["cases"][0]["status"],
            "failed"
        );
        let next = Box::pin(deploy(&admin, &pem, &component, 2)).await?;
        assert_eq!(view(&owner, &a).await?["binding"]["release"], first);
        for destination in [next, first] {
            let current = view(&owner, &b).await?;
            let switch = json!({"action":"switch","installation":current["binding"]["installation"],
                "generation":current["binding"]["generation"],"release":destination});
            assert!(Box::pin(system(&owner, switch.clone())).await.is_err());
            Box::pin(system(&admin, switch)).await?;
            assert_eq!(view(&owner, &b).await?["binding"]["release"], destination);
            assert!(Box::pin(wasm::invoke(&owner, list_b.clone())).await.is_err());
        }
        assert_eq!(
            db::query!("SELECT count(*) FROM app_wasm_migrations")
                .scalar::<i64>()
                .await?,
            Some(2)
        );
        let binding = view(&owner, &a).await?["binding"].clone();
        Box::pin(change(
            &owner,
            &a,
            json!({"action":"uninstall","confirm_installation":binding["installation"],
            "confirm_records":2,"confirm_projects":[]}),
        ))
        .await?;
        let region = view(&owner, &a).await?["regions"][0].clone();
        let confirmation = json!({"id":region["id"],"records":region["records"],"revision":region["revision"]});
        Box::pin(change(&owner, &a, json!({"action":"export","region":confirmation}))).await?;
        let req = view(&owner, &a).await?["regions"][0]["request_id"].as_i64().unwrap();
        assert!(Box::pin(wasm::retention(&admin, req)).await.is_err());
        let export = Box::pin(wasm::retention(&owner, req)).await?;
        assert_eq!(export["export"]["test_cases"][0]["status"], "failed");
        assert_eq!(export["export"]["test_runs"][0]["test_case_id"], *case_id);
        assert!(Box::pin(wasm::retention(&owner, req)).await.is_err());
        let region = view(&owner, &a).await?["regions"][0].clone();
        Box::pin(change(
            &owner,
            &a,
            json!({"action":"install","restore":{"id":region["id"],"records":2,"revision":region["revision"]}}),
        ))
        .await?;
        let restored = view(&owner, &a).await?["binding"].clone();
        assert_ne!(restored["installation"], binding["installation"]);
        assert_eq!(restored["region"], binding["region"]);
        assert_eq!(restored["enabled"], false);
        for p in [&a, &b] {
            let binding = view(&owner, p).await?["binding"].clone();
            Box::pin(change(
                &owner,
                p,
                json!({"action":"uninstall","confirm_installation":binding["installation"],
                "confirm_records":binding["records"],"confirm_projects":[]}),
            ))
            .await?;
            let region = view(&owner, p).await?["regions"][0].clone();
            Box::pin(change(
                &owner,
                p,
                json!({"action":"purge","region":{
                "id":region["id"],"records":region["records"],"revision":region["revision"]}}),
            ))
            .await?;
            let req = view(&owner, p).await?["regions"][0]["request_id"].as_i64().unwrap();
            Box::pin(wasm::retention(&owner, req)).await?;
            assert_eq!(view(&owner, p).await?["regions"], json!([]));
        }
        // Block→inherit must not resurrect a frame bound to the same org generation.
        Box::pin(org_change(&owner, org.id, json!({"action":"install"}))).await?;
        Box::pin(org_change(
            &owner,
            org.id,
            json!({"action":"configure","settings":{"config":{},"secrets":{},"activate_required":false,
            "grants":["issue:read","issue:write","database:read","database:write"]}}),
        ))
        .await?;
        Box::pin(org_change(&owner, org.id, json!({"action":"enable"}))).await?;
        Box::pin(change(&owner, &a, json!({"action":"inherit"}))).await?;
        let old_frame = Box::pin(wasm::open(&owner, ia, panel)).await?;
        let old_rpc = rpc(&old_frame, json!({"kind":"list"}));
        Box::pin(change(&owner, &a, json!({"action":"block"}))).await?;
        Box::pin(change(&owner, &a, json!({"action":"inherit"}))).await?;
        assert!(Box::pin(wasm::invoke(&owner, old_rpc)).await.is_err());
        let fresh = Box::pin(wasm::open(&owner, ia, panel)).await?;
        assert_ne!(old_frame["nonce"], fresh["nonce"]);
        assert_eq!(
            Box::pin(wasm::invoke(&owner, rpc(&fresh, json!({"kind":"list"})))).await?["cases"],
            json!([])
        );
        let state = Box::pin(org_change(&owner, org.id, Value::Null)).await?;
        Box::pin(org_change(
            &owner,
            org.id,
            json!({"action":"uninstall","confirm_installation":state["binding"]["installation"],
            "confirm_records":0,"confirm_projects":state["projects"]}),
        ))
        .await?;
        let state = Box::pin(org_change(&owner, org.id, Value::Null)).await?;
        let region = &state["regions"][0];
        Box::pin(org_change(
            &owner,
            org.id,
            json!({"action":"purge","region":{"id":region["id"],"records":0,"revision":region["revision"]}}),
        ))
        .await?;
        let state = Box::pin(org_change(&owner, org.id, Value::Null)).await?;
        let req = state["regions"][0]["request_id"].as_i64().unwrap();
        Box::pin(wasm::retention(&owner, req)).await?;
        Box::pin(system(&admin, json!({"action":"withdraw"}))).await?;
        Box::pin(system(
            &admin,
            json!({"action":"drop_schema","confirm_app":"test-cases"}),
        ))
        .await?;
        let req =
            db::query!("SELECT id FROM app_retention_requests WHERE operation='drop_schema' AND status='pending'")
                .scalar::<i64>()
                .await?
                .unwrap();
        assert!(Box::pin(wasm::retention(&owner, req)).await.is_err());
        Box::pin(wasm::retention(&admin, req)).await?;
        assert_eq!(
            db::query!("SELECT dropped FROM app_wasm_schemas WHERE app='test-cases'")
                .scalar::<bool>()
                .await?,
            Some(true)
        );
        assert_eq!(
            db::query!("SELECT count(*) FROM app_wasm_migrations")
                .scalar::<i64>()
                .await?,
            Some(2)
        );
        Ok(())
    }
}
