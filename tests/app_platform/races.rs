//! Run this test binary on its own disposable PostgreSQL test database.
//! The worker transactions must commit to make the results observable
//! across sessions. Immutable receipts and audit are never bypassed.
use app::actions::apps::{
    Caller,
    catalog::{self, Deployment, Reservation, TenantCommand},
};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{OrgRole, OrganizationMember, User};
use integration_sdk::{
    app_grants::{Invocation, Resource, Scope, Source},
    app_manifest::{AppManifest, Capability, HostSupport, Origin, Release, Runtime},
};
use laravel::{db, model::create, testing::prelude::*};
use serde_json::{Value, json};
use std::{future::Future, time::Duration};
use tokio::sync::Barrier;

async fn database() -> laravel::Result<String> {
    db::query!("SELECT current_database()::text")
        .scalar::<String>()
        .await?
        .or_abort(500)
}

async fn worker<T>(barrier: &Barrier, action: impl Future<Output = laravel::Result<T>>) -> laravel::Result<(i32, u16)> {
    db::transaction(async |_| {
        let pid = db::query!("SELECT pg_backend_pid()")
            .scalar::<i32>()
            .await?
            .or_abort(500)?;
        barrier.wait().await;
        // The action itself opens a transaction (a savepoint here). It
        // rolls back the losing operation before the outer session commits.
        Ok((
            pid,
            Box::pin(action).await.map_or_else(|err| err.status().as_u16(), |_| 200),
        ))
    })
    .await
}

async fn race<T>(
    expected: u16,
    a: impl Future<Output = laravel::Result<T>>,
    b: impl Future<Output = laravel::Result<T>>,
) -> laravel::Result<()> {
    let barrier = Barrier::new(2);
    let (left, right) = tokio::time::timeout(Duration::from_secs(15), async {
        tokio::join!(worker(&barrier, a), worker(&barrier, b))
    })
    .await
    .expect("timed out waiting for two independent transactions");
    let (first, won) = left?;
    let (second, other) = right?;
    assert_ne!(first, second);
    assert!(
        (won == 200 && other == expected) || (won == expected && other == 200),
        "unexpected statuses {won}, {other}"
    );
    Ok(())
}

async fn row(user: &User, scope: Scope) -> laravel::Result<Value> {
    let result = catalog::tenant_catalog(user, scope).await?;
    Ok(result["apps"][0].clone())
}
fn command(scope: Scope, x: &Value, change: Value) -> TenantCommand {
    serde_json::from_value(json!({"app":"race-notes","organization_id":scope.organization_id,"project_id":null,
        "revision":x["revision"],"catalog_revision":x["catalog_revision"],"org_revision":x["org_revision"],"change":change})).unwrap()
}
async fn revision(admin: &User) -> laravel::Result<i64> {
    Ok(catalog::system_catalog(admin).await?["apps"][0]["product"]["revision"]
        .as_i64()
        .unwrap())
}

async fn exercise() -> laravel::Result<()> {
    // Refuse to exercise a populated slot. Never truncate data for this test.
    assert_eq!(
        db::query!("SELECT count(*) FROM app_products WHERE app NOT IN (SELECT app FROM sync_app_products)")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM organizations").scalar::<i64>().await?,
        Some(0)
    );
    let admin = User::factory().super_admin().create().await?;
    let a = User::factory().create().await?;
    let b = User::factory().create().await?;
    let org = create_organization_with_defaults(&a, "Race fixture", None).await?.id;
    create!(OrganizationMember {
        organization_id: org,
        user_id: b.id,
        role: OrgRole::Admin,
        joined_at: laravel::now()
    })
    .await?;
    let scope = Scope {
        organization_id: org,
        project_id: None,
    };
    let release = Release {
        manifest: AppManifest::parse(
            &serde_json::to_vec(&json!({
                "manifest_version":1,"id":"race-notes","version":"1.0.0","targets":["native"],
                "contract":{"entry":"read","input":"query","output":"notes"},"capabilities":["kv:read"]
            }))
            .unwrap(),
        )
        .unwrap(),
        digest: "f".repeat(64),
        publisher_id: "compasify".into(),
        origin: Origin::OfficialBinary,
    };
    let host = HostSupport {
        runtimes: [Runtime::Native].into(),
        capabilities: [Capability::KvRead].into(),
        issue_panel: false,
    };
    let id = catalog::admit(&admin, &release, &host).await?;
    for step in [
        Deployment::Begin,
        Deployment::Ready {
            schema_version: 0,
            kv_version: 1,
        },
    ] {
        catalog::deployment(&admin, "race-notes", id, revision(&admin).await?, step).await?;
    }
    let publish = serde_json::from_value(json!({"app":"race-notes","revision":revision(&admin).await?,
        "change":{"action":"distribute","release":id}}))
    .unwrap();
    Box::pin(catalog::system(&admin, publish)).await?;

    let initial = row(&a, scope).await?;
    let install = || command(scope, &initial, json!({"action":"install"}));
    Box::pin(race(
        409,
        catalog::tenant(&a, org, install()),
        catalog::tenant(&b, org, install()),
    ))
    .await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM app_bindings").scalar::<i64>().await?,
        Some(1)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM app_regions").scalar::<i64>().await?,
        Some(1)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM app_events WHERE kind='install'")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    assert_eq!(row(&a, scope).await?["binding"]["enabled"], false);
    for change in [
        json!({"action":"configure","settings":{"grants":["kv:read"],"config":{},"secrets":{},"activate_required":false}}),
        json!({"action":"enable"}),
    ] {
        Box::pin(catalog::tenant(&a, org, command(scope, &row(&a, scope).await?, change))).await?;
    }
    let installed = row(&a, scope).await?;
    let caller = Caller {
        user: &a,
        source: Source::Worker,
        token_id: None,
    };
    let limits = Reservation {
        bytes: 1,
        milliseconds: 22000,
    };
    let make = |index| Invocation {
        actor_id: a.id,
        token_id: None,
        scope,
        resource: Resource::Organization,
        source: Source::Worker,
        app_id: "race-notes".into(),
        installation_id: installed["binding"]["installation"].as_u64().unwrap(),
        generation: installed["binding"]["generation"].as_u64().unwrap(),
        digest: release.digest.clone(),
        operation_id: format!("run-{index}"),
        deadline_ms: laravel::now().timestamp().as_millisecond() as u64 + 20000,
        required: host.capabilities.clone(),
    };
    for i in 0..3 {
        Box::pin(catalog::reserve(&caller, &make(i), &host, limits)).await?;
    }
    let (q1, q2) = (make(4), make(5));
    Box::pin(race(
        429,
        catalog::reserve(&caller, &q1, &host, limits),
        catalog::reserve(&caller, &q2, &host, limits),
    ))
    .await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM app_runs WHERE status='queued'")
            .scalar::<i64>()
            .await?,
        Some(4)
    );

    let remove = command(
        scope,
        &installed,
        json!({"action":"uninstall","confirm_installation":installed["binding"]["installation"],
        "confirm_records":0,"confirm_projects":[]}),
    );
    Box::pin(catalog::tenant(&a, org, remove)).await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM app_runs WHERE status='cancelled'")
            .scalar::<i64>()
            .await?,
        Some(4)
    );
    let after = row(&a, scope).await?;
    let stored = &after["regions"][0];
    let region = json!({"id":stored["id"],"revision":stored["revision"],"records":0});
    let restore = command(scope, &after, json!({"action":"install","restore":region}));
    let purge = command(scope, &after, json!({"action":"purge","region":region}));
    Box::pin(race(
        409,
        catalog::tenant(&a, org, restore),
        catalog::tenant(&b, org, purge),
    ))
    .await?;
    let state = row(&a, scope).await?;
    let region = &state["regions"][0];
    assert_eq!(region["id"], stored["id"]);
    // This app has no purge executor. Restore must win in either lock order.
    assert_eq!(region["state"], "attached");
    assert!(region["operation"].is_null());
    assert_eq!(state["binding"]["enabled"], false);
    assert_eq!(state["binding"]["grants"], json!([]));
    assert_ne!(state["binding"]["installation"], installed["binding"]["installation"]);
    Ok(())
}

/// As in project_sync/ledger, use only the leased, migrated isolated
/// Laravel slot and never the configured base database.
#[laravel::test(app=app::testing::create)]
async fn two_sessions_serialize_install_quota_and_restore_vs_purge(_app: Application) -> laravel::Result<()> {
    let slot = database().await?;
    let conn = db::default_connection()?;
    let laravel::config::database::Source::Url(base) = &conn.configuration().source else {
        panic!("requires PostgreSQL test URL")
    };
    let mut url = url::Url::parse(base).expect("PostgreSQL test URL");
    let prefix = format!("{}_", url.path().trim_start_matches('/'));
    assert!(slot.strip_prefix(&prefix).is_some_and(|s| s.parse::<u32>().is_ok()));
    url.set_path(&format!("/{slot}"));
    // The workers commit rows. Committing the slot's claim too makes the next test rebuild it.
    db::query!("COMMIT").statement().await?;
    let workers = Application::configure()
        .replace_env(laravel::config::Env::default())
        .with_envs([
            ("APP_ENV", "testing"),
            ("DATABASE_URL", url.as_str()),
            ("DB_MAX_CONNECTIONS", "4"),
            ("BCRYPT_ROUNDS", "4"),
        ])
        .create();
    workers.boot().await?;
    workers
        .scope(async || {
            assert_eq!(database().await?, slot);
            Box::pin(exercise()).await
        })
        .await
}
