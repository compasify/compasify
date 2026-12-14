use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{OrgRole, OrganizationMember, User};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

fn wizard_app() -> Application {
    app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .create()
}

struct Fixture {
    actor: User,
    org: i64,
    connection: i64,
    mapping: Value,
}

impl Fixture {
    async fn new(app: &Application) -> laravel::Result<Self> {
        let actor = User::factory().create().await?;
        let org = create_organization_with_defaults(&actor, "Wizard owner", None)
            .await?
            .id as i64;
        let source: Value = app
            .post("/admin/sync/connections")
            .acting_as(&actor)
            .json(json!({"provider":"sample"}))
            .await
            .assert_ok()
            .json();
        assert_eq!(source["write"], false);
        let connection = source["connection_id"].as_i64().unwrap();
        let project: Value = app
            .post("/admin/sync/projects")
            .acting_as(&actor)
            .json(json!({"connection_id":connection,"key":"WIZ","name":"Sample import"}))
            .await
            .assert_ok()
            .json();
        let mapping = json!({"project_id":project["id"],"mode":"mirror","user_id":null,"role_id":null,
            "status_id":source["statuses"][0]["id"],"tracker_id":source["trackers"][0]["id"],
            "priority_id":source["priorities"][0]["id"],"custom_field_id":null});
        Ok(Self {
            actor,
            org,
            connection,
            mapping,
        })
    }

    fn revision_url(&self) -> String {
        format!("/admin/sync/connections/{}/revisions", self.connection)
    }

    async fn preview(&self, app: &Application) -> Value {
        let revision: Value = app
            .post(self.revision_url())
            .acting_as(&self.actor)
            .json(json!({"mapping":self.mapping}))
            .await
            .assert_ok()
            .json();
        app.post(format!("/admin/sync/revisions/{}/preview", revision["revision_id"]))
            .acting_as(&self.actor)
            .json(json!({}))
            .await
            .assert_ok()
            .json()
    }

    async fn confirm(&self, app: &Application, preview: &Value) -> Value {
        app.post("/admin/sync/runs")
            .acting_as(&self.actor)
            .json(approval(preview))
            .await
            .assert_ok()
            .json()
    }

    async fn step(&self, app: &Application, run: &Value) -> Value {
        app.post(format!("/admin/sync/runs/{}/steps", run["id"]))
            .acting_as(&self.actor)
            .json(json!({"active_run_id":run["active_run_id"],"index":run["processed"]}))
            .await
            .assert_ok()
            .json()
    }

    async fn control(&self, app: &Application, run: &Value, action: &str) -> Value {
        app.post(format!("/admin/sync/runs/{}/control/{action}", run["id"]))
            .acting_as(&self.actor)
            .json(json!({}))
            .await
            .assert_ok()
            .json()
    }

    async fn report(&self, app: &Application, run: &Value) -> Value {
        app.get(format!("/admin/sync/runs/{}/report", run["id"]))
            .acting_as(&self.actor)
            .await
            .assert_ok()
            .json()
    }

    async fn finish(&self, app: &Application, mut run: Value) -> Value {
        for _ in 0..3 {
            if run["state"] != "running" {
                break;
            }
            run = self.step(app, &run).await;
        }
        assert_eq!(run["state"], "completed", "{run}");
        run
    }
}

fn approval(preview: &Value) -> Value {
    json!({"revision_id":preview["revision_id"],"seal":preview["seal"]})
}

#[laravel::test(app = wizard_app)]
async fn preview_no_writes_apply_exact_then_pause_resume_and_replay(app: Application) -> laravel::Result<()> {
    // Other committed two-session fixtures retain immutable app history
    // in the leased slot. Compare the exact user and membership sets instead
    // of assuming this slot has never had an unrelated tenant.
    async fn identities() -> laravel::Result<Value> {
        db::query!(
            "SELECT jsonb_build_array(
            (SELECT jsonb_agg(id ORDER BY id) FROM users),
            (SELECT jsonb_agg(jsonb_build_array(id,organization_id,user_id) ORDER BY id) FROM organization_members))"
        )
        .scalar::<Value>()
        .await?
        .or_abort(500)
    }
    let f = Fixture::new(&app).await?;
    let org = f.org;
    let actor = f.actor.id as i64;
    let before = identities().await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM organization_members WHERE organization_id={org}")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    assert_eq!(
        db::query!("SELECT user_id FROM organization_members WHERE organization_id={org}")
            .scalar::<i64>()
            .await?,
        Some(actor)
    );
    db::query!("UPDATE projects SET default_assignee = 'project_lead' WHERE organization_id = {org}")
        .update()
        .await?;
    let preview = f.preview(&app).await;
    assert_eq!(preview["items"].as_array().unwrap().len(), 3);
    for table in [
        "issues",
        "sync_historical_authors",
        "sync_item_results",
        "sync_runs",
        "sync_checkpoints",
        "external_entity_mappings",
        "project_role_assignments",
    ] {
        app.assert_database_empty(table).await;
    }
    let run = f.confirm(&app, &preview).await;
    let first = f.step(&app, &run).await;
    let paused = f.control(&app, &first, "pause").await;
    assert_eq!(paused["state"], "paused");
    let resumed = f.control(&app, &paused, "resume").await;
    assert_ne!(first["active_run_id"], resumed["active_run_id"]);
    app.post(format!("/admin/sync/runs/{}/steps", run["id"]))
        .acting_as(&f.actor)
        .json(json!({"active_run_id":first["active_run_id"],"index":1}))
        .await
        .assert_status(409);
    let complete = f.finish(&app, resumed).await;
    assert_eq!(complete["operations"], preview["items"]);
    assert_eq!(complete["reconciled"], true);
    assert_eq!(complete["matched"], 3);
    assert_eq!(identities().await?, before);
    app.assert_database_count("issues", 2).await;
    app.assert_database_empty("issue_watchers").await;
    app.assert_database_empty("agent_deliveries").await;
    app.assert_database_has("sync_historical_authors", json!({"user_id": null}))
        .await;
    assert_eq!(
        db::query!("SELECT count(*) FROM issues WHERE assignee_id IS NOT NULL")
            .scalar::<i64>()
            .await?,
        Some(0)
    );
    let again = f.preview(&app).await;
    assert!(
        again["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["decision"] == "unchanged")
    );
    let replay = f.finish(&app, f.confirm(&app, &again).await).await;
    assert_eq!(replay["operations"], again["items"]);
    app.assert_database_count("issues", 2).await;
    Ok(())
}

#[laravel::test(app = wizard_app)]
async fn stale_revision_actor_tenant_and_role_are_rejected(app: Application) -> laravel::Result<()> {
    let f = Fixture::new(&app).await?;
    let first = f.preview(&app).await;
    let latest = f.preview(&app).await;
    app.post("/admin/sync/runs")
        .acting_as(&f.actor)
        .json(approval(&first))
        .await
        .assert_status(409);
    let admin = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: f.org as u64,
        user_id: admin.id,
        role: OrgRole::Admin,
        joined_at: laravel::now()
    })
    .await?;
    app.post("/admin/sync/runs")
        .acting_as(&admin)
        .json(approval(&latest))
        .await
        .assert_status(409);
    let mut mapping = f.mapping.clone();
    let org = f.org;
    mapping["role_id"] = json!(
        db::query!("SELECT id FROM project_roles WHERE organization_id = {org} AND name = 'Administrators'")
            .scalar::<i64>()
            .await?
            .unwrap()
    );
    app.post(f.revision_url())
        .acting_as(&f.actor)
        .json(json!({"mapping":mapping}))
        .await
        .assert_status(403);
    let run = f.confirm(&app, &latest).await;
    let foreign = User::factory().create().await?;
    create_organization_with_defaults(&foreign, "Different tenant", None).await?;
    app.post("/admin/sync/projects")
        .acting_as(&foreign)
        .json(json!({"connection_id": f.connection, "name": "Stale tab", "key":"STALE"}))
        .await
        .assert_status(404);
    let url = format!("/admin/sync/runs/{}/report", run["id"]);
    app.get(&url).acting_as(&foreign).await.assert_status(404);
    app.get(&url).acting_as(&admin).await.assert_status(404);
    let actor = f.actor.id as i64;
    db::query!("UPDATE organization_members SET role = 'member' WHERE user_id = {actor}")
        .update()
        .await?;
    app.post(format!("/admin/sync/runs/{}/steps", run["id"]))
        .acting_as(&f.actor)
        .json(json!({"active_run_id":run["active_run_id"],"index":0}))
        .await
        .assert_status(403);
    app.assert_database_empty("sync_historical_authors").await;
    Ok(())
}

#[laravel::test(app = wizard_app)]
async fn report_compares_independent_ids_origin_and_actual_content(app: Application) -> laravel::Result<()> {
    let f = Fixture::new(&app).await?;
    let approved = f.preview(&app).await;
    let run = f.finish(&app, f.confirm(&app, &approved).await).await;
    let org = f.org;
    let connection = f.connection;
    let next = f.preview(&app).await;
    db::query!("UPDATE issues SET summary = 'locally modified' WHERE organization_id = {org}")
        .update()
        .await?;
    app.post("/admin/sync/runs")
        .acting_as(&f.actor)
        .json(approval(&next))
        .await
        .assert_status(409);
    let drift = f.report(&app, &run).await;
    assert_eq!(drift["by_type"]["issue"]["different"], json!(["71", "72"]));
    db::query!(
        "UPDATE external_entity_mappings SET source_id = '99' WHERE source_entity_type = 'issue' AND source_id = '71'"
    )
    .update()
    .await?;
    let swapped = f.report(&app, &run).await;
    assert_eq!(swapped["reconciled"], false);
    assert_eq!(swapped["by_type"]["issue"]["missing"], json!(["71"]));
    assert_eq!(swapped["by_type"]["issue"]["extra"], json!(["99"]));
    db::query!(
        "INSERT INTO sync_historical_authors (connection_id, organization_id, source_id, display_name)
        VALUES ({connection},{org},'orphan','Unmapped')"
    )
    .statement()
    .await?;
    assert_eq!(
        f.report(&app, &run).await["by_type"]["author"]["extra"],
        json!(["orphan"])
    );
    Ok(())
}

#[laravel::test(app = wizard_app)]
async fn failed_item_can_retry_from_same_id_without_double_counting(app: Application) -> laravel::Result<()> {
    let f = Fixture::new(&app).await?;
    let approved = f.preview(&app).await;
    let run = f.confirm(&app, &approved).await;
    let run = f.step(&app, &run).await;
    db::query!("ALTER TABLE sync_issue_origins ADD CONSTRAINT test_transient_failure CHECK (source_id <> '71')")
        .statement()
        .await?;
    let blocked = f.step(&app, &run).await;
    assert_eq!(blocked["state"], "blocked");
    assert_eq!(blocked["processed"], 1);
    assert_eq!(blocked["by_type"]["issue"]["errors"], json!(["71"]));
    app.assert_database_empty("issues").await;
    db::query!("ALTER TABLE sync_issue_origins DROP CONSTRAINT test_transient_failure")
        .statement()
        .await?;
    let resumed = f.control(&app, &blocked, "resume").await;
    let done = f.finish(&app, resumed).await;
    assert_eq!(done["by_type"]["issue"]["operations"], 3);
    assert_eq!(done["by_type"]["issue"]["matched"], 2);
    assert_eq!(done["reconciled"], true);
    Ok(())
}

#[laravel::test(app = wizard_app)]
async fn effective_custom_field_default_is_part_of_the_preview(app: Application) -> laravel::Result<()> {
    let f = Fixture::new(&app).await?;
    let org = f.org;
    let field = db::query!(
        "INSERT INTO custom_fields (organization_id,name,field_key,field_type,created_at,updated_at)
        VALUES ({org},'Sample text','sample_text','short_text',now(),now()) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    db::query!(
        "INSERT INTO custom_field_contexts (custom_field_id,default_value,created_at,updated_at)
        VALUES ({field},to_jsonb('before'::text),now(),now())"
    )
    .statement()
    .await?;
    let approved = f.preview(&app).await;
    db::query!(
        "UPDATE custom_field_contexts SET default_value = to_jsonb('after'::text)
        WHERE custom_field_id = {field}"
    )
    .update()
    .await?;
    app.post("/admin/sync/runs")
        .acting_as(&f.actor)
        .json(approval(&approved))
        .await
        .assert_status(409);
    app.assert_database_empty("sync_runs").await;
    Ok(())
}
