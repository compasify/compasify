use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{Issue, IssueType, Label, Project, User};
use laravel::testing::prelude::*;

async fn setup_project(app: &Application) -> laravel::Result<(User, Project, u64)> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Power UX Bulk Cal Org", None).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key": "VEL", "name": "Velocity Project", "template": "kanban"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("VEL"))
        .await?
        .unwrap();
    Ok((owner, project, org.id))
}

#[laravel::test(app = app::testing::create)]
async fn scoped_labels_command_window_and_comment_quick_actions_work(app: Application) -> laravel::Result<()> {
    let (owner, project, org_id) = setup_project(&app).await?;
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    // 1. Create issue with scoped label env::staging + team::core
    let created: serde_json::Value = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Deploy API gateway",
            "labels": ["env::staging", "team::core"]
        }))
        .await
        .assert_created()
        .json();
    let issue_id = created["id"].as_u64().unwrap();

    // 2. Run Command Window with /label env::prod (mutually exclusive with env::staging!), /spend 1h 30m, /hold, /assign @me, silent: true
    let cmd_res: serde_json::Value = app
        .post(format!("/issues/{issue_id}/commands"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "command": "/assign @me\n/label env::prod\n/spend 1h 30m\n/hold Waiting for DNS",
            "silent": true
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(cmd_res["silent"], true);
    assert_eq!(cmd_res["applied"].as_array().unwrap().len(), 4);

    let refreshed = Issue::find_or_fail(issue_id).await?;
    assert_eq!(refreshed.assignee_id, Some(owner.id));
    assert_eq!(refreshed.time_spent_minutes, 90);
    assert!(refreshed.is_on_hold);
    assert_eq!(refreshed.on_hold_reason.as_deref(), Some("Waiting for DNS"));

    let label_names: Vec<String> = refreshed
        .labels()
        .get()
        .await?
        .into_iter()
        .map(|l: Label| l.name)
        .collect();
    assert!(label_names.contains(&"env::prod".to_string()));
    assert!(label_names.contains(&"team::core".to_string()));
    assert!(!label_names.contains(&"env::staging".to_string()));

    // 3. Markdown Quick Actions inside a comment: /unhold + /points 5 + /silent + comment text
    let comment_res: serde_json::Value = app
        .post(format!("/issues/{issue_id}/comments"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "body_text": "DNS propagated.\n/unhold\n/points 5\n/silent"
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(comment_res["body_text"], "DNS propagated.");
    assert_eq!(comment_res["silent"], true);

    let after_comment = Issue::find_or_fail(issue_id).await?;
    assert!(!after_comment.is_on_hold);
    assert_eq!(after_comment.story_points, Some(5.0));

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn bulk_clone_archive_link_async_jobs_and_xlsx_export_work(app: Application) -> laravel::Result<()> {
    let (owner, project, org_id) = setup_project(&app).await?;
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    let mut ids = Vec::new();
    for i in 1..=3 {
        let row: serde_json::Value = app
            .post(format!("/projects/{}/issues", project.id))
            .acting_as(&owner)
            .header("accept", "application/json")
            .json(json!({
                "issue_type_id": task_type.id,
                "summary": format!("Bulk item {i}")
            }))
            .await
            .assert_created()
            .json();
        ids.push(row["id"].as_u64().unwrap());
    }

    // 1. Bulk Link VEL-2 and VEL-3 -> VEL-1
    let link_res: serde_json::Value = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "operation": "link",
            "issue_ids": [ids[1], ids[2]],
            "link": { "target_issue_id": ids[0], "link_type": "blocks" }
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(link_res["succeeded_ids"].as_array().unwrap().len(), 2);

    // 2. Bulk Clone VEL-1
    let clone_res: serde_json::Value = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "operation": "clone",
            "issue_ids": [ids[0]]
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(clone_res["succeeded_ids"].as_array().unwrap().len(), 1);

    // 3. Async Bulk Archive via async: true -> 202 Accepted + job completes cleanly
    let async_res: serde_json::Value = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "operation": "archive",
            "issue_ids": [ids[1], ids[2]],
            "async": true
        }))
        .await
        .assert_status(202)
        .json();
    assert_eq!(async_res["async"], true);
    let job_id = async_res["job"]["id"].as_u64().unwrap();

    let job_status: serde_json::Value = app
        .get(format!("/issues/bulk/jobs/{job_id}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(job_status["job"]["status"], "completed");
    assert_eq!(job_status["job"]["succeeded_count"], 2);
    assert!(Issue::find_or_fail(ids[1]).await?.archived_at.is_some());

    // 4. XLSX export returns valid OOXML ZIP archive with spreadsheetml content-type
    let export_res = app.get("/issues/export?format=xlsx").acting_as(&owner).await;
    export_res
        .assert_ok()
        .assert_header(
            "content-type",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        )
        .assert_download("issues-export.xlsx");
    assert!(
        export_res.text().starts_with("PK\x03\x04"),
        "XLSX must be a valid OOXML ZIP archive"
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn private_revocable_ical_feeds_and_external_calendar_connections_work(app: Application) -> laravel::Result<()> {
    let (owner, project, org_id) = setup_project(&app).await?;
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    // Create a due issue assigned to owner
    app.post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Ship Q3 milestone",
            "assignee_id": owner.id,
            "due_date": "2026-08-15"
        }))
        .await
        .assert_created();

    // 1. Create private iCal feed token
    let created: serde_json::Value = app
        .post("/calendar/feeds")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "name": "My Apple Calendar",
            "scope": "my_tasks"
        }))
        .await
        .assert_created()
        .json();
    let feed_id = created["feed"]["id"].as_u64().unwrap();
    let feed_url = created["feed_url"].as_str().unwrap().to_owned();

    // 2. Fetch .ics feed without session auth (token-authenticated)
    let ics_body = app.get(&feed_url).await.assert_ok().text();
    assert!(ics_body.contains("BEGIN:VCALENDAR"));
    assert!(ics_body.contains("BEGIN:VEVENT"));
    assert!(ics_body.contains("VEL-1 Ship Q3 milestone"));
    assert!(ics_body.contains("DTSTART;VALUE=DATE:20260815"));
    // Calendar apps need a full address to open the issue, and a timestamp on every event.
    let app_url = laravel::config().app.url.trim_end_matches('/').to_owned();
    assert!(ics_body.contains(&format!("URL:{app_url}/browse/VEL-1\r\n")));
    let stamp = ics_body.lines().find_map(|line| line.strip_prefix("DTSTAMP:")).unwrap();
    assert!(stamp.len() == 16 && stamp.ends_with('Z'), "{stamp}");

    // 3. Revoke token -> feed immediately returns 404
    app.delete(format!("/calendar/feeds/{feed_id}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.get(&feed_url).await.assert_not_found();

    // 4. Create & sync External Calendar Connection (Google Calendar two-way)
    let conn: serde_json::Value = app
        .post("/calendar/connections")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "google",
            "account_email": "lead@example.com",
            "sync_direction": "two_way"
        }))
        .await
        .assert_created()
        .json();
    let conn_id = conn["connection"]["id"].as_u64().unwrap();

    let sync_res: serde_json::Value = app
        .post(format!("/calendar/connections/{conn_id}/sync"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(sync_res["synced"], true);
    assert_eq!(sync_res["exported_events"], 1);

    app.delete(format!("/calendar/connections/{conn_id}"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok();

    Ok(())
}
