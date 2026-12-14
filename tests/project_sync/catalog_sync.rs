//! Seven independently enumerated catalogs. Wire tests in sync-catalog read
//! the same golden pages from synthetic responses. These tests exercise real
//! authorization, projection, ledger, readback and reconciliation in PostgreSQL.
use super::collaboration_sync::{Fixture, Pilot, Snapshot, manifest, test_app};
use app::{
    actions::{organizations::bootstrap::create_organization_with_defaults, sync::collaboration::Provider},
    models::User,
};
use integration_sync::{Field, Key, Visibility};
use laravel::{db, testing::prelude::*};
use serde_json::{Value, json};

async fn checkpoint(provider: Provider) -> laravel::Result<Option<String>> {
    let name = provider.name();
    let row = db::query!(
        "SELECT to_jsonb(cp)::text FROM sync_checkpoints cp JOIN sync_connections c
            ON c.id=cp.connection_id WHERE c.provider={name} AND NOT c.can_write"
    )
    .scalar::<String>()
    .await?;
    Ok(row)
}

async fn native_id(id: &str) -> laravel::Result<i64> {
    Ok(db::query!(
        "SELECT i.id FROM sync_catalog_entries e JOIN issues i ON i.id=e.issue_id
         AND i.project_id=e.project_id WHERE e.source_kind='issue' AND e.source_id={id}"
    )
    .scalar::<i64>()
    .await?
    .unwrap())
}

async fn exercise(app: &Application, provider: Provider, raw: &str, reference: &str) -> laravel::Result<()> {
    let fixture: Fixture = serde_json::from_str(raw).unwrap();
    let expected: Value = serde_json::from_str(reference).unwrap();
    let pilot = Pilot::new(provider, &fixture).await?;
    let key = Key::global("issue", &fixture.known_issue);
    let ids = &fixture.known_issue;
    let data = Snapshot(fixture.page);
    let nodes = data.0.nodes.len();
    let issues = data.0.nodes.iter().filter(|n| n.key.kind == "issue").count();
    assert_eq!(nodes, fixture.expected);
    assert!(issues > 0);
    assert_eq!(expected["scope"], "synthetic_fixture_only");
    assert_eq!(expected["provider"], provider.name());
    assert_eq!(expected["edges"], data.0.edges.len());
    assert_eq!(expected["manifest"], manifest(&data.0, provider));

    let preview = pilot.run(&data, None).await?;
    assert_eq!(preview["create"], nodes);
    assert_eq!(preview["kinds"], expected["by_kind"]);
    assert_eq!(preview["write"], false);
    assert_eq!(preview["full_fidelity"], false);
    assert_eq!(preview["incremental"], false);
    app.assert_database_empty("issues").await;
    app.assert_database_empty("sync_catalog_entries").await;
    assert_eq!(checkpoint(provider).await?, None);

    let mut partial = data.clone();
    partial.0.complete = false;
    partial.0.next_cursor = Some("not-a-commit".into());
    partial.0.nodes.pop();
    assert!(pilot.run(&partial, Some(&preview)).await.is_err());
    let mut private = data.clone();
    private.0.nodes[0].visibility = Visibility::Unknown;
    assert!(pilot.run(&private, None).await.is_err());
    let mut dangling = data.clone();
    dangling.0.edges[0].to = Key::global("issue", "out-of-scope");
    assert!(pilot.run(&dangling, None).await.is_err());
    let mut duplicates = data.clone();
    duplicates.0.nodes.push(data.0.nodes[0].clone());
    assert!(pilot.run(&duplicates, None).await.is_err());
    assert_eq!(checkpoint(provider).await?, None);
    app.assert_database_empty("sync_catalog_reports").await;

    // Recovery always verifies the entire batch, including pages read before
    // interruption. No partial page or unverified scope gets a checkpoint.
    let report = pilot.run(&data, Some(&preview)).await?;
    for field in [
        "manifest",
        "provider",
        "write",
        "full_fidelity",
        "expected",
        "matched",
        "missing",
        "extra",
        "duplicates",
    ] {
        assert_eq!(report[field], expected[field], "{field}");
    }
    for kind in provider.kinds() {
        let counts = &report["by_kind"][*kind];
        assert_eq!(counts["expected"], expected["by_kind"][*kind]);
        assert_eq!(counts["matched"], counts["expected"]);
        assert_eq!(counts["actual"], counts["expected"]);
        for k in [
            "missing",
            "extra",
            "mismatched",
            "duplicate_expected",
            "duplicate_actual",
        ] {
            assert_eq!(counts[k], 0);
        }
    }
    let saved = db::query!("SELECT report::text FROM sync_catalog_reports")
        .scalar::<String>()
        .await?
        .unwrap();
    assert_eq!(serde_json::from_str::<Value>(&saved).unwrap(), report);
    assert_eq!(pilot.connection.describe().await?["mirror"], true);
    assert!(
        pilot
            .connection
            .rehearse(key.clone(), Default::default())
            .await
            .is_err()
    );
    let target = native_id(ids).await?;
    let before = checkpoint(provider).await?;
    assert!(before.is_some());
    assert!(pilot.run(&data, Some(&preview)).await.is_err());
    let mut gone = data.clone();
    gone.0.nodes.retain(|n| n.key != key);
    gone.0.edges.retain(|e| e.from != key && e.to != key);
    assert!(pilot.run(&gone, None).await.is_err());
    let replay = pilot.run(&data, None).await?;
    assert_eq!(replay["unchanged"], expected["replay_unchanged"]);
    let mut changed = data.clone();
    let index = data.0.nodes.iter().position(|n| n.key == key).unwrap();
    changed.0.nodes[index]
        .fields
        .insert("summary".into(), Field::Text("Mirror revision".into()));
    if provider == Provider::Trello {
        let link = changed
            .0
            .edges
            .iter_mut()
            .find(|e| e.from == key && e.relation == "list")
            .unwrap();
        let other = changed
            .0
            .nodes
            .iter()
            .find(|n| n.key.kind == "list" && n.key != link.to)
            .unwrap()
            .key
            .clone();
        link.to = other.clone();
        changed.0.nodes[index]
            .fields
            .insert("status".into(), Field::Text(other.id));
    }
    // A new payload at the old item clock is not evidence of a safe update.
    let ambiguous = pilot.run(&changed, None).await?;
    assert_eq!(ambiguous["conflict"], 1);
    assert!(pilot.run(&changed, Some(&ambiguous)).await.is_err());
    changed.0.nodes[index].updated_at = Some("2027-01-01T00:00:00Z".parse().unwrap());
    changed.0.nodes[index].version = "next".into();
    assert!(pilot.run(&changed, Some(&replay)).await.is_err());
    let edit = pilot.run(&changed, None).await?;
    assert_eq!(edit["update"], 1);
    assert_eq!(edit["unchanged"], nodes - 1);
    assert!(pilot.run(&partial, Some(&edit)).await.is_err());
    assert_eq!(checkpoint(provider).await?, before);
    app.assert_database_count("sync_catalog_reports", 1).await;

    let updated = pilot.run(&changed, Some(&edit)).await?;
    assert_eq!(updated["manifest"], manifest(&changed.0, provider));
    assert_ne!(updated["manifest"], report["manifest"]);
    assert_eq!(native_id(ids).await?, target);
    assert_eq!(
        db::query!("SELECT summary FROM issues WHERE id={target}")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("Mirror revision")
    );
    if provider == Provider::Trello {
        assert_eq!(
            db::query!("SELECT status_id FROM issues WHERE id={target}")
                .scalar::<i64>()
                .await?,
            Some(pilot.other_status)
        );
    }
    // A stale but otherwise identical record cannot become a clean
    // preview that fails only at post-apply reconciliation.
    let mut stale = changed.clone();
    stale.0.nodes[index].updated_at = data.0.nodes[index].updated_at;
    let conflict = pilot.run(&stale, None).await?;
    assert_eq!(conflict["conflict"], 1);
    assert!(pilot.run(&stale, Some(&conflict)).await.is_err());
    let replay = pilot.run(&changed, None).await?;
    assert_eq!(replay["unchanged"], nodes);
    let final_report = pilot.run(&changed, Some(&replay)).await?;
    assert_eq!(final_report["manifest"], updated["manifest"]);
    app.assert_database_count("issues", issues as u64).await;
    app.assert_database_count("sync_catalog_entries", nodes as u64).await;
    app.assert_database_count("external_entity_mappings", nodes as u64)
        .await;
    app.assert_database_count("sync_catalog_reports", 3).await;

    let name = provider.name();
    db::query!("UPDATE sync_connections SET can_read=false WHERE provider={name}")
        .update()
        .await?;
    assert!(pilot.run(&changed, None).await.is_err());
    app.assert_database_count("sync_catalog_reports", 3).await;
    Ok(())
}

#[laravel::test(app = test_app)]
async fn trello_dry_run_import_interruption_mirror_replay(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(
        &app,
        Provider::Trello,
        include_str!("../../crates/sync-catalog/tests/fixtures/trello/catalog.json"),
        include_str!("../../crates/sync-catalog/tests/fixtures/trello/expected-report.json"),
    ))
    .await
}

#[laravel::test(app = test_app)]
async fn asana_dry_run_import_interruption_mirror_replay(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(
        &app,
        Provider::Asana,
        include_str!("../../crates/sync-catalog/tests/fixtures/asana/catalog.json"),
        include_str!("../../crates/sync-catalog/tests/fixtures/asana/expected-report.json"),
    ))
    .await
}

#[laravel::test(app = test_app)]
async fn clickup_dry_run_import_interruption_mirror_replay(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(
        &app,
        Provider::ClickUp,
        include_str!("../../crates/sync-catalog/tests/fixtures/clickup/catalog.json"),
        include_str!("../../crates/sync-catalog/tests/fixtures/clickup/expected-report.json"),
    ))
    .await
}

#[laravel::test(app = test_app)]
async fn monday_dry_run_import_interruption_mirror_replay(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(
        &app,
        Provider::Monday,
        include_str!("../../crates/sync-catalog/tests/fixtures/monday/catalog.json"),
        include_str!("../../crates/sync-catalog/tests/fixtures/monday/expected-report.json"),
    ))
    .await
}

#[laravel::test(app = test_app)]
async fn youtrack_dry_run_import_interruption_mirror_replay(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(
        &app,
        Provider::YouTrack,
        include_str!("../../crates/sync-catalog/tests/fixtures/youtrack/catalog.json"),
        include_str!("../../crates/sync-catalog/tests/fixtures/youtrack/expected-report.json"),
    ))
    .await
}

#[laravel::test(app = test_app)]
async fn openproject_dry_run_import_interruption_mirror_replay(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(
        &app,
        Provider::OpenProject,
        include_str!("../../crates/sync-catalog/tests/fixtures/openproject/catalog.json"),
        include_str!("../../crates/sync-catalog/tests/fixtures/openproject/expected-report.json"),
    ))
    .await
}

#[laravel::test(app = test_app)]
async fn plane_dry_run_import_interruption_mirror_replay(app: Application) -> laravel::Result<()> {
    Box::pin(exercise(
        &app,
        Provider::Plane,
        include_str!("../../crates/sync-catalog/tests/fixtures/plane/catalog.json"),
        include_str!("../../crates/sync-catalog/tests/fixtures/plane/expected-report.json"),
    ))
    .await
}

fn invalid_source() -> Application {
    app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .with_env("SYNC_CLICKUP_SOURCES", "invalid")
        .with_env("SYNC_TRELLO_SOURCES", "[]")
        .create()
}

#[laravel::test(app = invalid_source)]
async fn malformed_configuration_fails_only_its_source(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    create_organization_with_defaults(&owner, "Independent catalogs", None).await?;
    app.get("/admin/sync/catalog/clickup")
        .acting_as(&owner)
        .await
        .assert_status(503);
    let list: Value = app
        .get("/admin/sync/catalog/trello")
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(list, json!({"sources":[]}));
    app.assert_database_empty("sync_catalog_reports").await;
    Ok(())
}
