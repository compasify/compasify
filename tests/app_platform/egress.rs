//! Expected behavior for the HTTP validation profile. No URL is requested.
use super::*;
use app::actions::apps::{catalog, egress, packages};
use base64::{Engine, engine::general_purpose::STANDARD};
use integration_sdk::app_package as cpk;
#[cfg(feature = "wasm-apps")]
use laravel::db;
use laravel::storage;
use std::fs;

const MANIFEST: &[u8] = include_bytes!("../../crates/compasify-apps/src/actions/apps/host/profiles/http-probe.json");

#[test]
fn egress_world_is_separate_from_database_and_not_a_tenant_transport_setting() {
    let m = AppManifest::parse(MANIFEST).unwrap();
    assert_eq!(m.capabilities, [Capability::HttpOutbound]);
    assert!(m.database.is_none() && m.slot.is_none());
    let mut grant = json!({"config":{},"secrets":{},"activate_required":false,"grants":["http:outbound"]});
    for k in [
        "private_ranges",
        "custom_ca_pem",
        "allow_insecure_tls",
        "actor",
        "headers",
        "http_supported",
    ] {
        grant[k] = json!(true);
        assert!(serde_json::from_value::<catalog::Settings>(grant.clone()).is_err());
        grant.as_object_mut().unwrap().remove(k);
    }
    assert!(!egress::supported());
}

#[laravel::test]
async fn egress_signed_probe_stays_pending_until_transport_acceptance(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _s3 = storage::fake("s3")?;
    let (pem, key) = cpk::generate_key().unwrap();
    #[cfg(feature = "wasm-apps")]
    let component =
        fs::read(std::env::var("COMPASIFY_TEST_HTTP_COMPONENT").expect("build http_probe for the isolated profile"))
            .unwrap();
    #[cfg(not(feature = "wasm-apps"))]
    let component = cpk::EMPTY_COMPONENT.to_vec();
    let root = std::env::temp_dir().join(format!("compasify-http-{:032x}", rand::random::<u128>()));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("compasify-app.json"), MANIFEST).unwrap();
    fs::write(root.join(cpk::COMPONENT), component).unwrap();
    let bytes = cpk::pack(&root, Some(&pem));
    fs::remove_dir_all(root).unwrap();
    let bytes = bytes.unwrap();
    let digest = cpk::digest(&bytes);
    let admin = User::factory().super_admin().create().await?;
    let member = User::factory().create().await?;
    Box::pin(packages::execute(
        &admin,
        Source::Session,
        json!({"action":"trust","publisher":"compasify","public_key":key,"verified":true}),
    ))
    .await?;
    let pending = Box::pin(packages::execute(
        &admin,
        Source::Session,
        json!({"action":"import","cpk":STANDARD.encode(bytes)}),
    ))
    .await?;
    assert_eq!(pending["state"], "pending");
    let show = json!({"action":"show","app":"http-probe","version":"1.0.0"});
    let entry = Box::pin(packages::execute(&admin, Source::Session, show.clone())).await?;
    assert_eq!(entry["http_supported"], false);
    assert_eq!(entry["reason"], "http_unsupported");
    assert_eq!(entry["manifest"]["outbound"][0]["secret_ref"], "token");
    assert!(
        Box::pin(packages::execute(&member, Source::Session, show))
            .await
            .is_err()
    );
    for action in ["approve", "deploy"] {
        let decision =
            json!({"app":"http-probe","version":"1.0.0","action":action,"digest":format!("sha256:{digest}")});
        assert!(
            Box::pin(packages::execute(&admin, Source::Session, decision))
                .await
                .is_err()
        );
    }
    assert!(
        Box::pin(egress::probe(&admin, json!({"installation":1})))
            .await
            .is_err()
    );
    app.assert_database_missing("app_products", json!({"app":"http-probe"}))
        .await;
    app.assert_database_empty("app_http_calls").await;
    Ok(())
}

#[cfg(feature = "wasm-apps")]
#[laravel::test]
async fn egress_generation_revocation_and_last_quota_slot(_app: Application) -> laravel::Result<()> {
    assert_eq!(std::env::var("APP_ENV").as_deref(), Ok("testing"));
    assert_eq!(std::env::var("COMPASIFY_WASM_DB_TEST").as_deref(), Ok("1"));
    db::default_connection()?
        .query(include_str!("fixtures/egress_quota.sql"))
        .statement()
        .await?;
    let reserve = || async {
        db::query!(
            "SELECT app_http_reserve(id,1,0,repeat('a',64),'GET',0::bigint)
            FROM app_runs WHERE operation_hash='budget-16'"
        )
        .scalar::<bool>()
        .await
    };
    db::query!("UPDATE app_bindings SET generation=18 WHERE app='http-probe'")
        .statement()
        .await?;
    assert_eq!(reserve().await?, Some(false));
    db::query!("UPDATE app_runs SET generation=18 WHERE operation_hash='budget-16'")
        .statement()
        .await?;
    db::query!("UPDATE plugin_installations SET enabled=false WHERE plugin_id='http-probe'")
        .statement()
        .await?;
    assert_eq!(reserve().await?, Some(false));
    db::query!("UPDATE plugin_installations SET enabled=true WHERE plugin_id='http-probe'")
        .statement()
        .await?;
    db::query!("UPDATE app_bindings SET grants='[]' WHERE app='http-probe'")
        .statement()
        .await?;
    assert_eq!(reserve().await?, Some(false));
    db::query!("UPDATE app_bindings SET grants='[\"http:outbound\"]' WHERE app='http-probe'")
        .statement()
        .await?;
    assert_eq!(reserve().await?, Some(true));
    assert_eq!(
        db::query!(
            "SELECT app_http_reserve(id,2,0,repeat('a',64),'GET',0::bigint)
        FROM app_runs WHERE operation_hash='budget-16'"
        )
        .scalar::<bool>()
        .await?,
        Some(false)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM app_http_audit WHERE budgeted")
            .scalar::<i64>()
            .await?,
        Some(60)
    );
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM app_http_audit WHERE NOT budgeted AND outcome='limited'
        AND request_bytes=0 AND response_bytes=0 AND status_code IS NULL"
        )
        .scalar::<i64>()
        .await?,
        Some(1)
    );
    db::query!(
        "UPDATE app_runs SET status='cancelled',deadline=clock_timestamp()-interval '1 second'
        WHERE operation_hash='budget-16'"
    )
    .statement()
    .await?;
    assert_eq!(
        db::query!("SELECT outcome FROM app_http_audit WHERE operation_hash='budget-16' AND ordinal=1")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("revoked")
    );
    Ok(())
}
