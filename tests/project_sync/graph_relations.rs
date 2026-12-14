//! App + PostgreSQL fixture. No source credentials, live endpoints or outbound requests.
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::sync::{
    self,
    graph::{Context, relations},
};
use app::models::{
    Issue, IssueLink, IssueLinkType, IssueSecurityLevel, IssueSecurityScheme, IssueType, OrgRole, OrganizationMember,
    Project, User,
};
use integration_sync::{Capabilities, Mode};
use laravel::db;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::Value;

async fn project(app: &Application, owner: &User, org: u64, key: &str) -> laravel::Result<Project> {
    app.post("/projects")
        .acting_as(owner)
        .json(json!({"key":key,"name":format!("{key} fixture"),"template":"scrum","access_level":"open"}))
        .await
        .assert_redirect();
    Project::first_where(Project::organization_id.eq(org) & Project::key.eq(key))
        .await?
        .or_abort(404)
}

async fn context(app: &Application, owner: &User, name: &str, rows: &[(i64, &Project)]) -> laravel::Result<Context> {
    let actor = owner.id as i64;
    let org = rows[0].1.organization_id as i64;
    let connection = sync::connect(
        actor,
        org,
        "redmine",
        name,
        Capabilities {
            read: true,
            write: false,
        },
    )
    .await?;
    let revision_id = sync::revise(actor, org, connection, &json!({})).await?;
    let run = sync::start(&sync::Request {
        actor_id: actor,
        organization_id: org,
        connection_id: connection,
        revision_id,
        mode: Mode::Mirror,
        scope: "links".into(),
    })
    .await?
    .run_id;
    let author = db::query!(
        "INSERT INTO sync_historical_authors (organization_id, connection_id, source_id, display_name)
         VALUES ({org}, {connection}, '7', 'Fixture') RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(500)?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org as u64) & IssueType::slug.eq("task"))
        .await?
        .or_abort(404)?;
    let mut ctx = Context {
        actor,
        org,
        connection,
        ..Default::default()
    };
    for &(source, project) in rows {
        let body: Value = app
            .post(format!("/projects/{}/issues", project.id))
            .acting_as(owner)
            .json(json!({"issue_type_id":task.id,"summary":format!("Source {source}"),
                "start_date":"2026-10-16","due_date":"2026-10-16"}))
            .await
            .assert_created()
            .json();
        let native = body["id"].as_i64().unwrap();
        ctx.issues.insert(source, native);
        ctx.projects.insert(project.id as i64, project.id as i64);
        let key = source.to_string();
        db::query!(
            "INSERT INTO sync_issue_origins (issue_id, connection_id, source_id, author_id)
             VALUES ({native}, {connection}, {key}, {author})"
        )
        .statement()
        .await?;
        db::query!(
            "INSERT INTO external_entity_mappings
             (organization_id, connection_id, source_entity_type, source_id, compasify_entity_type,
              compasify_entity_id, source_version, checksum, target_version, last_run_id)
             VALUES ({org}, {connection}, 'issue', {key}, 'issue', {native}, '1', 'fixture', '1', {run})"
        )
        .statement()
        .await?;
    }
    Ok(ctx)
}

async fn apply(ctx: &Context, rows: &[Value]) -> laravel::Result<()> {
    db::transaction(async |_| relations::apply(ctx, rows).await).await
}

#[laravel::test]
async fn graph_second_pass_replays_direction_lag_cross_project_hierarchy_and_reports(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Relations", None).await?;
    let first = project(&app, &owner, org.id, "EDGE").await?;
    let second = project(&app, &owner, org.id, "RELEASE").await?;
    let ctx = context(
        &app,
        &owner,
        "graph",
        &[(10, &first), (20, &first), (30, &second), (40, &first)],
    )
    .await?;
    let connection = ctx.connection;
    let rows = [
        json!({"id":1,"issue_id":10,"issue_to_id":20,"relation_type":"precedes","delay":2}),
        json!({"id":1,"issue_id":20,"issue_to_id":10,"relation_type":"follows","delay":2}),
        json!({"id":2,"issue_id":10,"issue_to_id":20,"relation_type":"blocks"}),
        json!({"id":3,"issue_id":30,"issue_to_id":20,"relation_type":"blocked"}),
        json!({"id":4,"issue_id":10,"issue_to_id":20,"relation_type":"copied_from"}),
        json!({"id":5,"issue_id":10,"issue_to_id":20,"relation_type":"duplicates"}),
        json!({"id":6,"issue_id":20,"issue_to_id":30,"relation_type":"relates","delay":null}),
        json!({"issue_id":30,"issue_to_id":40,"relation_type":"parent"}),
        json!({"issue_id":40,"issue_to_id":30,"relation_type":"parent"}),
        json!({"id":7,"issue_id":30,"issue_to_id":10,"relation_type":"precedes","delay":-1}),
        json!({"id":8,"issue_id":40,"issue_to_id":30,"relation_type":"blocks"}),
        json!({"id":9,"issue_id":20,"issue_to_id":999,"relation_type":"blocks"}),
    ];
    apply(&ctx, &rows).await?;
    let reversed = rows.iter().rev().cloned().collect::<Vec<_>>();
    apply(&ctx, &reversed).await?;
    let id = |source: i64| ctx.issues[&source] as u64;
    let links = IssueLink::query()
        .filter(IssueLink::created_by.eq(owner.id))
        .get()
        .await?;
    assert_eq!(links.len(), 6);
    for (from, to, kind, days) in [
        (10, 20, IssueLinkType::Precedes, 2),
        (10, 20, IssueLinkType::Blocks, 0),
        (20, 30, IssueLinkType::Blocks, 0),
        (20, 10, IssueLinkType::CopiedTo, 0),
        (10, 20, IssueLinkType::Duplicates, 0),
        (20, 30, IssueLinkType::RelatesTo, 0),
    ] {
        assert!(links.iter().any(|l| l.source_issue_id == id(from)
            && l.target_issue_id == id(to)
            && l.link_type == kind
            && l.delay_days == days));
    }
    assert_eq!(Issue::find_or_fail(id(30)).await?.parent_id, Some(id(40)));
    assert_eq!(Issue::find_or_fail(id(40)).await?.parent_id, None);
    for (reason, count) in [("out_of_scope", 1), ("cycle", 3)] {
        assert_eq!(
            db::query!(
                "SELECT count(*) FROM sync_relation_reports
            WHERE connection_id={connection} AND reason={reason}"
            )
            .scalar::<i64>()
            .await?,
            Some(count)
        );
    }
    let page = app
        .get(format!("/projects/{}/timeline", first.id))
        .acting_as(&owner)
        .await
        .assert_inertia();
    let edges = page.page().props["schedule"]["links"].as_array().unwrap();
    assert_eq!(edges.len(), 2);
    let delayed = edges.iter().find(|link| link["kind"] == "precedes").unwrap();
    assert_eq!(delayed["delayDays"], 2);
    assert_eq!(delayed["lag"], json!(compasify_sched::working_day_lag(2).unwrap()));
    app.post(format!("/issues/{}/links", id(20)))
        .acting_as(&owner)
        .json(json!({"link_type":"precedes","target_issue_id":id(10)}))
        .await
        .assert_unprocessable();
    assert!(
        apply(&ctx, &[json!({"issue_id":10,"issue_to_id":20,"relation_type":"other"})])
            .await
            .is_err()
    );
    assert!(
        apply(
            &ctx,
            &[json!({"issue_id":10,"issue_to_id":20,"relation_type":"blocks","delay":1})]
        )
        .await
        .is_err()
    );
    let native = ctx.issues[&10];
    db::query!("UPDATE issue_links SET delay_days=4 WHERE source_issue_id={native} AND link_type='precedes'")
        .statement()
        .await?;
    assert!(apply(&ctx, &rows).await.is_err());
    assert_eq!(
        db::query!("SELECT delay_days FROM issue_links WHERE source_issue_id={native} AND link_type='precedes'")
            .scalar::<i32>()
            .await?,
        Some(4)
    );
    Ok(())
}

#[laravel::test]
async fn graph_legacy_url_follows_current_key_but_not_other_sources_or_lost_access(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Aliases", None).await?;
    let first = project(&app, &owner, org.id, "FIRST").await?;
    let mut second = project(&app, &owner, org.id, "OTHER").await?;
    let a = context(&app, &owner, "source-a", &[(1234, &first)]).await?;
    let b = context(&app, &owner, "source-b", &[(1234, &first)]).await?;
    apply(&a, &[]).await?;
    apply(&b, &[]).await?;
    let connection = a.connection;
    let url = format!("/legacy/redmine/{connection}/issues/1234");
    let other = format!("/legacy/redmine/{}/issues/1234", b.connection);
    let native = a.issues[&1234];
    assert_eq!(
        db::query!("SELECT external_key FROM sync_redmine_issue_redirects WHERE connection_id={connection}")
            .scalar::<String>()
            .await?
            .as_deref(),
        Some("#1234")
    );
    let initial = Issue::find_or_fail(native as u64).await?;
    let other_issue = Issue::find_or_fail(b.issues[&1234] as u64).await?;
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_redirect_to(format!("/browse/{}", initial.key));
    app.get(&other)
        .acting_as(&owner)
        .await
        .assert_redirect_to(format!("/browse/{}", other_issue.key));
    app.post(format!("/issues/{native}/move"))
        .acting_as(&owner)
        .json(json!({"target_project_id":second.id}))
        .await
        .assert_ok();
    let mut moved = Issue::find_or_fail(native as u64).await?;
    assert_ne!(moved.key, initial.key);
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_header("cache-control", "private, no-store")
        .assert_redirect_to(format!("/browse/{}", moved.key));
    let viewer = User::factory().create().await?;
    let member = create!(OrganizationMember {
        organization_id: org.id,
        user_id: viewer.id,
        role: OrgRole::Admin,
        joined_at: laravel::now()
    })
    .await?;
    app.get(&url)
        .acting_as(&viewer)
        .await
        .assert_redirect_to(format!("/browse/{}", moved.key));
    member.delete().await?;
    app.get(&url).acting_as(&viewer).await.assert_not_found();
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Confidential"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "No viewers",
        is_default: false
    })
    .await?;
    update!(second {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    update!(moved {
        security_level_id: Some(level.id)
    })
    .await?;
    app.get(&url).acting_as(&owner).await.assert_not_found();
    let connection = b.connection;
    db::query!(
        "UPDATE external_entity_mappings SET compasify_entity_id={native}
        WHERE connection_id={connection} AND source_entity_type='issue'"
    )
    .statement()
    .await?;
    app.get(&other).acting_as(&owner).await.assert_not_found();
    Ok(())
}
