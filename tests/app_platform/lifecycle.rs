use super::*;
use app::actions::apps::catalog::{self, Deployment, Reservation};
use laravel::db;
use serde_json::Value;

#[path = "acceptance.rs"]
mod acceptance;

struct Fixture {
    admin: User,
    owner: User,
    org: u64,
    release: Release,
    support: HostSupport,
    version: i64,
}

fn command(scope: Scope, app: &Value, change: Value) -> Value {
    json!({"organization_id":scope.organization_id,"project_id":scope.project_id,"app":app["app"],
        "catalog_revision":app["catalog_revision"],"org_revision":app["org_revision"],"revision":app["revision"],"change":change})
}

fn approve() -> Value {
    json!({"action":"configure","settings":{"config":{},"grants":["sync:read"],"secrets":{},"activate_required":false}})
}

impl Fixture {
    async fn new(secret: bool) -> laravel::Result<Self> {
        let admin = User::factory().super_admin().create().await?;
        let owner = User::factory().create().await?;
        let org = create_organization_with_defaults(&owner, "Managed apps", None)
            .await?
            .id;
        let (mut release, support) = sync_release();
        if secret {
            release.manifest.secrets.push(integration_sdk::app_manifest::SecretRef {
                key: "token".into(),
                required: true,
            });
        }
        assert!(catalog::admit(&owner, &release, &support).await.is_err());
        let version = catalog::admit(&admin, &release, &support).await?;
        Ok(Self {
            admin,
            owner,
            org,
            release,
            support,
            version,
        })
    }

    fn scope(&self, project_id: Option<u64>) -> Scope {
        Scope {
            organization_id: self.org,
            project_id,
        }
    }

    async fn control(&self) -> laravel::Result<Value> {
        let state = catalog::system_catalog(&self.admin).await?;
        Ok(state["apps"][0].clone())
    }

    async fn system(&self, change: Value) -> laravel::Result<()> {
        let p = self.control().await?;
        let input = serde_json::from_value(
            json!({"app":self.release.manifest.id,"revision":p["product"]["revision"],"change":change}),
        )
        .unwrap();
        Box::pin(catalog::system(&self.admin, input)).await
    }

    async fn deploy(&self, id: i64, phase: Deployment) -> laravel::Result<()> {
        let state = self.control().await?;
        catalog::deployment(
            &self.admin,
            &self.release.manifest.id,
            id,
            state["product"]["revision"].as_i64().unwrap(),
            phase,
        )
        .await
    }

    async fn ready(&self, id: i64) -> laravel::Result<()> {
        self.deploy(id, Deployment::Begin).await?;
        self.deploy(
            id,
            Deployment::Ready {
                schema_version: 0,
                kv_version: 1,
            },
        )
        .await?;
        self.system(json!({"action":"distribute","release":id})).await
    }

    async fn view(&self, scope: Scope) -> laravel::Result<Value> {
        let state = catalog::tenant_catalog(&self.owner, scope).await?;
        Ok(state["apps"][0].clone())
    }

    async fn change(&self, scope: Scope, change: Value) -> laravel::Result<()> {
        let row = self.view(scope).await?;
        let input = serde_json::from_value(command(scope, &row, change)).unwrap();
        Box::pin(catalog::tenant(&self.owner, self.org, input)).await
    }

    async fn remove(&self, s: Scope) -> laravel::Result<()> {
        let row = self.view(s).await?;
        self.change(
            s,
            json!({"action":"uninstall","confirm_installation":row["binding"]["installation"],
            "confirm_records":row["binding"]["records"],"confirm_projects":row["projects"]}),
        )
        .await
    }

    async fn policy(&self, required: bool) -> laravel::Result<()> {
        self.system(
            json!({"action":"policy","required":required,"auto_enable":true,"grants":["sync:read"],"defaults":{}}),
        )
        .await?;
        self.drain().await
    }

    async fn drain(&self) -> laravel::Result<()> {
        let state = self.control().await?;
        let p = &state["policy"];
        if !p.is_null() {
            let id = p["id"].as_i64().unwrap();
            let rev = p["revision"].as_i64().unwrap();
            while Box::pin(catalog::run_batch(id, rev)).await? {}
            assert!(!Box::pin(catalog::run_batch(id, rev)).await?);
        }
        Ok(())
    }
}

#[test]
fn installation_wire_cannot_select_code_or_secret_transport() {
    for key in [
        "enabled",
        "version",
        "digest",
        "package",
        "url",
        "migration",
        "ssrf_allowlist",
        "allow_insecure_tls",
    ] {
        let cmd = json!({"organization_id":1,"app":"fixture-sync","catalog_revision":1,"revision":0,"org_revision":0,
            "change":{"action":"install",key:"unexpected"}});
        assert!(serde_json::from_value::<catalog::TenantCommand>(cmd).is_err(), "{key}");
    }
}

#[laravel::test]
async fn managed_endpoints_never_use_the_legacy_plugin_path(app: Application) -> laravel::Result<()> {
    let f = Box::pin(Fixture::new(false)).await?;
    let org = f.scope(None);
    app.get("/admin/system-apps")
        .acting_as(&f.owner)
        .await
        .assert_forbidden();
    for raw in [
        json!({"plugin_id":"fixture-sync"}),
        json!({"plugin_id":"fixture-sync","enabled":true,
        "allow_insecure_tls":true,"ssrf_allowlist":["localhost"]}),
    ] {
        app.post("/admin/apps/install")
            .acting_as(&f.owner)
            .json(raw)
            .await
            .assert_forbidden();
    }
    assert!(
        f.system(json!({"action":"distribute","release":f.version}))
            .await
            .is_err()
    );
    f.deploy(f.version, Deployment::Begin).await?;
    f.deploy(f.version, Deployment::Failed).await?;
    assert!(
        f.system(json!({"action":"distribute","release":f.version}))
            .await
            .is_err()
    );
    f.ready(f.version).await?;
    let row = f.view(org).await?;
    let path = "/admin/managed-apps";
    app.get(&format!("{path}?organization_id={}", f.org))
        .acting_as(&f.owner)
        .await
        .assert_ok();
    app.get(&format!("{path}?organization_id={}", f.org + 1))
        .acting_as(&f.owner)
        .await
        .assert_status(409);
    app.post(path)
        .acting_as(&f.owner)
        .json(command(org, &row, json!({"action":"install","version":"2.0.0"})))
        .await
        .assert_status(422);
    let install = command(org, &row, json!({"action":"install"}));
    let count = || async {
        db::query!("SELECT count(*) FROM app_deployment_history")
            .scalar::<i64>()
            .await
    };
    let before = count().await?;
    app.post(path)
        .acting_as(&f.owner)
        .json(install.clone())
        .await
        .assert_ok();
    app.post(path)
        .acting_as(&f.owner)
        .json(install)
        .await
        .assert_status(409);
    assert_eq!(before, count().await?);
    let installed = f.view(org).await?;
    assert_eq!(installed["binding"]["enabled"], false);
    assert!(f.change(org, json!({"action":"enable"})).await.is_err());
    let old = format!("/admin/apps/{}", installed["binding"]["installation"]);
    app.patch(&old)
        .acting_as(&f.owner)
        .json(json!({"enabled":true}))
        .await
        .assert_forbidden();
    app.post(&format!("{old}/health-check"))
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_forbidden();
    app.delete(&old).acting_as(&f.owner).await.assert_forbidden();
    assert!(catalog::tenant_catalog(&f.admin, org).await.is_err());
    assert!(legacy_names().await?.is_empty());
    let org_id = f.org as i64;
    assert_eq!(
        db::query!("SELECT count(*) FROM app_events WHERE org={org_id} AND kind='install'")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    Ok(())
}

#[laravel::test]
async fn quota_dispatch_and_effects_fence_the_current_generation(_app: Application) -> laravel::Result<()> {
    let f = Box::pin(Fixture::new(false)).await?;
    f.ready(f.version).await?;
    let project = project(f.org, "RUNTIME").await?;
    let s = f.scope(Some(project.id));
    f.change(s, json!({"action":"install"})).await?;
    f.change(s, approve()).await?;
    let caller = Caller {
        user: &f.owner,
        source: Source::Worker,
        token_id: None,
    };
    let row = f.view(s).await?;
    let mut q = Invocation {
        actor_id: f.owner.id,
        token_id: None,
        scope: s,
        resource: Resource::Project(project.id),
        source: Source::Worker,
        app_id: f.release.manifest.id.clone(),
        installation_id: row["binding"]["installation"].as_u64().unwrap(),
        generation: row["binding"]["generation"].as_u64().unwrap(),
        digest: f.release.digest.clone(),
        operation_id: "example".into(),
        deadline_ms: laravel::now().timestamp().as_millisecond() as u64 + 25_000,
        required: f.support.capabilities.clone(),
    };
    let cap = Reservation {
        bytes: 100,
        milliseconds: 30_000,
    };
    assert!(Box::pin(catalog::reserve(&caller, &q, &f.support, cap)).await.is_err());
    f.change(s, json!({"action":"enable"})).await?;
    q.generation = f.view(s).await?["binding"]["generation"].as_u64().unwrap();
    f.change(s, approve()).await?;
    assert_eq!(f.view(s).await?["binding"]["generation"], q.generation);
    let run = Box::pin(catalog::reserve(&caller, &q, &f.support, cap)).await?;
    let permit = Box::pin(catalog::begin(&caller, &q, &f.support, run)).await?;
    assert_eq!(permit.installation_scope(), s);
    assert!(
        Box::pin(catalog::finish(&caller, &q, &f.support, run, true, 101, 1))
            .await
            .is_err()
    );
    Box::pin(catalog::finish(&caller, &q, &f.support, run, true, 100, 1)).await?;
    let mut last = run;
    for i in 1..4 {
        q.operation_id = format!("op-{i}");
        last = Box::pin(catalog::reserve(&caller, &q, &f.support, cap)).await?;
    }
    let waiting = q.clone();
    q.operation_id = "over".into();
    assert!(Box::pin(catalog::reserve(&caller, &q, &f.support, cap)).await.is_err());
    f.change(s, json!({"action":"disable"})).await?;
    assert!(
        Box::pin(catalog::begin(&caller, &waiting, &f.support, last))
            .await
            .is_err()
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM app_runs WHERE status='cancelled'")
            .scalar::<i64>()
            .await?,
        Some(3)
    );
    assert_eq!(f.view(s).await?["binding"]["records"], 1);
    Ok(())
}

#[laravel::test]
async fn retention_does_not_reuse_authority_or_unblock_projects(_app: Application) -> laravel::Result<()> {
    let f = Box::pin(Fixture::new(false)).await?;
    f.ready(f.version).await?;
    let org = f.scope(None);
    let p = f.scope(Some(project(f.org, "LOCALAPP").await?.id));
    f.change(org, json!({"action":"install"})).await?;
    assert_eq!(f.view(p).await?["inherited"], true);
    f.change(p, json!({"action":"block"})).await?;
    assert_eq!(f.view(p).await?["blocked"], true);
    f.change(p, json!({"action":"inherit"})).await?;
    f.change(p, json!({"action":"install"})).await?;
    f.change(p, approve()).await?;
    let old = f.view(p).await?;
    f.remove(p).await?;
    let after = f.view(p).await?;
    assert_eq!(after["blocked"], true);
    assert_eq!(after["inherited"], false);
    assert_eq!(after["regions"][0]["state"], "retained");
    let r = &after["regions"][0];
    let claim = json!({"id":r["id"],"revision":r["revision"],"records":r["records"]});
    for operation in ["export", "purge"] {
        assert!(f.change(p, json!({"action":operation,"region":claim})).await.is_err());
        assert_eq!(f.view(p).await?["regions"], after["regions"]);
    }
    // Requests accepted by older versions must remain cancellable.
    let id = r["id"].as_i64().unwrap();
    let actor = f.owner.id as i64;
    db::query!(
        "WITH legacy AS (UPDATE app_regions SET state='purging' WHERE id={id} RETURNING *)
        INSERT INTO app_retention_requests(app,org,scope,region,operation,revision,actor)
        SELECT app,org,scope,id,'purge',revision,{actor} FROM legacy"
    )
    .statement()
    .await?;
    assert!(f.change(p, json!({"action":"install","restore":claim})).await.is_err());
    let pending = f.view(p).await?;
    let r = &pending["regions"][0];
    f.change(
        p,
        json!({"action":"cancel","region":{"id":r["id"],"revision":r["revision"],"records":r["records"]}}),
    )
    .await?;
    let detached = f.view(p).await?;
    let r = &detached["regions"][0];
    let restore = json!({"action":"install","restore":{"id":r["id"],"revision":r["revision"],"records":r["records"]}});
    f.change(p, restore.clone()).await?;
    let current = f.view(p).await?;
    assert_ne!(old["binding"]["installation"], current["binding"]["installation"]);
    assert_eq!(old["binding"]["region"], current["binding"]["region"]);
    assert_eq!(current["binding"]["grants"], json!([]));
    assert_eq!(current["binding"]["enabled"], false);
    f.remove(org).await?;
    assert!(f.change(org, restore).await.is_err());
    assert_eq!(current["binding"], f.view(p).await?["binding"]);
    f.system(json!({"action":"withdraw"})).await?;
    assert!(f.change(org, json!({"action":"install"})).await.is_err());
    f.change(p, approve()).await?;
    f.change(p, json!({"action":"enable"})).await?;
    f.change(p, json!({"action":"disable"})).await?;
    assert!(
        f.system(json!({"action":"drop_schema","confirm_app":"fixture-sync"}))
            .await
            .is_err()
    );
    f.remove(p).await?;
    assert!(
        f.system(json!({"action":"drop_schema","confirm_app":"fixture-sync"}))
            .await
            .is_err()
    );
    Ok(())
}

#[laravel::test]
async fn credentials_cannot_cross_project_boundaries(_app: Application) -> laravel::Result<()> {
    let f = Box::pin(Fixture::new(true)).await?;
    f.ready(f.version).await?;
    let a = f.scope(Some(project(f.org, "VAULTA").await?.id));
    let b = f.scope(Some(project(f.org, "VAULTB").await?.id));
    for (scope, secret) in [(a, "test-value-a"), (b, "test-value-b")] {
        f.change(scope, json!({"action":"install"})).await?;
        let mut input = approve();
        input["settings"]["secrets"] = json!({"token":secret});
        f.change(scope, input).await?;
        let state = f.view(scope).await?;
        assert_eq!(state["binding"]["secrets"], json!(["token"]));
        assert!(!state.to_string().contains(secret));
        assert!(!f.control().await?.to_string().contains(secret));
    }
    let source = f.view(a).await?["binding"]["installation"].as_i64().unwrap();
    let target = f.view(b).await?["binding"]["installation"].as_i64().unwrap();
    db::query!(
        "UPDATE app_credentials SET ciphertext=(SELECT ciphertext FROM app_credentials WHERE installation={source})
        WHERE installation={target}"
    )
    .statement()
    .await?;
    assert!(f.change(b, json!({"action":"enable"})).await.is_err());
    f.change(a, json!({"action":"enable"})).await?;
    f.remove(a).await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM app_credentials WHERE installation={source}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}

#[laravel::test]
async fn global_policy_bootstrap_blocks_and_permissions_are_explicit(_app: Application) -> laravel::Result<()> {
    let f = Box::pin(Fixture::new(false)).await?;
    let s = f.scope(None);
    f.ready(f.version).await?;
    f.policy(false).await?;
    let first = f.view(s).await?;
    assert!(first["binding"]["policy"].is_number());
    assert_eq!(first["binding"]["enabled"], false);
    assert_eq!(first["binding"]["grants"], json!([]));
    f.remove(s).await?;
    f.policy(true).await?;
    assert!(f.view(s).await?["binding"].is_null());
    let control = f.control().await?;
    let progress = control["progress"]
        .as_array()
        .and_then(|entries| entries.iter().find(|entry| entry["org"] == f.org))
        .expect("missing progress entry for fixture org");
    assert_eq!(progress["outcome"], "blocked");
    let org_revision = f.view(s).await?["revision"].clone();
    f.system(json!({"action":"resolve","org":f.org,"org_revision":org_revision}))
        .await?;
    let mut input = approve();
    input["settings"]["activate_required"] = json!(true);
    f.change(s, input).await?;
    assert!(f.change(s, json!({"action":"disable"})).await.is_err());
    assert!(f.remove(s).await.is_err());
    let second = create_organization_with_defaults(&f.owner, "Second tenant", None).await?;
    let scope = Scope {
        organization_id: second.id,
        project_id: None,
    };
    let other = f.view(scope).await?;
    assert_eq!(other["required"], true);
    assert_eq!(other["binding"]["enabled"], false);
    assert!(other["binding"]["approved_by"].is_null());
    assert_ne!(other["binding"]["region"], f.view(s).await?["binding"]["region"]);
    f.system(json!({"action":"remove_policy","uninstall":false})).await?;
    f.drain().await?;
    assert!(f.view(s).await?["binding"]["policy"].is_null());
    f.change(s, json!({"action":"disable"})).await?;
    f.policy(true).await?;
    assert!(f.view(s).await?["binding"]["policy"].is_null());
    f.system(json!({"action":"resolve","org":f.org,"org_revision":f.view(s).await?["revision"]}))
        .await?;
    assert_eq!(f.view(s).await?["binding"]["enabled"], false);
    f.system(json!({"action":"remove_policy","uninstall":true})).await?;
    f.drain().await?;
    assert!(f.view(s).await?["binding"].is_null());
    assert_eq!(f.view(s).await?["regions"].as_array().unwrap().len(), 2);
    assert!(!f.view(scope).await?["binding"].is_null());
    Ok(())
}

#[laravel::test]
async fn native_to_wasm_and_rollback_preserve_disabled_and_revoked_grants(_app: Application) -> laravel::Result<()> {
    let f = Box::pin(Fixture::new(false)).await?;
    f.ready(f.version).await?;
    let s = f.scope(None);
    f.change(s, json!({"action":"install"})).await?;
    f.change(s, approve()).await?;
    f.change(s, json!({"action":"enable"})).await?;
    let original = f.view(s).await?;
    let mut next = f.release.clone();
    let mut support = f.support.clone();
    next.origin = Origin::ReviewedPackage;
    next.digest = "b".repeat(64);
    next.manifest.version = "2.0.0".into();
    next.manifest.capabilities.push(Capability::KvRead);
    support.capabilities.insert(Capability::KvRead);
    let id = catalog::admit(&f.admin, &next, &support).await?;
    f.ready(id).await?;
    let switch = |row: &Value, id| json!({"action":"switch","release":id,"installation":row["binding"]["installation"],"generation":row["binding"]["generation"]});
    f.system(switch(&original, id)).await?;
    let changed = f.view(s).await?;
    assert_eq!(changed["binding"]["enabled"], false);
    assert_eq!(changed["current"]["runtime"], "wasm");
    assert_ne!(changed["binding"]["generation"], original["binding"]["generation"]);
    assert!(f.change(s, json!({"action":"enable"})).await.is_err());
    let mut revoke = approve();
    revoke["settings"]["grants"] = json!([]);
    f.change(s, revoke).await?;
    f.system(switch(&f.view(s).await?, f.version)).await?;
    assert_eq!(f.view(s).await?["binding"]["grants"], json!([]));
    f.change(s, approve()).await?;
    f.deploy(f.version, Deployment::Revoke).await?;
    assert!(f.change(s, json!({"action":"enable"})).await.is_err());
    Ok(())
}

#[laravel::test]
async fn required_overlay_invalidates_project_jobs_even_after_detach(_app: Application) -> laravel::Result<()> {
    let f = Box::pin(Fixture::new(false)).await?;
    f.ready(f.version).await?;
    let p = project(f.org, "PRJABA").await?;
    let s = f.scope(Some(p.id));
    f.change(s, json!({"action":"install"})).await?;
    f.change(s, approve()).await?;
    f.change(s, json!({"action":"enable"})).await?;
    let before = f.view(s).await?;
    let caller = Caller {
        user: &f.owner,
        source: Source::Worker,
        token_id: None,
    };
    let request = Invocation {
        actor_id: f.owner.id,
        token_id: None,
        scope: s,
        resource: Resource::Project(p.id),
        source: Source::Worker,
        app_id: f.release.manifest.id.clone(),
        installation_id: before["binding"]["installation"].as_u64().unwrap(),
        generation: before["binding"]["generation"].as_u64().unwrap(),
        digest: f.release.digest.clone(),
        operation_id: "overlay".into(),
        deadline_ms: laravel::now().timestamp().as_millisecond() as u64 + 25_000,
        required: f.support.capabilities.clone(),
    };
    let cap = Reservation {
        bytes: 128,
        milliseconds: 30_000,
    };
    let id = Box::pin(catalog::reserve(&caller, &request, &f.support, cap)).await?;
    f.policy(true).await?;
    assert_eq!(f.view(s).await?["inherited"], true);
    assert_eq!(
        db::query!("SELECT status FROM app_runs WHERE id={id}")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("cancelled")
    );
    f.system(json!({"action":"remove_policy","uninstall":false})).await?;
    f.drain().await?;
    let after = f.view(s).await?;
    assert_eq!(after["binding"]["installation"], before["binding"]["installation"]);
    assert_eq!(after["binding"]["enabled"], true);
    assert_eq!(after["binding"]["grants"], before["binding"]["grants"]);
    assert_ne!(after["binding"]["generation"], before["binding"]["generation"]);
    assert!(
        Box::pin(catalog::begin(&caller, &request, &f.support, id))
            .await
            .is_err()
    );
    let org_id = f.org as i64;
    assert_eq!(
        db::query!("SELECT count(*) FROM app_events WHERE org={org_id} AND kind='required_scope_changed'")
            .scalar::<i64>()
            .await?,
        Some(2)
    );
    Ok(())
}

#[laravel::test]
async fn failed_rollout_resumes_at_uncommitted_organization_without_replaying_the_first(
    _app: Application,
) -> laravel::Result<()> {
    use integration_sdk::app_manifest::{ConfigField, FieldType};
    let mut f = Box::pin(Fixture::new(false)).await?;
    let extra = create_organization_with_defaults(&f.owner, "Needs configuration", None).await?;
    let first = f.scope(None);
    let second = Scope {
        organization_id: extra.id,
        project_id: None,
    };
    let mut initial = f.release.clone();
    initial.digest = "e".repeat(64);
    initial.manifest.config.push(ConfigField {
        key: "old".to_owned(),
        kind: FieldType::Int64,
        required: false,
    });
    let old = catalog::admit(&f.admin, &initial, &f.support).await?;
    f.ready(old).await?;
    f.policy(false).await?;
    let mut settings = approve();
    settings["settings"]["config"] = json!({"old":42});
    let input = serde_json::from_value(command(second, &f.view(second).await?, settings)).unwrap();
    Box::pin(catalog::tenant(&f.owner, extra.id, input)).await?;
    f.ready(f.version).await?;
    // Inline dispatch may return the error immediately; deferred dispatch
    // reaches the same failure when the durable cursor is drained here.
    let failed = f.policy(false).await;
    assert!(failed.is_err());
    let state = f.control().await?;
    assert_eq!(state["policy"]["failed_org"], extra.id);
    assert_eq!(state["policy"]["after_org"], f.org);
    let applied = f.view(first).await?;
    assert_eq!(applied["binding"]["release"], f.version);
    assert_eq!(f.view(second).await?["binding"]["release"], old);
    let fix = serde_json::from_value(command(second, &f.view(second).await?, approve())).unwrap();
    Box::pin(catalog::tenant(&f.owner, extra.id, fix)).await?;
    let original = f.admin.id as i64;
    db::query!("UPDATE users SET is_super_admin=false WHERE id={original}")
        .statement()
        .await?;
    assert!(
        Box::pin(catalog::run_batch(
            state["policy"]["id"].as_i64().unwrap(),
            state["policy"]["revision"].as_i64().unwrap()
        ))
        .await
        .is_err()
    );
    f.admin = User::factory().super_admin().create().await?;
    f.system(json!({"action":"resume"})).await?;
    f.drain().await?;
    assert_eq!(applied["binding"], f.view(first).await?["binding"]);
    assert_eq!(f.view(second).await?["binding"]["release"], f.version);
    let resumed = f.control().await?;
    assert_eq!(resumed["policy"]["done"], true);
    assert_eq!(resumed["policy"]["actor"], original);
    assert_eq!(resumed["policy"]["executor"], f.admin.id);
    assert_eq!(resumed["policy"]["revision"], state["policy"]["revision"]);
    Ok(())
}

#[laravel::test]
async fn local_grants_with_no_required_settings_can_auto_enable(_app: Application) -> laravel::Result<()> {
    let f = Box::pin(Fixture::new(false)).await?;
    let mut local = f.release.clone();
    local.manifest.id = "my-notes".into();
    local.manifest.capabilities = vec![Capability::KvRead];
    local.digest = "d".repeat(64);
    let mut support = f.support.clone();
    support.capabilities.insert(Capability::KvRead);
    let id = catalog::admit(&f.admin, &local, &support).await?;
    let revision = |state: &Value| {
        state["apps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["product"]["app"] == "my-notes")
            .unwrap()["product"]["revision"]
            .as_i64()
            .unwrap()
    };
    for step in [
        Deployment::Begin,
        Deployment::Ready {
            schema_version: 0,
            kv_version: 1,
        },
    ] {
        let rev = revision(&catalog::system_catalog(&f.admin).await?);
        catalog::deployment(&f.admin, "my-notes", id, rev, step).await?;
    }
    for change in [
        json!({"action":"distribute","release":id}),
        json!({"action":"policy","required":false,"auto_enable":true,"defaults":{},"grants":["kv:read"]}),
    ] {
        let rev = revision(&catalog::system_catalog(&f.admin).await?);
        let input = serde_json::from_value(json!({"app":"my-notes","revision":rev,"change":change})).unwrap();
        Box::pin(catalog::system(&f.admin, input)).await?;
    }
    let org = create_organization_with_defaults(&f.owner, "Local data only", None).await?;
    let row = f
        .view(Scope {
            organization_id: org.id,
            project_id: None,
        })
        .await?;
    assert_eq!(row["binding"]["enabled"], true);
    assert_eq!(row["binding"]["approved_by"], f.admin.id);
    Ok(())
}
