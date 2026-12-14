//! Synthetic source rows only. The normal issue/page handlers exercise native
//! project authorization, historical attribution and attachment retrieval.
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::actions::sync::{
    self,
    graph::{Context, content},
};
use app::models::{DefaultAssignee, ProjectTemplate, User};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use integration_sync::Capabilities;
use laravel::{db, testing::prelude::*};
use serde_json::Value;
use sha2::{Digest, Sha256};

const AT: &str = "2020-05-02T08:30:45+07:00";
const WHEN: &str = "2020-05-02T01:30:45Z";

fn application() -> Application {
    app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .create()
}

async fn fixture() -> laravel::Result<(Context, User)> {
    let actor = User::factory().create().await?;
    let organization = create_organization_with_defaults(&actor, "Source history", None).await?;
    let org = organization.id as i64;
    let user = actor.id as i64;
    let project = create_project(CreateProjectParams {
        organization: &organization,
        creator: &actor,
        key: "HIST",
        name: "Source history",
        description: None,
        template: ProjectTemplate::Kanban,
        lead_id: None,
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?
    .id as i64;
    let connection = sync::connect(
        user,
        org,
        "redmine",
        "synthetic-docs",
        Capabilities {
            read: true,
            write: false,
        },
    )
    .await?;
    db::query!("INSERT INTO sync_graph_projects(connection_id,source_id,project_id) VALUES ({connection},7,{project})")
        .statement()
        .await?;
    let activity = db::query!(
        "INSERT INTO sync_graph_activities(connection_id,source_id,name) VALUES ({connection},8,'Writing') RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let author = db::query!(
        "INSERT INTO sync_historical_authors(organization_id,connection_id,source_id,display_name)
         VALUES ({org},{connection},'9','Archived author') RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    let issue = db::query!(
        "INSERT INTO issues(organization_id,project_id,issue_type_id,status_id,priority_id,key,issue_number,
          summary,reporter_id,remaining_estimate_minutes,created_at,updated_at)
         VALUES ({org},{project},(SELECT min(id) FROM issue_types WHERE organization_id={org}),
          (SELECT min(id) FROM statuses WHERE organization_id={org}),
          (SELECT min(id) FROM priorities WHERE organization_id={org}),
          'HIST-1',1,'Synthetic issue',{user},120,now(),now()) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .unwrap();
    db::query!(
        "INSERT INTO sync_issue_origins(issue_id,connection_id,source_id,author_id)
         VALUES ({issue},{connection},'71',{author})"
    )
    .statement()
    .await?;
    Ok((
        Context {
            actor: user,
            org,
            connection,
            projects: [(7, project)].into(),
            issues: [(71, issue)].into(),
            users: Default::default(),
            authors: [(9, author)].into(),
            activities: [(8, activity)].into(),
        },
        actor,
    ))
}

fn journal(id: i64, position: i32, private: bool, notes: &str) -> Value {
    json!({"kind":"journal","id":id,"created_on":AT,"author_id":9,"issue_id":71,
        "position":position,"notes":notes,"private_notes":private,
        "details":[{"property":"attr","name":"status_id","old_value":if private {"private-change"} else {"1"},"new_value":"2"}]})
}

fn time() -> Value {
    json!({"kind":"time_entry","id":1,"created_on":AT,"author_id":9,"issue_id":71,"activity_id":8,
        "minutes":40,"started_at":"2020-05-02T00:00:00Z","comments":"Reviewed"})
}

fn pages() -> Vec<Value> {
    vec![
        json!({"kind":"wiki","id":1,"created_on":AT,"author_id":9,"project_id":7,"parent_id":2,
            "private":false,"title":"Child","format":"markdown",
            "text":"# Intro\n**Useful** [To parent](wiki/Parent) #71 <example>"}),
        json!({"kind":"wiki","id":2,"created_on":AT,"author_id":9,"project_id":7,"parent_id":null,
            "private":false,"title":"Parent","format":"textile",
            "text":"h2. Contents\n[[Child|Read]] *here* [[Missing]]"}),
    ]
}

fn file(id: i64, kind: &str, owner: i64, body: &[u8]) -> Value {
    json!({"kind":"attachment","id":id,"created_on":AT,"author_id":9,
        "owner_kind":kind,"owner_id":owner,"filename":"readme.txt","size":body.len(),
        "sha256":hex::encode(Sha256::digest(body)),"data_base64":STANDARD.encode(body)})
}

#[laravel::test]
async fn replay_preserves_authorship_private_details_and_time_in_source_order() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let (ctx, actor) = fixture().await?;
        let issue = ctx.issues[&71];
        let mut rows = vec![
            journal(1, 2, false, "Last"),
            journal(2, 0, false, "First"),
            journal(3, 1, true, "private-text"),
            time(),
        ];
        for _ in 0..2 {
            Box::pin(content::apply(&ctx, &rows)).await?;
        }
        let panel: Value = app
            .get(format!("/issues/{issue}/activity"))
            .acting_as(&actor)
            .await
            .assert_ok()
            .json();
        assert_eq!(panel["comments"].as_array().unwrap().len(), 2);
        assert_eq!(panel["comments"][0]["body_text"], "First");
        assert_eq!(panel["comments"][1]["body_text"], "Last");
        assert_eq!(panel["comments"][0]["author"]["name"], "Archived author");
        assert_eq!(panel["comments"][0]["author"]["email"], "");
        assert_eq!(panel["activities"].as_array().unwrap().len(), 2);
        assert_eq!(panel["activities"][0]["old_display"], "1");
        assert_eq!(panel["activities"][0]["new_display"], "2");
        assert!(!panel.to_string().contains("private-"));
        assert_eq!(panel["worklogs"].as_array().unwrap().len(), 1);
        assert_eq!(panel["worklogs"][0]["author"]["name"], "Archived author");
        assert_eq!(
            db::query!(
                "SELECT count(*) FROM sync_graph_content c JOIN sync_historical_authors a ON a.id=c.author_id
             WHERE c.issue_id={issue} AND a.source_id='9' AND c.created_on={WHEN}::text::timestamptz"
            )
            .scalar::<i64>()
            .await?,
            Some(4)
        );
        assert_eq!(
            db::query!(
                "SELECT count(*) FROM sync_graph_content WHERE issue_id={issue} AND position=1
             AND private_cipher LIKE 'v1:%' AND comment_id IS NULL AND source_checksum='sealed'"
            )
            .scalar::<i64>()
            .await?,
            Some(1)
        );
        assert_eq!(
            db::query!("SELECT time_spent_minutes FROM issues WHERE id={issue} AND remaining_estimate_minutes=120")
                .scalar::<i32>()
                .await?,
            Some(40)
        );
        assert_eq!(
            db::query!("SELECT count(*) FROM notifications WHERE issue_id={issue}")
                .scalar::<i64>()
                .await?,
            Some(0)
        );
        rows[2]["notes"] = json!("changed");
        assert!(Box::pin(content::apply(&ctx, &rows)).await.is_err());
        rows[2]["notes"] = json!("private-text");
        db::query!("UPDATE comments SET body_text='local edit' WHERE issue_id={issue}")
            .update()
            .await?;
        assert!(Box::pin(content::apply(&ctx, &rows)).await.is_err());
        Ok(())
    })
    .await
}

#[laravel::test]
async fn native_docs_and_files_share_one_rollback_boundary_and_replay_safely() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let (ctx, actor) = fixture().await?;
        let org = ctx.org;
        let connection = ctx.connection;
        let issue = ctx.issues[&71];
        let mut rows = pages();
        rows.extend([
            file(11, "issue", 71, b"issue bytes"),
            file(12, "wiki", 1, b"wiki bytes"),
            file(13, "wiki", 2, b"issue bytes"),
        ]);
        let mut invalid = rows.clone();
        invalid[4]["sha256"] = json!("0".repeat(64));
        assert!(Box::pin(content::apply(&ctx, &invalid)).await.is_err());
        assert_eq!(
            db::query!("SELECT count(*) FROM pages WHERE organization_id={org}")
                .scalar::<i64>()
                .await?,
            Some(0)
        );
        let prefix = format!("redmine/{connection}/%");
        assert_eq!(
            db::query!("SELECT count(*) FROM sync_graph_blobs WHERE storage_path LIKE {prefix}")
                .scalar::<i64>()
                .await?,
            Some(0)
        );
        for _ in 0..2 {
            Box::pin(content::apply(&ctx, &rows)).await?;
        }
        let parent =
            db::query!("SELECT id FROM pages WHERE organization_id={org} AND title='Parent' AND parent_id IS NULL")
                .scalar::<i64>()
                .await?
                .unwrap();
        let child =
            db::query!("SELECT id FROM pages WHERE organization_id={org} AND title='Child' AND parent_id={parent}")
                .scalar::<i64>()
                .await?
                .unwrap();
        let html = db::query!("SELECT content_html FROM pages WHERE id={child}")
            .scalar::<String>()
            .await?
            .unwrap();
        assert!(
            html.contains(&format!("/docs/{parent}"))
                && html.contains(&format!("/legacy/redmine/{connection}/issues/71"))
        );
        assert!(html.contains("<strong>Useful</strong>") && html.contains("&lt;example&gt;"));
        let html = db::query!("SELECT content_html FROM pages WHERE id={parent}")
            .scalar::<String>()
            .await?
            .unwrap();
        assert!(
            html.contains(&format!("/docs/{child}")) && html.contains("<h2") && html.contains("<strong>here</strong>")
        );
        assert_eq!(
            db::query!(
                "SELECT count(*) FROM page_versions v JOIN pages p ON v.page_id=p.id WHERE p.organization_id={org}
             AND p.content_json=v.content_json AND p.created_at=v.created_at"
            )
            .scalar::<i64>()
            .await?,
            Some(2)
        );
        assert_eq!(
            db::query!("SELECT count(*) FROM sync_graph_blobs WHERE storage_path LIKE {prefix}")
                .scalar::<i64>()
                .await?,
            Some(3)
        );
        let attachment = db::query!("SELECT id FROM attachments WHERE issue_id={issue} AND filename='readme.txt'")
            .scalar::<i64>()
            .await?
            .unwrap();
        app.get(format!("/attachments/{attachment}"))
            .acting_as(&actor)
            .await
            .assert_ok()
            .assert_see("issue bytes");
        let asset = db::query!("SELECT id FROM page_assets WHERE page_id={child} AND filename='readme.txt'")
            .scalar::<i64>()
            .await?
            .unwrap();
        app.get(format!("/docs/{child}/assets/{asset}"))
            .acting_as(&actor)
            .await
            .assert_ok()
            .assert_see("wiki bytes");
        app.get(format!("/docs/{parent}/assets/{asset}"))
            .acting_as(&actor)
            .await
            .assert_status(404);
        let other = User::factory().create().await?;
        create_organization_with_defaults(&other, "Another org", None).await?;
        app.get(format!("/docs/{child}/assets/{asset}"))
            .acting_as(&other)
            .await
            .assert_status(404);
        db::query!("DELETE FROM page_assets WHERE id={asset}").delete().await?;
        assert_eq!(
            db::query!("SELECT count(*) FROM sync_graph_blobs WHERE storage_path LIKE {prefix}")
                .scalar::<i64>()
                .await?,
            Some(2)
        );
        assert!(Box::pin(content::apply(&ctx, &rows)).await.is_err());
        Ok(())
    })
    .await
}

#[laravel::test]
async fn missing_scope_unknown_privacy_and_file_budgets_fail_closed() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let (ctx, _) = fixture().await?;
        let connection = ctx.connection;
        let mut cycle = pages();
        cycle[1]["parent_id"] = json!(1);
        assert!(Box::pin(content::apply(&ctx, &cycle)).await.is_err());
        let mut note = journal(3, 0, true, "private-text");
        note.as_object_mut().unwrap().remove("private_notes");
        let mut huge = file(3, "issue", 71, b"fixture");
        huge["size"] = json!(16 * 1024 * 1024 + 1);
        let mut unknown = time();
        unknown["author_id"] = json!(99);
        let mut orphan = pages().remove(1);
        orphan["private"] = json!(true);
        for row in [
            note,
            huge,
            unknown,
            orphan,
            file(2, "wiki", 999, b"fixture"),
            file(3, "issue", 77, b"fixture"),
        ] {
            assert!(Box::pin(content::apply(&ctx, &[row])).await.is_err());
        }
        assert_eq!(
            db::query!("SELECT count(*) FROM sync_graph_content WHERE connection_id={connection}")
                .scalar::<i64>()
                .await?,
            Some(0)
        );
        Ok(())
    })
    .await
}

#[laravel::test]
async fn historical_times_are_preserved_without_rounding() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let (ctx, _) = fixture().await?;
        let issue = ctx.issues[&71];
        let mut work = time();
        let start = "2020-05-02T00:00:00.000001Z";
        let created = "2020-05-02T01:30:45.123456Z";
        work["started_at"] = json!(start);
        work["created_on"] = json!(created);
        for field in ["created_on", "started_at"] {
            let mut bad = work.clone();
            bad[field] = json!("2020-05-02T01:00:00.123456001Z");
            let error = Box::pin(content::apply(&ctx, &[bad])).await.unwrap_err();
            assert_eq!(error.status().as_u16(), 422);
        }
        app.assert_database_empty("sync_graph_content").await;
        app.assert_database_empty("worklogs").await;
        Box::pin(content::apply(&ctx, &[work])).await?;
        let saved = db::query!(
            "SELECT count(*) FROM worklogs WHERE issue_id={issue}
                AND started_at={start}::text::timestamptz AND created_at={created}::text::timestamptz"
        )
        .scalar::<i64>()
        .await?;
        assert_eq!(saved, Some(1));
        Ok(())
    })
    .await
}
