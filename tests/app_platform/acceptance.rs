//! P09 integration: the catalog, tenant API and host reservation ledger are real;
//! the host attestations are synthetic. No plugin, provider or guest is executed.
use super::*;
use integration_sdk::app_manifest::{ConfigField, FieldType};

async fn tenant(owner: &User, name: &str) -> laravel::Result<Scope> {
    let org = create_organization_with_defaults(owner, name, None).await?;
    Ok(Scope {
        organization_id: org.id,
        project_id: None,
    })
}

async fn entry(owner: &User, scope: Scope) -> laravel::Result<Value> {
    let state = Box::pin(catalog::tenant_catalog(owner, scope)).await?;
    Ok(state["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["app"] == "fixture-sync")
        .expect("fixture must remain in the catalog")
        .clone())
}

#[laravel::test]
async fn acceptance_four_tenants_keep_opt_out_credentials_and_removal_scoped(app: Application) -> laravel::Result<()> {
    let f = Box::pin(Fixture::new(true)).await?;
    Box::pin(f.ready(f.version)).await?;
    let a = f.scope(None);
    let other = User::factory().create().await?;
    let b = tenant(&other, "Managed second").await?;
    let c = tenant(&f.owner, "Managed third").await?;
    f.change(a, json!({"action":"install"})).await?;
    f.remove(a).await?;
    let opt_out = entry(&f.owner, a).await?;
    assert_eq!(opt_out["blocked"], true);
    assert_eq!(opt_out["regions"][0]["state"], "retained");

    Box::pin(f.policy(false)).await?;
    let d = tenant(&f.owner, "Managed fourth").await?;
    let mut regions = std::collections::BTreeSet::new();
    for (owner, scope) in [(&other, b), (&f.owner, c), (&f.owner, d)] {
        let row = entry(owner, scope).await?;
        assert!(row["binding"]["policy"].is_number());
        assert_eq!(row["binding"]["enabled"], false);
        assert_eq!(row["complete"], false);
        assert_eq!(row["binding"]["secrets"], json!([]));
        assert!(regions.insert(row["binding"]["region"].as_i64().unwrap()));
    }
    assert!(Box::pin(catalog::tenant_catalog(&f.owner, b)).await.is_err());
    Box::pin(f.policy(true)).await?;
    let a_now = entry(&f.owner, a).await?;
    assert!(a_now["binding"].is_null());
    assert_eq!(a_now["regions"], opt_out["regions"]);
    let required = entry(&other, b).await?;
    assert_eq!(required["required"], true);
    let binding = &required["binding"];
    let mut configure = approve();
    configure["settings"]["activate_required"] = json!(true);
    app.post("/admin/managed-apps")
        .acting_as(&other)
        .json(command(b, &required, configure))
        .await
        .assert_status(409);
    for change in [
        json!({"action":"disable"}),
        json!({"action":"uninstall","confirm_installation":binding["installation"],
               "confirm_records":binding["records"],"confirm_projects":required["projects"]}),
    ] {
        app.post("/admin/managed-apps")
            .acting_as(&other)
            .json(command(b, &required, change))
            .await
            .assert_forbidden();
    }
    assert_eq!(entry(&other, b).await?["binding"], *binding);

    // First detach the registrations. Reapplying a policy may not silently
    // adopt them; only B is explicitly brought back under management.
    Box::pin(f.system(json!({"action":"remove_policy","uninstall":false}))).await?;
    Box::pin(f.drain()).await?;
    let detached = entry(&other, b).await?;
    assert!(detached["binding"]["policy"].is_null());
    assert_eq!(detached["binding"]["installation"], binding["installation"]);
    let unaffected_c = entry(&f.owner, c).await?;
    let unaffected_d = entry(&f.owner, d).await?;
    Box::pin(f.policy(true)).await?;
    assert_eq!(entry(&other, b).await?["binding"], detached["binding"]);
    Box::pin(f.system(json!({"action":"resolve","org":b.organization_id,"org_revision":detached["revision"]}))).await?;
    assert_eq!(entry(&other, b).await?["required"], true);
    Box::pin(f.system(json!({"action":"remove_policy","uninstall":true}))).await?;
    Box::pin(f.drain()).await?;
    let removed = entry(&other, b).await?;
    assert!(removed["binding"].is_null());
    assert_eq!(removed["regions"][0]["id"], binding["region"]);
    assert_eq!(removed["regions"][0]["state"], "retained");
    assert_eq!(entry(&f.owner, c).await?["binding"], unaffected_c["binding"]);
    assert_eq!(entry(&f.owner, d).await?["binding"], unaffected_d["binding"]);
    assert_eq!(entry(&f.owner, a).await?["regions"], opt_out["regions"]);
    let org = b.organization_id as i64;
    assert_eq!(
        db::query!("SELECT count(*) FROM app_events WHERE app='fixture-sync' AND org={org} AND kind='uninstall'")
            .scalar::<i64>()
            .await?,
        Some(1)
    );

    for scope in [b, c] {
        let org = scope.organization_id as i64;
        // Removing an organization for good also clears what no cascade reaches.
        db::query!(
            "UPDATE organizations SET disabled_at = now(), deletion_due_at = now() - interval '1 minute' WHERE id = {org}"
        )
        .update()
        .await?;
        app::actions::organizations::purge::purge_due().await?;
        assert_eq!(
            db::query!("SELECT count(*) FROM organizations WHERE id = {org}")
                .scalar::<i64>()
                .await?,
            Some(0)
        );
    }
    Ok(())
}

// Hold one project on its pinned release while the other changes channel.
// The counters represent host-confirmed effects, not application table data.
#[laravel::test]
async fn acceptance_channel_round_trip_preserves_binding_and_fences_old_work(_app: Application) -> laravel::Result<()> {
    let f = Box::pin(Fixture::new(false)).await?;
    let mut native = f.release.clone();
    native.manifest.config.push(ConfigField {
        key: "batch".into(),
        kind: FieldType::Int64,
        required: true,
    });
    native.manifest.version = "1.1.0".into();
    native.digest = "b".repeat(64);
    let first = catalog::admit(&f.admin, &native, &f.support).await?;
    Box::pin(f.ready(first)).await?;
    let a = f.scope(Some(project(f.org, "APPA").await?.id));
    let b = f.scope(Some(project(f.org, "APPB").await?.id));
    for (scope, size) in [(a, 10), (b, 20)] {
        f.change(scope, json!({"action":"install"})).await?;
        let mut settings = approve();
        settings["settings"]["config"] = json!({"batch":size});
        f.change(scope, settings).await?;
        f.change(scope, json!({"action":"enable"})).await?;
    }

    let mut package = native.clone();
    package.origin = Origin::ReviewedPackage;
    package.digest = "c".repeat(64);
    package.manifest.version = "2.0.0".into();
    let mut other = package.clone();
    other.publisher_id = "other".into();
    assert!(catalog::admit(&f.admin, &other, &f.support).await.is_err());
    let second = catalog::admit(&f.admin, &package, &f.support).await?;
    Box::pin(f.ready(second)).await?;
    let caller = Caller {
        user: &f.owner,
        source: Source::Worker,
        token_id: None,
    };
    let invoke = |scope: Scope, row: &Value, id: &str| Invocation {
        actor_id: f.owner.id,
        token_id: None,
        scope,
        resource: Resource::Project(scope.project_id.unwrap()),
        source: Source::Worker,
        app_id: native.manifest.id.clone(),
        installation_id: row["binding"]["installation"].as_u64().unwrap(),
        generation: row["binding"]["generation"].as_u64().unwrap(),
        digest: native.digest.clone(),
        operation_id: id.into(),
        deadline_ms: laravel::now().timestamp().as_millisecond() as u64 + 25_000,
        required: f.support.capabilities.clone(),
    };
    let limits = Reservation {
        bytes: 128,
        milliseconds: 30_000,
    };
    let initial = entry(&f.owner, a).await?;
    let q = invoke(a, &initial, "before");
    let seed = Box::pin(catalog::reserve(&caller, &q, &f.support, limits)).await?;
    Box::pin(catalog::begin(&caller, &q, &f.support, seed)).await?;
    Box::pin(catalog::finish(&caller, &q, &f.support, seed, true, 8, 1)).await?;
    let before = entry(&f.owner, a).await?;
    let pinned = entry(&f.owner, b).await?;
    assert_eq!(before["binding"]["records"], 1);
    assert_eq!(pinned["binding"]["records"], 0);
    let pending = invoke(a, &before, "before-switch");
    let old = Box::pin(catalog::reserve(&caller, &pending, &f.support, limits)).await?;
    Box::pin(catalog::begin(&caller, &pending, &f.support, old)).await?;
    let peer = invoke(b, &pinned, "still-native");
    let peer_run = Box::pin(catalog::reserve(&caller, &peer, &f.support, limits)).await?;

    let mut generation = before["binding"]["generation"].as_i64().unwrap();
    for (release, runtime) in [(second, "wasm"), (first, "native")] {
        Box::pin(f.system(
            json!({"action":"switch","installation":before["binding"]["installation"],
            "generation":generation,"release":release}),
        ))
        .await?;
        let row = entry(&f.owner, a).await?;
        assert_eq!(row["current"]["runtime"], runtime);
        assert_eq!(row["binding"]["release"], release);
        assert_eq!(row["binding"]["enabled"], true);
        for field in ["installation", "region", "records", "config", "grants", "approved_by"] {
            assert_eq!(row["binding"][field], before["binding"][field], "{field}");
        }
        let next = row["binding"]["generation"].as_i64().unwrap();
        assert!(next > generation);
        generation = next;
        assert_eq!(entry(&f.owner, b).await?["binding"], pinned["binding"]);
    }

    assert_eq!(
        db::query!("SELECT status FROM app_runs WHERE id={old}")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("cancelled")
    );
    assert!(
        Box::pin(catalog::finish(&caller, &pending, &f.support, old, true, 8, 1))
            .await
            .is_err()
    );
    assert_eq!(entry(&f.owner, a).await?["binding"]["records"], 1);
    Box::pin(catalog::begin(&caller, &peer, &f.support, peer_run)).await?;
    Box::pin(catalog::finish(&caller, &peer, &f.support, peer_run, true, 4, 2)).await?;
    assert_eq!(entry(&f.owner, b).await?["binding"]["records"], 2);
    let restored = entry(&f.owner, a).await?;
    let fresh = invoke(a, &restored, "after-rollback");
    let last = Box::pin(catalog::reserve(&caller, &fresh, &f.support, limits)).await?;
    Box::pin(catalog::begin(&caller, &fresh, &f.support, last)).await?;
    Box::pin(catalog::finish(&caller, &fresh, &f.support, last, true, 8, 1)).await?;
    assert_eq!(entry(&f.owner, a).await?["binding"]["records"], 2);
    assert_eq!(
        db::query!("SELECT count(*) FROM app_regions WHERE app='fixture-sync'")
            .scalar::<i64>()
            .await?,
        Some(2)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM app_executions WHERE app='fixture-sync'")
            .scalar::<i64>()
            .await?,
        Some(2)
    );
    Ok(())
}
