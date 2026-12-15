//! Explicit tenant decisions in isolated PostgreSQL; no production bypass.
use app::actions::{
    apps::{catalog, namespace::SYNC_IDS},
    organizations::bootstrap::create_organization_with_defaults,
    sync::{
        apps, snapshot,
        wizard::{self, Actor},
    },
};
use app::models::User;
use integration_sdk::app_manifest::AppManifest;
use laravel::{db, testing::prelude::*};
use serde_json::Value;

pub(super) async fn change(actor: Actor, provider: &str, project: Option<i64>, change: Value) -> laravel::Result<()> {
    let Actor { org, user } = actor;
    let owner = User::find_or_fail(user as u64).await?;
    let scope = project.unwrap_or(0);
    let app = format!("sync-{provider}");
    let command=db::query!("SELECT jsonb_build_object('organization_id',{org}::bigint,'project_id',NULLIF({scope}::bigint,0),
        'app',p.app,'catalog_revision',p.revision,'org_revision',COALESCE(r.revision,0),'revision',COALESCE(s.revision,0))
        FROM app_products p LEFT JOIN app_scopes r ON r.app=p.app AND r.org={org} AND r.scope=0
        LEFT JOIN app_scopes s ON s.app=p.app AND s.org={org} AND s.scope={scope} WHERE p.app={app}")
        .scalar::<Value>().await?.or_abort(404)?;
    let mut input = command;
    input["change"] = change;
    Box::pin(catalog::tenant(
        &owner,
        org as u64,
        serde_json::from_value(input).unwrap(),
    ))
    .await
}

async fn configure(actor: Actor, provider: &str, project: Option<i64>) -> laravel::Result<()> {
    change(
        actor,
        provider,
        project,
        json!({"action":"configure","settings":{"grants":["sync:read"],
        "config":{"source_verified":true},"secrets":{},"activate_required":false}}),
    )
    .await?;
    change(actor, provider, project, json!({"action":"enable"})).await
}

pub(super) async fn grant(actor: Actor, provider: &str, project: Option<i64>) -> laravel::Result<i64> {
    change(actor, provider, project, json!({"action":"install"})).await?;
    configure(actor, provider, project).await?;
    let org = actor.org;
    let scope = project.unwrap_or(0);
    let app = format!("sync-{provider}");
    db::query!("SELECT installation FROM app_bindings WHERE org={org} AND scope={scope} AND app={app}")
        .scalar::<i64>()
        .await?
        .or_abort(404)
}

/// Graph-only unit fixtures have no REST transport. Use the real pinned
/// offline registration path rather than manufacturing a legacy connection.
pub(super) async fn offline(user: i64, org: i64, instance: &str) -> laravel::Result<i64> {
    use sha2::{Digest, Sha256};
    let actor = Actor { user, org };
    let id =
        match db::query!("SELECT installation FROM app_bindings WHERE org={org} AND scope=0 AND app='sync-redmine'")
            .scalar::<i64>()
            .await?
        {
            Some(id) => id,
            None => grant(actor, "redmine", None).await?,
        };
    snapshot::register(actor, &hex::encode(Sha256::digest(instance.as_bytes())), id, None).await
}

async fn fresh(name: &str) -> laravel::Result<(User, Actor)> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, name, None).await?.id as i64;
    let actor = Actor {
        org,
        user: owner.id as i64,
    };
    Ok((owner, actor))
}

#[laravel::test]
async fn all_twelve_opt_in_one_at_a_time_and_no_legacy_activation(app: Application) -> laravel::Result<()> {
    let (owner, actor) = fresh("Explicit apps").await?;
    let (_, other) = fresh("No inheritance across tenants").await?;
    assert_eq!(apps::options(actor).await?["sources"], json!([]));
    // The concurrent ledger test commits rows in a separate tenant in this slot.
    let org = actor.org;
    let sibling = other.org;
    assert_eq!(
        db::query!("SELECT count(*) FROM app_bindings WHERE org IN ({org},{sibling})")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_app_links l JOIN sync_connections c ON c.id=l.connection_id
        WHERE c.organization_id IN ({org},{sibling})"
        )
        .scalar::<i64>()
        .await?,
        Some(0)
    );
    let count = db::query!(
        "SELECT count(*) FROM sync_app_products a JOIN app_products p USING(app)
        JOIN app_releases r ON r.id=a.release WHERE p.display_name IS NOT NULL
        AND r.digest=encode(sha256(convert_to('native:sync-v1:'||r.manifest::text,'UTF8')),'hex')"
    )
    .scalar::<i64>()
    .await?;
    assert_eq!(count, Some(12));
    for name in SYNC_IDS {
        let provider = &name[5..];
        let manifest = db::query!(
            "SELECT r.manifest FROM sync_app_products a JOIN app_releases r ON r.id=a.release
            WHERE a.app={name} AND r.origin='official' AND r.runtime='native' AND r.publisher='compasify'"
        )
        .scalar::<Value>()
        .await?
        .or_abort(404)?;
        let parsed = AppManifest::parse(&serde_json::to_vec(&manifest).unwrap()).unwrap();
        assert_eq!(parsed.id, name);
        change(actor, provider, None, json!({"action":"install"})).await?;
        assert!(change(actor, provider, None, json!({"action":"enable"})).await.is_err());
        assert_eq!(apps::options(actor).await?["sources"], json!([]));
        configure(actor, provider, None).await?;
        let visible = apps::options(actor).await?;
        let rows = visible["sources"].as_array().unwrap();
        if provider == "github" {
            assert_eq!(rows[0]["name"], "GitHub");
        }
        for candidate in SYNC_IDS {
            assert_eq!(rows.iter().any(|x| x["provider"] == &candidate[5..]), candidate == name);
        }
        let id = rows[0]["installation"].as_i64().unwrap();
        assert_eq!(apps::options(other).await?["sources"], json!([]));
        assert!(snapshot::register(other, &"a".repeat(64), id, None).await.is_err());
        change(actor, provider, None, json!({"action":"disable"})).await?;
        assert_eq!(apps::options(actor).await?["sources"], json!([]));
        change(
            actor,
            provider,
            None,
            json!({"action":"uninstall","confirm_installation":id,
            "confirm_records":0,"confirm_projects":[]}),
        )
        .await?;
        assert_eq!(apps::options(actor).await?["sources"], json!([]));
    }
    app.get("/admin/sync/redmine").acting_as(&owner).await.assert_ok();
    assert_eq!(
        db::query!("SELECT count(*) FROM sync_connections WHERE organization_id IN ({org},{sibling})")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_runs r JOIN sync_connections c ON c.id=r.connection_id
        WHERE c.organization_id IN ({org},{sibling})"
        )
        .scalar::<i64>()
        .await?,
        Some(0)
    );
    wizard::connection(actor, "sample").await?;
    assert!(wizard::connection(actor, "redmine").await.is_err());
    Ok(())
}

#[laravel::test]
async fn jira_archive_checks_every_project_before_import(app: Application) -> laravel::Result<()> {
    let (owner, actor) = fresh("Archive targets").await?;
    let sample = wizard::connection(actor, "sample").await?["connection_id"]
        .as_i64()
        .unwrap();
    let local = wizard::provision(actor, sample, "LOCAL", "Local").await?["id"]
        .as_i64()
        .unwrap();
    wizard::provision(actor, sample, "OTHER", "Other").await?;
    grant(actor, "jira", Some(local)).await?;
    let project = json!({"key":"LOCAL","issues":[{"key":"LOCAL-1","summary":"Scoped issue"}]});
    for key in ["OTHER", "NEW"] {
        let payload = json!({"projects":[project,{"key":key}]}).to_string();
        app.post("/admin/importer")
            .acting_as(&owner)
            .json(json!({"source_type":"jira_json","payload":payload}))
            .await
            .assert_status(422);
    }
    let org = actor.org;
    assert_eq!(
        db::query!("SELECT count(*) FROM projects WHERE organization_id={org} AND key='NEW'")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    assert_eq!(
        db::query!("SELECT count(*) FROM issues WHERE project_id={local}")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    let revision = db::query!("SELECT max(revision) FROM app_scopes WHERE app='sync-jira' AND org={org}")
        .scalar::<i64>()
        .await?;
    for (source, payload) in [
        ("jira_json", json!({"projects":[project]}).to_string()),
        (
            "jira_csv",
            "Project key,Issue key,Summary\nLOCAL,LOCAL-2,Scoped CSV".to_string(),
        ),
    ] {
        let response: Value = app
            .post("/admin/importer")
            .acting_as(&owner)
            .json(json!({"source_type":source,"payload":payload}))
            .await
            .assert_status(201)
            .json();
        assert_eq!(response["summary"]["issues_imported"], 1);
    }
    let id = db::query!("SELECT max(id) FROM import_jobs WHERE organization_id={org}")
        .scalar::<i64>()
        .await?
        .unwrap();
    change(actor, "jira", Some(local), json!({"action":"disable"})).await?;
    change(actor, "jira", Some(local), json!({"action":"enable"})).await?;
    let queued = app::jobs::ImportJiraArchive {
        import_job_id: id as u64,
        revision,
    };
    queued.clone().handle().await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM issues WHERE project_id={local}")
            .scalar::<i64>()
            .await?,
        Some(2)
    );
    assert_eq!(
        db::query!("SELECT status FROM import_jobs WHERE id={id}")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("failed")
    );
    db::query!("UPDATE import_jobs SET file_path='imports/missing-archive-test',finished_at=NULL WHERE id={id}")
        .statement()
        .await?;
    queued.handle().await?;
    let failed = app::models::ImportJob::find_or_fail(id as u64).await?;
    assert!(failed.finished_at.is_some());
    assert_eq!(
        failed.error_log.as_array().unwrap().last().unwrap(),
        "Cannot read the Jira import file."
    );
    Ok(())
}

#[laravel::test]
async fn explicit_snapshot_target_stale_lease_and_owner_relink(_app: Application) -> laravel::Result<()> {
    let (_, actor) = fresh("Offline authority").await?;
    let (_, other) = fresh("Isolated").await?;
    let options = wizard::connection(actor, "sample").await?;
    let sample = options["connection_id"].as_i64().unwrap();
    let mut projects = vec![];
    for key in ["LOCAL", "OTHER"] {
        projects.push(
            wizard::provision(actor, sample, key, key).await?["id"]
                .as_i64()
                .unwrap(),
        );
    }
    let one = Some(projects[0]);
    let id = grant(actor, "redmine", one).await?;
    let fp = "b".repeat(64);
    let connection = snapshot::register(actor, &fp, id, None).await?;
    let mut map = app::actions::sync::graph::Bindings::default();
    map.projects.insert(99403, projects[0]);
    let ticket = snapshot::preflight(actor, connection, &map).await?;
    map.projects.insert(99404, projects[1]);
    assert!(snapshot::preflight(actor, connection, &map).await.is_err());
    map.projects.remove(&99404);
    let revision_id = app::actions::sync::revise(actor.user, actor.org, connection, &json!({})).await?;
    let request = app::actions::sync::Request {
        actor_id: actor.user,
        organization_id: actor.org,
        connection_id: connection,
        revision_id,
        scope: "unit".into(),
        mode: integration_sync::Mode::Mirror,
    };
    let lease = app::actions::sync::start(&request).await?;
    change(actor, "redmine", one, json!({"action":"disable"})).await?;
    assert!(snapshot::preflight(actor, connection, &map).await.is_err());
    change(actor, "redmine", one, json!({"action":"enable"})).await?;
    assert!(app::actions::sync::checkpoint(&lease).await.is_err());
    assert!(snapshot::register(other, &fp, id, Some(connection)).await.is_err());
    assert!(
        snapshot::register(actor, &"c".repeat(64), id, Some(connection))
            .await
            .is_err()
    );
    assert_eq!(snapshot::register(actor, &fp, id, Some(connection)).await?, connection);
    assert_ne!(snapshot::preflight(actor, connection, &map).await?, ticket);
    assert!(app::actions::sync::checkpoint(&lease).await.is_err());
    Ok(())
}

pub(super) async fn uninstall(actor: Actor) -> laravel::Result<()> {
    use integration_sdk::app_grants::Scope;
    let owner = User::find_or_fail(actor.user as u64).await?;
    let state = catalog::tenant_catalog(
        &owner,
        Scope {
            organization_id: actor.org as u64,
            project_id: None,
        },
    )
    .await?;
    let row = state["apps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["app"] == "sync-redmine")
        .unwrap();
    change(
        actor,
        "redmine",
        None,
        json!({"action":"uninstall","confirm_installation":row["binding"]["installation"],
        "confirm_records":row["binding"]["records"],"confirm_projects":row["projects"]}),
    )
    .await
}

/// Ineligible heads sort *before* the live row for both scheduler windows.
/// A second tenant used to fill the window cannot access the live tenant.
pub(super) async fn fill_disabled() -> laravel::Result<()> {
    let actor = fill_exchange_batch().await?;
    change(actor, "redmine", None, json!({"action":"disable"})).await
}

async fn fill_exchange_batch() -> laravel::Result<Actor> {
    let (_, actor) = fresh("Disabled scheduler tenant").await?;
    let installation = grant(actor, "redmine", None).await?;
    let Actor { org, user } = actor;
    db::query!(
        "INSERT INTO sync_connections(organization_id,provider,instance_fingerprint,can_read,can_write,created_by)
        SELECT {org},'redmine',lpad(i::text,64,'0'),true,false,{user} FROM generate_series(1,105) i"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO sync_app_links(connection_id,installation,generation,scope,targets)
        SELECT c.id,b.installation,b.generation,b.scope,jsonb_build_object() FROM sync_connections c
        JOIN app_bindings b ON b.org=c.organization_id WHERE b.installation={installation}"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO sync_redmine_connections(connection_id,settings_cipher,discovery_cipher,state,scheduled,due_at)
        SELECT id,'fixture','fixture','ready',true,now()-interval '1 day' FROM sync_connections WHERE organization_id={org}").statement().await?;
    db::query!(
        "INSERT INTO sync_mapping_revisions(connection_id,rules,created_by,app_epoch)
        SELECT connection_id,jsonb_build_object(),{user},epoch FROM sync_app_links WHERE installation={installation}"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO sync_exchange_modes(connection_id,revision_id,generation,instance,mode,strategy,app_epoch)
        SELECT v.connection_id,v.id,1,'inactive-'||v.connection_id,'bidirectional','queue',v.app_epoch
        FROM sync_mapping_revisions v JOIN sync_app_links l USING(connection_id) WHERE l.installation={installation}"
    )
    .statement()
    .await?;
    Ok(actor)
}

#[laravel::test]
async fn exchange_rotates_even_when_session_validation_fails(_app: Application) -> laravel::Result<()> {
    fill_exchange_batch().await?;
    app::actions::sync::exchange::dispatch_due().await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM sync_exchange_modes WHERE last_selected_at IS NULL")
            .scalar::<i64>()
            .await?,
        Some(5)
    );
    db::query!("UPDATE sync_exchange_modes SET last_selected_at=last_selected_at-interval '2 minutes'")
        .statement()
        .await?;
    app::actions::sync::exchange::dispatch_due().await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM sync_exchange_modes WHERE last_selected_at IS NULL")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    Ok(())
}

#[laravel::test]
async fn incompatible_package_never_displaces_the_native_trello_binding(_app: Application) -> laravel::Result<()> {
    use integration_sdk::app_manifest::{Capability, HostSupport, Origin, Release, Runtime};
    let (_, actor) = fresh("Pinned Trello").await?;
    let installation = grant(actor, "trello", None).await?;
    let before = apps::options(actor).await?;
    let generation = before["sources"][0]["generation"]
        .as_str()
        .unwrap()
        .parse::<i64>()
        .unwrap();
    let admin = User::factory().super_admin().create().await?;
    let raw = db::query!(
        "SELECT r.manifest FROM sync_app_products a JOIN app_releases r ON r.id=a.release WHERE a.app='sync-trello'"
    )
    .scalar::<Value>()
    .await?
    .or_abort(404)?;
    let mut manifest = AppManifest::parse(&serde_json::to_vec(&raw).unwrap()).unwrap();
    manifest.version = "2.0.0".into();
    manifest.capabilities.push(Capability::KvRead);
    let support = HostSupport {
        runtimes: [Runtime::Native, Runtime::Wasm].into(),
        capabilities: [Capability::SyncRead, Capability::KvRead].into(),
        issue_panel: false,
    };
    let release = Release {
        manifest,
        digest: "d".repeat(64),
        publisher_id: "compasify".into(),
        origin: Origin::ReviewedPackage,
    };
    let id = Box::pin(catalog::admit(&admin, &release, &support)).await?;
    async fn revision() -> laravel::Result<i64> {
        db::query!("SELECT revision FROM app_products WHERE app='sync-trello'")
            .scalar::<i64>()
            .await?
            .or_abort(409)
    }
    for change in [
        catalog::Deployment::Begin,
        catalog::Deployment::Ready {
            schema_version: 0,
            kv_version: 1,
        },
    ] {
        Box::pin(catalog::deployment(
            &admin,
            "sync-trello",
            id,
            revision().await?,
            change,
        ))
        .await?;
    }
    let command = catalog::SystemCommand {
        app: "sync-trello".into(),
        revision: revision().await?,
        change: catalog::Control::Switch {
            installation,
            generation,
            release: id,
        },
    };
    assert!(Box::pin(catalog::system(&admin, command)).await.is_err());
    assert_eq!(before, apps::options(actor).await?);
    Ok(())
}

// Populate the real operator configuration *before* installing anything. A
// stale binding acts as an I/O tripwire: 409 would mean that the server
// constructed a driver and selected this alias instead of rejecting it.
fn configured_sources(url: &str, route: Option<(Actor, Value)>) -> Application {
    let builder = app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .replace_env(laravel::config::Env::default())
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_KEY", "0123456789abcdef0123456789abcdef"),
            ("DATABASE_URL", url),
            ("DB_MAX_CONNECTIONS", "4"),
            ("BCRYPT_ROUNDS", "4"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("CACHE_STORE", "memory"),
            ("BROADCAST_CONNECTION", "discard"),
            ("INERTIA_SSR", "false"),
            ("SEARCH_ENGINE", "database"),
            ("OTEL_SDK_DISABLED", "true"),
        ]);
    let Some((actor, mapping)) = route else {
        return builder.create();
    };
    let profile = |settings: Value| {
        json!([{"alias":"pilot","actor_id":actor.user,"organization_id":actor.org,
        "mapping":mapping,"settings":settings}])
        .to_string()
    };
    let mut builder = builder.with_env(
        "SYNC_JIRA_SOURCES",
        profile(json!({"variant":"cloud","project_id":7,
            "base_url":"https://example.atlassian.net","username":"operator@example.org","token":"synthetic"})),
    );
    for (provider, fixture) in [
        (
            "linear",
            include_str!("../../crates/sync-linear/tests/fixtures/catalog.json"),
        ),
        (
            "github",
            include_str!("../../crates/sync-github/tests/fixtures/catalog.json"),
        ),
        (
            "gitlab",
            include_str!("../../crates/sync-gitlab/tests/fixtures/catalog.json"),
        ),
        (
            "trello",
            include_str!("../../crates/sync-catalog/tests/fixtures/trello/catalog.json"),
        ),
        (
            "asana",
            include_str!("../../crates/sync-catalog/tests/fixtures/asana/catalog.json"),
        ),
        (
            "clickup",
            include_str!("../../crates/sync-catalog/tests/fixtures/clickup/catalog.json"),
        ),
        (
            "monday",
            include_str!("../../crates/sync-catalog/tests/fixtures/monday/catalog.json"),
        ),
        (
            "youtrack",
            include_str!("../../crates/sync-catalog/tests/fixtures/youtrack/catalog.json"),
        ),
        (
            "openproject",
            include_str!("../../crates/sync-catalog/tests/fixtures/openproject/catalog.json"),
        ),
        (
            "plane",
            include_str!("../../crates/sync-catalog/tests/fixtures/plane/catalog.json"),
        ),
    ] {
        let settings = serde_json::from_str::<Value>(fixture).unwrap()["settings"].clone();
        builder = builder.with_env(
            format!("SYNC_{}_SOURCES", provider.to_ascii_uppercase()),
            profile(settings),
        );
    }
    builder.create()
}

async fn configured_route(app: &Application, owner: &User, provider: &str, allowed: bool) -> laravel::Result<()> {
    let jira = provider == "jira";
    let base = if jira {
        "/admin/sync/jira".to_owned()
    } else {
        format!("/admin/sync/catalog/{provider}")
    };
    let list: Value = app.get(&base).acting_as(owner).await.assert_ok().json();
    if allowed {
        let rows = list["sources"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{provider}");
        assert_eq!(rows[0]["alias"], "pilot");
        assert!(rows[0].get("settings").is_none());
    } else {
        assert_eq!(list, json!({"sources":[]}), "{provider}");
        let mut input = json!({"binding":"0".repeat(64)});
        if jira {
            input["incremental"] = json!(false);
        }
        app.post(&format!("{base}/pilot/preview"))
            .acting_as(owner)
            .json(input)
            .await
            .assert_status(404);
    }
    Ok(())
}

#[laravel::test]
async fn configured_profiles_obey_installation_scope_and_direct_routes(_app: Application) -> laravel::Result<()> {
    // Configuration is fixed at boot. Build the fixture and its HTTP client
    // against the same leased, disposable slot; a second refresh_database()
    // would allocate an unrelated slot without the real actor/project IDs.
    let (slot, url) = super::snapshot_fence::leased_database().await?;
    let setup = configured_sources(url.as_str(), None);
    let (owner, actor, project, wrong, sample, mapping) = setup
        .scope(async || {
            assert_eq!(
                db::query!("SELECT current_database()::text")
                    .scalar::<String>()
                    .await?
                    .as_ref(),
                Some(&slot)
            );
            let (owner, actor) = fresh(&laravel::str::random(16)).await?;
            let options = wizard::connection(actor, "sample").await?;
            let sample = options["connection_id"].as_i64().unwrap();
            let project = wizard::provision(actor, sample, "DEST", "Destination").await?["id"]
                .as_i64()
                .unwrap();
            let wrong = wizard::provision(actor, sample, "OTHER", "Other").await?["id"]
                .as_i64()
                .unwrap();
            let org = actor.org;
            let epic = db::query!("SELECT id FROM issue_types WHERE organization_id={org} AND slug='epic'")
                .scalar::<i64>()
                .await?
                .or_abort(404)?;
            let mapping = json!({"project_id":project, "tracker_id":options["trackers"][0]["id"],
        "epic_tracker_id":epic, "priority_id": options["priorities"][0]["id"],
        "statuses":{"3":options["statuses"][0]["id"]},"readers":[actor.user]});
            Ok::<_, laravel::Error>((owner, actor, project, wrong, sample, mapping))
        })
        .await?;
    let app = configured_sources(url.as_str(), Some((actor, mapping)));
    app.scope(async || {
        assert_eq!(
            db::query!("SELECT current_database()::text")
                .scalar::<String>()
                .await?
                .as_ref(),
            Some(&slot)
        );
        let routes = SYNC_IDS
            .into_iter()
            .map(|id| &id[5..])
            .filter(|p| *p != "redmine")
            .collect::<Vec<_>>();
        assert_eq!(routes.len(), 11);
        for &provider in &routes {
            Box::pin(configured_route(&app, &owner, provider, false)).await?;
            let other = grant(actor, provider, Some(wrong)).await?;
            Box::pin(configured_route(&app, &owner, provider, false)).await?;
            change(
                actor,
                provider,
                Some(wrong),
                json!({"action":"uninstall","confirm_installation":other,
                "confirm_records":0,"confirm_projects":[]}),
            )
            .await?;
            let scope = Some(project);
            change(actor, provider, scope, json!({"action":"install"})).await?;
            Box::pin(configured_route(&app, &owner, provider, false)).await?;
            configure(actor, provider, scope).await?;
            let choices = apps::wizard_sources(actor).await?;
            let rows = choices["sources"].as_array().unwrap();
            assert_eq!(rows.len(), 1, "{provider}");
            assert_eq!(rows[0]["provider"], provider);
            let id = rows[0]["installation"].as_i64().unwrap();
            for &candidate in &routes {
                Box::pin(configured_route(&app, &owner, candidate, candidate == provider)).await?;
            }
            change(actor, provider, scope, json!({"action":"disable"})).await?;
            Box::pin(configured_route(&app, &owner, provider, false)).await?;
            change(
                actor,
                provider,
                scope,
                json!({"action":"uninstall","confirm_installation":id,
                "confirm_records":0,"confirm_projects":[]}),
            )
            .await?;
            Box::pin(configured_route(&app, &owner, provider, false)).await?;
        }
        assert_eq!(apps::wizard_sources(actor).await?["sources"], json!([]));
        app.assert_database_count("sync_connections", 1).await; // sample only
        app.assert_database_empty("sync_app_links").await;
        app.assert_database_empty("sync_catalog_reports").await;
        app.assert_database_empty("sync_runs").await;
        app.assert_database_empty("issues").await;
        let org = actor.org;
        db::query!("DELETE FROM sync_connections WHERE id={sample} AND organization_id={org} AND provider='sample'")
            .delete()
            .await?;
        Ok(())
    })
    .await
}

/// M13 acceptance: revoke each source without disturbing its remaining siblings.
/// No provider profile, outbound request, stored credential or migration is
/// needed for this test of the managed-app authority itself.
#[laravel::test]
async fn project_opt_ins_leave_sibling_generations_and_other_scopes_untouched(app: Application) -> laravel::Result<()> {
    let (_, actor) = fresh("Concurrent opt-ins").await?;
    let (_, other) = fresh("Separate tenant").await?;
    let sample = wizard::connection(actor, "sample").await?["connection_id"]
        .as_i64()
        .unwrap();
    let dest = wizard::provision(actor, sample, "DEST", "Destination").await?["id"]
        .as_i64()
        .unwrap();
    let sibling = wizard::provision(actor, sample, "SIDE", "Sibling").await?["id"]
        .as_i64()
        .unwrap();
    let org = actor.org;
    for name in SYNC_IDS {
        change(actor, &name[5..], Some(dest), json!({"action":"install"})).await?;
    }
    assert_eq!(apps::options(actor).await?["sources"], json!([]));
    for name in SYNC_IDS {
        configure(actor, &name[5..], Some(dest)).await?;
    }
    let initial = apps::options(actor).await?;
    let mut expected = initial["sources"].as_array().unwrap().clone();
    assert_eq!(expected.len(), 12);
    assert_eq!(apps::options(other).await?["sources"], json!([]));
    let off_target = db::query!(
        "SELECT count(*) FROM sync_app_products p
         CROSS JOIN LATERAL sync_app_effective({org},p.app,{sibling})"
    )
    .scalar::<i64>()
    .await?;
    assert_eq!(off_target, Some(0));
    let credentials = db::query!(
        "SELECT count(*) FROM app_credentials c JOIN app_bindings b USING(installation)
         JOIN sync_app_products p USING(app) WHERE b.org={org}"
    )
    .scalar::<i64>()
    .await?;
    assert_eq!(credentials, Some(0));
    for name in SYNC_IDS {
        let provider = &name[5..];
        let index = expected.iter().position(|r| r["provider"] == provider).unwrap();
        let removed = expected.remove(index);
        assert_eq!(removed["project_id"], dest);
        let id = removed["installation"].as_i64().unwrap();
        change(actor, provider, Some(dest), json!({"action":"disable"})).await?;
        assert_eq!(apps::options(actor).await?["sources"], json!(expected), "{provider}");
        change(
            actor,
            provider,
            Some(dest),
            json!({"action":"uninstall","confirm_installation":id,
                "confirm_records":0,"confirm_projects":[]}),
        )
        .await?;
        assert_eq!(apps::options(actor).await?["sources"], json!(expected), "{provider}");
    }
    app.assert_database_count("sync_connections", 1).await; // sample only
    app.assert_database_empty("sync_app_links").await;
    app.assert_database_empty("sync_runs").await;
    Ok(())
}

/// Relinking preserves the ledger, not authority to finish an old lease.
/// The other project keeps its original installation and connection.
#[laravel::test]
async fn reinstall_requires_relink_and_rejects_old_jobs_without_affecting_sibling(
    app: Application,
) -> laravel::Result<()> {
    use app::actions::sync::{Request, checkpoint, revise, start, stop};
    let (_, actor) = fresh("Reinstall isolation").await?;
    let sample = wizard::connection(actor, "sample").await?["connection_id"]
        .as_i64()
        .unwrap();
    let first = wizard::provision(actor, sample, "ALPHA", "Alpha").await?["id"]
        .as_i64()
        .unwrap();
    let second = wizard::provision(actor, sample, "BETA", "Beta").await?["id"]
        .as_i64()
        .unwrap();
    let scope = Some(first);
    let original = grant(actor, "redmine", scope).await?;
    let sibling = grant(actor, "redmine", Some(second)).await?;
    let fingerprint = "a".repeat(64);
    let connection = snapshot::register(actor, &fingerprint, original, None).await?;
    let neighbor = snapshot::register(actor, &"b".repeat(64), sibling, None).await?;
    let request = Request {
        actor_id: actor.user,
        organization_id: actor.org,
        connection_id: connection,
        revision_id: revise(actor.user, actor.org, connection, &json!({})).await?,
        scope: "first".into(),
        mode: integration_sync::Mode::Mirror,
    };
    let lease = start(&request).await?;
    let side = start(&Request {
        connection_id: neighbor,
        revision_id: revise(actor.user, actor.org, neighbor, &json!({})).await?,
        ..request.clone()
    })
    .await?;
    change(actor, "redmine", scope, json!({"action":"disable"})).await?;
    change(
        actor,
        "redmine",
        scope,
        json!({"action":"uninstall","confirm_installation":original,
            "confirm_records":0,"confirm_projects":[]}),
    )
    .await?;
    let replacement = grant(actor, "redmine", scope).await?;
    assert_ne!(original, replacement);
    assert_eq!(checkpoint(&lease).await.map(|_| ()).unwrap_err().status().as_u16(), 403);
    assert!(
        snapshot::register(actor, &fingerprint, sibling, Some(connection))
            .await
            .is_err()
    );
    assert_eq!(
        snapshot::register(actor, &fingerprint, replacement, Some(connection)).await?,
        connection
    );
    // Use a fresh scope so a busy checkpoint cannot explain the refusal.
    let mut retry = Request {
        scope: "retry".into(),
        ..request
    };
    assert_eq!(start(&retry).await.unwrap_err().status().as_u16(), 409);
    assert_eq!(stop(&lease, 0, true).await.unwrap_err().status().as_u16(), 409);
    retry.revision_id = revise(actor.user, actor.org, connection, &json!({})).await?;
    let fresh_lease = start(&retry).await?;
    stop(&fresh_lease, 0, true).await?;
    stop(&side, 0, true).await?;
    app.assert_database_count("sync_connections", 3).await; // sample and two original Redmine connections
    app.assert_database_count("sync_app_links", 2).await;
    app.assert_database_count("sync_runs", 3).await;
    Ok(())
}
