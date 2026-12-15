//! Never contact a real instance. The optional loop uses a generated unsigned
//! starter fixture on a separate application testing database only.
use super::*;
use app::actions::apps::development as dev;
use base64::{Engine, engine::general_purpose::STANDARD};
use integration_sdk::app_package as cpk;

const DEV: &str = "/api/v1/system/apps/dev";
const PUBLISH: &str = "/api/v1/system/apps/publish";
async fn pat(app: &Application, admin: &User, scope: &str) -> String {
    let response = app
        .post("/profile/api-tokens")
        .acting_as(admin)
        .json(json!({"name":"scratch","scopes":[scope]}))
        .await;
    response.assert_created();
    response.json()["plaintext_token"].as_str().unwrap().to_owned()
}

#[laravel::test]
async fn development_disabled_by_default_and_explicit_admin_credential_required(
    app: Application,
) -> laravel::Result<()> {
    let org_admin = User::factory().create().await?;
    let org = create_organization_with_defaults(&org_admin, "Local testing", None).await?;
    let admin = User::factory().super_admin().create().await?;
    assert!(!dev::configured().await?);
    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({"allow_development_packages":true,"max_upload_file_bytes":-1}))
        .await
        .assert_unprocessable();
    assert!(!dev::configured().await?);
    assert!(dev::configure(&org_admin, true).await.is_err());
    app.post("/profile/api-tokens")
        .acting_as(&org_admin)
        .json(json!({"name":"no","scopes":["system:apps"]}))
        .await
        .assert_forbidden();
    let bound = pat(&app, &admin, "system:apps").await;
    let broad = pat(&app, &admin, "*").await;
    let member = pat(&app, &org_admin, "write").await;
    let input = json!({"organization_id":org.id,"version":"1.0.0-dev.1","reset_data":true,"cpk":"AA=="});
    for token in [&member, &broad, &bound] {
        app.post(DEV).token(token).json(input.clone()).await.assert_forbidden();
    }
    app.post(PUBLISH)
        .token(&broad)
        .json(json!({"cpk":"AA=="}))
        .await
        .assert_forbidden();
    app.post(PUBLISH)
        .token(&bound)
        .json(json!({"action":"approve","cpk":"AA=="}))
        .await
        .assert_unprocessable();
    let root = std::env::temp_dir().join(format!("dev-test-{:032x}", rand::random::<u128>()));
    std::fs::create_dir(&root).unwrap();
    std::fs::write(
        root.join("compasify-app.json"),
        json!({
            "manifest_version":1,"id":"demo","version":"1.0.0","targets":["wasm"],"capabilities":["issue:read"],
            "contract":{"entry":"run","input":"starter-command-v1","output":"starter-result-v1"}
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(root.join(cpk::COMPONENT), cpk::EMPTY_COMPONENT).unwrap();
    let unsigned = cpk::pack(&root, None).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    app.post(PUBLISH)
        .token(&bound)
        .json(json!({"cpk":STANDARD.encode(&unsigned)}))
        .await
        .assert_unprocessable();
    app.assert_database_empty("app_dev_packages").await;
    app.assert_database_empty("app_dev_schemas").await;
    app.assert_database_empty("app_dev_frames").await;
    app.assert_database_empty("app_packages").await;
    app.assert_database_has(
        "app_package_audit",
        json!({"actor":admin.id,"action":"import","source":"cli","outcome":"denied"}),
    )
    .await;
    Ok(())
}

#[cfg(feature = "wasm-apps")]
#[laravel::test]
async fn development_scoped_refresh_and_revoke(app: Application) -> laravel::Result<()> {
    use laravel::db;
    assert_eq!(std::env::var("APP_ENV").as_deref(), Ok("testing"));
    assert!(app::actions::apps::wasm::enabled());
    assert_eq!(std::env::var("COMPASIFY_WASM_DB_TEST").as_deref(), Ok("1"));
    let connection = db::default_connection()?;
    let laravel::config::database::Source::Url(base) = &connection.configuration().source else {
        panic!("requires isolated PostgreSQL test URL")
    };
    let base = url::Url::parse(base).expect("database URL");
    assert!(matches!(base.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")));
    let prefix = format!("{}_", base.path().trim_start_matches('/'));
    let slot =
        db::query!("SELECT current_database()::text WHERE inet_server_addr() IN ('127.0.0.1'::inet,'::1'::inet)")
            .scalar::<String>()
            .await?
            .unwrap();
    assert!(slot.strip_prefix(&prefix).is_some_and(|s| s.parse::<u32>().is_ok()));
    let source = std::env::var("COMPASIFY_DEV_FIXTURE").expect("isolated starter archive");
    let bytes = cpk::read_file(std::path::Path::new(&source)).unwrap();
    let built = cpk::development(&bytes).unwrap();
    let id = built.manifest.id;
    let admin = User::factory().super_admin().create().await?;
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Developer org", None)
        .await?
        .id as i64;
    let elsewhere = create_organization_with_defaults(&other, "Different org", None)
        .await?
        .id as i64;
    let owner_id = owner.id as i64;
    let other_id = other.id as i64;
    db::query!("UPDATE users SET active_organization_id={org} WHERE id={owner_id}")
        .statement()
        .await?;
    db::query!("UPDATE users SET active_organization_id={elsewhere} WHERE id={other_id}")
        .statement()
        .await?;
    let key = pat(&app, &admin, "system:apps").await;
    let payload = |n, reset: bool| json!({"organization_id":org,"cpk":STANDARD.encode(&bytes),"version":format!("1.0.0-dev.{n}"),"reset_data":reset});
    dev::configure(&admin, true).await?;
    app.post(DEV).token(&key).json(payload(1, false)).await.assert_ok();
    app.assert_database_has("app_dev_packages", json!({"app":id,"installed":false,"org":org}))
        .await;
    let revision = db::query!("SELECT revision FROM app_dev_packages WHERE org={org} AND app={id}")
        .scalar::<i64>()
        .await?
        .unwrap();
    let sel = |oid: i64| json!({"app":id,"organization_id":oid,"revision":revision,"install":true});
    assert!(dev::install(&other, sel(org)).await.is_err());
    assert!(dev::install(&other, sel(elsewhere)).await.is_err());
    dev::install(&owner, sel(org)).await?;
    let revision = db::query!("SELECT revision FROM app_dev_packages WHERE org={org} AND app={id}")
        .scalar::<i64>()
        .await?
        .unwrap();
    let input = json!({"app":id,"organization_id":org,"revision":revision});
    let preview = dev::preview(&owner, input.clone(), Some("https://panel.example".into())).await?;
    let proof = preview["panel"].as_str().unwrap().rsplit('/').next().unwrap();
    assert_eq!(dev::asset(proof).await?, built.panel.unwrap());
    assert!(dev::asset(proof).await.is_err());
    app.post(DEV).token(&key).json(payload(2, false)).await.assert_ok();
    assert!(dev::preview(&owner, input, None).await.is_err());
    app.assert_database_has("app_dev_packages", json!({"app":id,"installed":true,"org":org}))
        .await;
    app.post(DEV).token(&key).json(payload(3, true)).await.assert_ok();
    app.assert_database_has("app_dev_packages", json!({"app":id,"installed":false,"org":org}))
        .await;
    let forget = json!({"app":id,"organization_id":org,"digest":format!("sha256:{}",built.digest)});
    app.post("/api/v1/system/apps/dev/forget")
        .token(&key)
        .json(forget)
        .await
        .assert_ok();
    app.assert_database_empty("app_dev_packages").await;
    app.assert_database_has("app_dev_schemas", json!({"app":id,"org":org}))
        .await;
    dev::configure(&admin, false).await?;
    app.post(DEV)
        .token(&key)
        .json(payload(4, false))
        .await
        .assert_forbidden();
    app.assert_database_empty("app_packages").await;
    app.assert_database_empty("app_dev_frames").await;
    Ok(())
}
