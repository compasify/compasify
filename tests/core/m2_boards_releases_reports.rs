use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    ActivityAction, Board, BoardColumn, BoardQuickFilter, BoardType, Issue, IssueActivity, IssueLink, IssueLinkType,
    IssueStatusHistory, IssueType, OrgRole, OrganizationMember, Priority, Project, ProjectRole, ProjectRoleAssignment,
    Sprint, SprintEvent, SprintEventType, SprintState, Status, SubjectType, User, Version, VersionStatus,
};
use laravel::broadcast;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

fn app_with_reverb() -> Application {
    app::testing::configure()
        .with_envs([
            ("BROADCAST_CONNECTION", "reverb"),
            ("REVERB_APP_ID", "test-app"),
            ("REVERB_APP_KEY", "test-key"),
            ("REVERB_APP_SECRET", "test-secret"),
        ])
        .create()
}

#[laravel::test(app = app_with_reverb)]
async fn board_settings_quick_filters_and_channel_auth_work(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();

    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Board Org", Some("board-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "BRD", "name": "Board Project", "template": "kanban" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("BRD"))
        .await?
        .unwrap();

    // Verify default board, 3 columns, and 3 quick filters seeded on project creation
    let board = Board::first_where(Board::project_id.eq(project.id))
        .await?
        .expect("default board created");
    assert_eq!(board.board_type, BoardType::Kanban);
    let cols = BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board.id))
        .get()
        .await?;
    assert_eq!(cols.len(), 3);
    let qfs = BoardQuickFilter::query()
        .filter(BoardQuickFilter::board_id.eq(board.id))
        .get()
        .await?;
    assert_eq!(qfs.len(), 3);

    // Assign Developers role to dev (can browse, cannot administer)
    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    // WebSocket channel auth: member authorized, outsider denied
    app.post("/broadcasting/auth")
        .acting_as(&dev)
        .form([
            ("socket_id", "1234.5678"),
            ("channel_name", &format!("presence-projects.{}.board", project.id)),
        ])
        .await
        .assert_ok();

    app.post("/broadcasting/auth")
        .acting_as(&outsider)
        .form([
            ("socket_id", "1234.5678"),
            ("channel_name", &format!("private-projects.{}.board", project.id)),
        ])
        .await
        .assert_status(403);

    // Dev cannot modify board settings (AdministerProjects -> 403)
    app.patch(format!("/projects/{}/board/settings", project.id))
        .acting_as(&dev)
        .json(json!({ "name": "Hacked Board" }))
        .await
        .assert_status(403);

    // Owner configures WIP limits, query swimlanes, and card layout
    let todo = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let in_prog = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();

    let settings_url = format!("/projects/{}/board/settings", project.id);
    let settings = app.get(&settings_url).acting_as(&owner).await.assert_inertia();
    app.patch(&settings_url)
        .acting_as(&owner)
        .json(json!({
            "expected_columns": settings.page().props["columnsFingerprint"],
            "expected_metadata": settings.page().props["metadataFingerprint"],
            "name": "Engineering Kanban",
            "swimlane_by": "query",
            "swimlane_queries": [
                { "name": "Urgent", "filter_spec": { "priority": "highest" } }
            ],
            "card_layout": { "show_key": true, "show_epic": false },
            "columns": [
                { "name": "Backlog", "min_wip": 1, "max_wip": 5, "status_ids": [todo.id] },
                { "name": "Building", "min_wip": 1, "max_wip": 2, "status_ids": [in_prog.id] },
                { "name": "Shipped", "status_ids": [done.id] }
            ]
        }))
        .await
        .assert_ok();

    let updated_board = Board::find_or_fail(board.id).await?;
    assert_eq!(updated_board.name, "Engineering Kanban");

    // Create two issues: one assigned to dev (blocked by the other), one unassigned highest priority
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let highest_prio = Priority::first_where(Priority::organization_id.eq(org.id) & Priority::slug.eq("highest"))
        .await?
        .unwrap();

    let blocker_json = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Unblock DB migration",
            "priority_id": highest_prio.id,
        }))
        .await
        .assert_created()
        .json();
    let blocked_json = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Build checkout UI",
            "assignee_id": dev.id,
        }))
        .await
        .assert_created()
        .json();

    create!(IssueLink {
        source_issue_id: blocker_json["id"].as_u64().unwrap(),
        target_issue_id: blocked_json["id"].as_u64().unwrap(),
        link_type: IssueLinkType::Blocks,
        created_by: owner.id,
        created_at: laravel::now(),
    })
    .await?;

    // Board Inertia view renders and filters cleanly with Quick Filters (`Only My Issues` & `Blocked`)
    let my_qf = qfs.iter().find(|q| q.name == "Only My Issues").unwrap();
    let blocked_qf = qfs.iter().find(|q| q.name == "Blocked").unwrap();

    let blocked_key = blocked_json["key"].as_str().unwrap().to_owned();
    app.get(format!(
        "/projects/{}/board?qf={},{}",
        project.id, my_qf.id, blocked_qf.id
    ))
    .acting_as(&dev)
    .await
    .assert_inertia()
    .component("Projects/Board")
    .has_count("issues", 1)
    .first("issues", |iss| {
        iss.equals("key", &blocked_key).equals("is_blocked", true).etc()
    });

    // Query swimlanes match `Urgent` on unfiltered board
    app.get(format!("/projects/{}/board", project.id))
        .acting_as(&dev)
        .await
        .assert_inertia()
        .component("Projects/Board")
        .first("querySwimlanes", |lane| {
            lane.equals("name", "Urgent").has_count("issue_ids", 1).etc()
        });

    Ok(())
}

#[laravel::test]
async fn component_lead_auto_assignment_and_releases_with_release_notes_work(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let comp_lead = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Release Org", Some("rel-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: comp_lead.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "REL", "name": "Release Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("REL"))
        .await?
        .unwrap();

    // Create Component with default_assignee_type = component_lead
    let comp_json = app
        .post(format!("/projects/{}/components", project.id))
        .acting_as(&owner)
        .json(json!({
            "name": "Payments",
            "lead_id": comp_lead.id,
            "default_assignee_type": "component_lead",
        }))
        .await
        .assert_created()
        .json();
    let comp_id = comp_json["id"].as_u64().unwrap();

    // Create Release Version v1.2.0
    let ver_json = app
        .post(format!("/projects/{}/releases", project.id))
        .acting_as(&owner)
        .json(json!({
            "name": "v1.2.0",
            "description": "Payments & checkout launch",
        }))
        .await
        .assert_created()
        .json();
    let ver_id = ver_json["id"].as_u64().unwrap();

    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let bug_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("bug"))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();

    // Creating an issue with component_ids and unset assignee_id auto-assigns comp_lead!
    let story_res = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Stripe webhook receiver",
            "component_ids": [comp_id],
            "fix_version_ids": [ver_id],
        }))
        .await
        .assert_created()
        .json();
    let story = Issue::find_or_fail(story_res["id"].as_u64().unwrap()).await?;
    assert_eq!(story.assignee_id, Some(comp_lead.id));

    let bug_res = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": bug_type.id,
            "summary": "Fix currency rounding",
            "fix_version_ids": [ver_id],
        }))
        .await
        .assert_created()
        .json();
    app.post(format!("/issues/{}/transitions", bug_res["id"].as_u64().unwrap()))
        .acting_as(&owner)
        .json(json!({ "to_status_id": done.id }))
        .await
        .assert_ok();

    // Mark version as released
    app.patch(format!("/projects/{}/releases/{}", project.id, ver_id))
        .acting_as(&owner)
        .json(json!({ "status": "released" }))
        .await
        .assert_ok();
    let updated_ver = Version::find_or_fail(ver_id).await?;
    assert_eq!(updated_ver.status, VersionStatus::Released);
    assert!(updated_ver.released_at.is_some());

    // Release Show renders progress and Release Notes grouped by IssueType
    app.get(format!("/projects/{}/releases/{}", project.id, ver_id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Projects/ReleaseShow")
        .scope("progress", |p| {
            p.equals("total", 2).equals("to_do", 1).equals("done", 1).etc()
        })
        .has_count("releaseNotes", 2);

    // Inline quick-create with redirect_back=true stays on Backlog/Board instead of /browse/{key}
    let backlog_url = format!("/projects/{}/backlog", project.id);
    app.post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("x-inertia", "true")
        .header("referer", &backlog_url)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Inline Backlog Story",
            "redirect_back": true,
        }))
        .await
        .assert_redirect_to(&backlog_url);

    // Board, backlog and list offer the same issue actions, so each tells the page what the user may do
    for page in ["board", "backlog"] {
        app.get(format!("/projects/{}/{page}", project.id))
            .acting_as(&owner)
            .await
            .assert_ok()
            .assert_inertia()
            .scope("permissions", |p| {
                p.equals("canDelete", true)
                    .equals("canLink", true)
                    .equals("canComment", true)
                    .equals("canWork", true)
                    .etc()
            });
    }
    app.get(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("canManageSprints", true);

    // Default Inertia issue creation still redirects to /browse/{key}
    app.post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .header("x-inertia", "true")
        .header("referer", &backlog_url)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Modal Created Story",
        }))
        .await
        .assert_redirect_to("/browse/REL-4");

    Ok(())
}

#[laravel::test]
async fn all_five_agile_reports_compute_accurate_metrics(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Reports Org", Some("rep-org")).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "REP", "name": "Reports Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("REP"))
        .await?
        .unwrap();

    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let todo = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let in_prog = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();

    let now: Timestamp = laravel::now().into();
    let three_days_ago: Timestamp = now.minus(3.days());
    let two_days_ago: Timestamp = now.minus(2.days());
    let one_day_ago: Timestamp = now.minus(1.day());
    let in_four_days: Timestamp = now.plus(4.days());

    // Closed Sprint 1 (committed 8 pts, completed 8 pts)
    let sp1 = create!(Sprint {
        project_id: project.id,
        name: "Sprint 1",
        state: SprintState::Closed,
        position: 1,
        start_date: Some(three_days_ago),
        end_date: Some(one_day_ago),
        started_at: Some(three_days_ago),
        closed_at: Some(one_day_ago),
        completed_by: Some(owner.id),
    })
    .await?;

    // Active Sprint 2 (started 2 days ago, ends in 4 days)
    let sp2 = create!(Sprint {
        project_id: project.id,
        name: "Sprint 2",
        state: SprintState::Active,
        position: 2,
        start_date: Some(two_days_ago),
        end_date: Some(in_four_days),
        started_at: Some(two_days_ago),
    })
    .await?;

    // Issue 1 in closed Sprint 1 (completed — assign historical closed sprint directly)
    let i1_res = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "S1 Story",
            "story_points": 8.0,
        }))
        .await
        .assert_created()
        .json();
    let mut i1 = Issue::find_or_fail(i1_res["id"].as_u64().unwrap()).await?;
    update!(i1 {
        sprint_id: Some(sp1.id),
        status_id: done.id,
        created_at: three_days_ago,
        resolved_at: Some(one_day_ago),
    })
    .await?;
    let iid1 = i1.id as i64;
    laravel::db::query!(
        "UPDATE issue_status_histories
         SET entered_at = {three_days_ago}, exited_at = {two_days_ago}, duration_seconds = 86400
         WHERE issue_id = {iid1}"
    )
    .update()
    .await?;
    create!(IssueStatusHistory {
        issue_id: i1.id,
        from_status_id: Some(todo.id),
        to_status_id: in_prog.id,
        entered_at: two_days_ago,
        exited_at: Some(one_day_ago),
        duration_seconds: Some(86400),
    })
    .await?;
    create!(IssueStatusHistory {
        issue_id: i1.id,
        from_status_id: Some(in_prog.id),
        to_status_id: done.id,
        entered_at: one_day_ago,
    })
    .await?;
    create!(SprintEvent {
        sprint_id: sp1.id,
        issue_id: i1.id,
        event_type: SprintEventType::Added,
        story_points: Some(8.0),
        occurred_at: three_days_ago,
    })
    .await?;
    create!(SprintEvent {
        sprint_id: sp1.id,
        issue_id: i1.id,
        event_type: SprintEventType::Completed,
        story_points: Some(8.0),
        occurred_at: one_day_ago,
    })
    .await?;

    // Issue 2 & Issue 3 in Active Sprint 2:
    // Issue 2 committed at Sprint 2 start (5 pts, completed today)
    // Issue 3 added mid-sprint (3 pts, scope creep, still In Progress)
    let i2_res = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "S2 Committed Done",
            "story_points": 5.0,
            "sprint_id": sp2.id,
        }))
        .await
        .assert_created()
        .json();
    let i2_id = i2_res["id"].as_u64().unwrap();
    app.post(format!("/issues/{i2_id}/transitions"))
        .acting_as(&owner)
        .json(json!({ "to_status_id": done.id }))
        .await
        .assert_ok();
    // Backdate baseline Added event to sprint start
    let iid2 = i2_id as i64;
    let sid2 = sp2.id as i64;
    laravel::db::query!(
        "UPDATE sprint_events SET occurred_at = {two_days_ago} WHERE sprint_id = {sid2} AND issue_id = {iid2}"
    )
    .update()
    .await?;

    // Scope creep issue added 1 day after Sprint 2 start
    let i3_res = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "S2 Scope Creep",
            "story_points": 3.0,
            "sprint_id": sp2.id,
        }))
        .await
        .assert_created()
        .json();
    let i3_id = i3_res["id"].as_u64().unwrap();
    let mut i3 = Issue::find_or_fail(i3_id).await?;
    update!(i3 {
        due_date: Some(now.in_tz("UTC").unwrap().date())
    })
    .await?;
    app.post(format!("/issues/{i3_id}/transitions"))
        .acting_as(&owner)
        .json(json!({ "to_status_id": in_prog.id }))
        .await
        .assert_ok();

    // 1. Burndown Report
    let burndown = app
        .get(format!(
            "/projects/{}/reports/burndown?sprint_id={}",
            project.id, sp2.id
        ))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(burndown["initial_scope"], 5.0);
    assert_eq!(burndown["remaining_scope"], 3.0);
    assert_eq!(burndown["scope_events"].as_array().unwrap().len(), 1);
    assert_eq!(burndown["scope_events"][0]["issue_key"], i3.key);

    // 2. Velocity Report
    let velocity = app
        .get(format!("/projects/{}/reports/velocity", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(velocity["sprints"].as_array().unwrap().len(), 2);
    assert_eq!(velocity["average_velocity_points"], 8.0);
    assert_eq!(velocity["sprints"][0]["completed_points"], 8.0);
    assert_eq!(velocity["sprints"][1]["committed_points"], 5.0);
    assert_eq!(velocity["sprints"][1]["completed_points"], 5.0);

    // 3. CFD Report
    let cfd = app
        .get(format!("/projects/{}/reports/cfd?days=7", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let cfd_series = cfd["series"].as_array().unwrap();
    assert_eq!(cfd_series.len(), 7);
    let last_cfd = cfd_series.last().unwrap();
    assert_eq!(last_cfd["done"], 2);
    assert_eq!(last_cfd["in_progress"], 1);

    // 4. Control Chart
    let control = app
        .get(format!("/projects/{}/reports/control?days=30", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(control["points"].as_array().unwrap().len(), 2);
    assert!(control["mean_cycle_days"].as_f64().unwrap() > 0.0);

    // 5. Created vs Resolved Chart
    let cvr = app
        .get(format!("/projects/{}/reports/created-vs-resolved?days=7", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(cvr["total_created"], 3);
    assert_eq!(cvr["total_resolved"], 2);
    let last_cvr = cvr["series"].as_array().unwrap().last().unwrap();
    assert_eq!(last_cvr["cumulative_unresolved"], 1);

    app.get(format!("/projects/{}/reports?days=7", project.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Projects/Reports/Index")
        .equals("overview.trend", cvr["series"].clone())
        .equals("overview.current.completed", 2)
        .equals("overview.active_sprint.name", "Sprint 2")
        .equals("overview.active_sprint.done", 1)
        .equals("overview.available.sprints", true);
    app.get(format!("/projects/{}/reports?assignee=none&days=7", project.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("overview.total", 3);
    app.get(format!("/projects/{}/reports?assignee={}", project.id, owner.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("overview.total", 0);

    // The control chart honours an explicit 30-day window
    assert_eq!(control["days"], 30);

    // Breakdown and aging
    let breakdown = app
        .get(format!("/projects/{}/reports/breakdown", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(breakdown["total"], 3);
    let by_sprint = &breakdown["breakdowns"][5];
    assert_eq!(by_sprint["dimension"], "sprint");
    assert_eq!(by_sprint["groups"][1]["name"], "Sprint 2");
    assert_eq!(by_sprint["groups"][1]["done_points"], 5.0);
    assert_eq!(by_sprint["groups"][1]["in_progress_points"], 3.0);
    let aging = app
        .get(format!("/projects/{}/reports/aging", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(aging["items"].as_array().unwrap().len(), 1);
    assert_eq!(aging["items"][0]["key"], i3.key);

    // Finished work without a completion date leaves the backlog without a made-up date
    let mut undated = Issue::find_or_fail(i1.id).await?;
    update!(undated {
        resolved_at: None::<Timestamp>,
    })
    .await?;
    let imported = app
        .get(format!("/projects/{}/reports/created-vs-resolved?days=7", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(imported["total_resolved"], 1);
    assert_eq!(imported["undated_completed"], 1);
    assert_eq!(
        imported["series"].as_array().unwrap().last().unwrap()["cumulative_unresolved"],
        1
    );
    update!(undated {
        resolved_at: Some(one_day_ago),
    })
    .await?;
    for _ in 0..20 {
        create!(IssueActivity {
            issue_id: i3_id,
            actor_id: Some(owner.id),
            action: ActivityAction::Updated,
        })
        .await?;
    }
    let summary = app
        .get(format!("/projects/{}/summary", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(summary["weekDates"].as_array().unwrap().len(), 7);
    let weekly_issues = summary["weeklyIssues"].as_array().unwrap();
    assert!(
        weekly_issues
            .iter()
            .any(|issue| issue["id"] == i3_id && issue["due_soon"] == true)
    );
    assert_eq!(
        weekly_issues
            .iter()
            .filter(|issue| issue["created"].is_string())
            .count(),
        3
    );
    assert_eq!(
        weekly_issues
            .iter()
            .filter(|issue| issue["resolved"].is_string())
            .count(),
        2
    );
    let unfiltered_activity = summary["recentActivities"].as_array().unwrap();
    assert_eq!(unfiltered_activity.len(), 20);
    assert!(unfiltered_activity.iter().all(|activity| activity["issue_id"] == i3_id));
    let filtered = app
        .get(format!("/projects/{}/summary?activity_issue_ids={}", project.id, i1.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let filtered_activity = filtered["recentActivities"].as_array().unwrap();
    assert!(!filtered_activity.is_empty());
    assert!(filtered_activity.iter().all(|activity| activity["issue_id"] == i1.id));

    Ok(())
}

#[laravel::test]
async fn time_workload_and_explore_reports_measure_how_work_moves(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Flow Org", Some("flow-org")).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "FLOW", "name": "Flow Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("FLOW"))
        .await?
        .unwrap();
    let story = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let status = async |slug: &str| -> laravel::Result<Status> {
        Ok(
            Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq(slug))
                .await?
                .unwrap(),
        )
    };
    let todo = status("to-do").await?;
    let in_progress = status("in-progress").await?;
    let done = status("done").await?;
    let now: Timestamp = laravel::now().into();
    let ago = |days: i64| -> Timestamp { now.minus((days * 24).hours()) };

    let mut issues = Vec::new();
    for summary in ["Finished", "Finished before the import", "Running"] {
        let created = app
            .post(format!("/projects/{}/issues", project.id))
            .acting_as(&owner)
            .json(json!({ "issue_type_id": story.id, "summary": summary, "story_points": 5.0 }))
            .await
            .assert_created()
            .json();
        let issue = Issue::find_or_fail(created["id"].as_u64().unwrap()).await?;
        IssueStatusHistory::query()
            .filter(IssueStatusHistory::issue_id.eq(issue.id))
            .delete()
            .await?;
        issues.push(issue);
    }
    let [mut finished, mut undated, mut running] = <[Issue; 3]>::try_from(issues).unwrap();

    // Waits 4 days and then takes 4 days.
    update!(finished {
        status_id: done.id,
        created_at: ago(10),
        resolved_at: Some(ago(2)),
    })
    .await?;
    for (from, to, entered, exited) in [
        (Some(todo.id), in_progress.id, 6, Some(2)),
        (Some(in_progress.id), done.id, 2, None),
    ] {
        create!(IssueStatusHistory {
            issue_id: finished.id,
            from_status_id: from,
            to_status_id: to,
            entered_at: ago(entered),
            exited_at: exited.map(ago),
        })
        .await?;
    }
    update!(undated {
        status_id: done.id,
        created_at: ago(9),
        resolved_at: None::<Timestamp>,
    })
    .await?;
    update!(running {
        status_id: in_progress.id,
        created_at: ago(20),
        assignee_id: Some(owner.id),
        due_date: Some(ago(3).in_tz("UTC").unwrap().date()),
        original_estimate_minutes: Some(600),
        remaining_estimate_minutes: Some(90),
    })
    .await?;
    create!(IssueStatusHistory {
        issue_id: running.id,
        from_status_id: Some(todo.id),
        to_status_id: in_progress.id,
        entered_at: ago(16),
    })
    .await?;

    let report = async |path: &str| {
        app.get(format!("/projects/{}/reports/{path}", project.id))
            .acting_as(&owner)
            .header("accept", "application/json")
            .await
            .assert_ok()
            .json()
    };

    let stages = report("stages?days=30").await;
    assert_eq!(stages["completed"], 1);
    assert_eq!(stages["median_lead_days"], 8.0);
    assert_eq!(stages["flow_efficiency"], 50.0);
    let rows = stages["stages"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "time after completion is not a stage");
    assert_eq!(rows[0]["name"], todo.name);
    assert_eq!(rows[0]["median_days"], 4.0);
    assert_eq!(rows[0]["now"], 0);
    assert_eq!(rows[1]["name"], in_progress.name);
    assert_eq!(rows[1]["median_days"], 4.0);
    assert_eq!(rows[1]["now"], 1);

    let trends = report("time-trends?days=30").await;
    assert_eq!(trends["current"]["completed"], 1);
    assert_eq!(trends["current"]["median_lead_days"], 8.0);
    assert_eq!(trends["current"]["median_cycle_days"], 4.0);
    assert_eq!(
        trends["current"]["average_age_days"], 20.0,
        "only the running item is open"
    );
    assert!(trends["previous"]["median_lead_days"].is_null());
    let points = trends["points"].as_array().unwrap();
    assert_eq!(points.len(), 5);
    assert_eq!(
        points
            .iter()
            .map(|point| point["completed"].as_u64().unwrap())
            .sum::<u64>(),
        1
    );
    assert_eq!(points[4]["open"], 1);

    let workload = report("workload").await;
    let people = workload["people"].as_array().unwrap();
    assert_eq!(people.len(), 1);
    assert_eq!(people[0]["id"], owner.id);
    assert_eq!(people[0]["in_progress"], 1);
    assert_eq!(people[0]["points"], 5.0);
    assert_eq!(people[0]["remaining_minutes"], 90);
    assert_eq!(people[0]["overdue"], 1);
    assert_eq!(people[0]["stuck"], 1);

    let points = report("explore?measure=points&scope=all&by=type&split=status").await;
    assert_eq!(points["items"], 3);
    assert_eq!(points["value"], 15.0);
    assert_eq!(points["groups"][0]["name"], story.name);
    assert_eq!(points["groups"][0]["parts"], json!([5.0, 10.0]));
    assert_eq!(points["segments"][1]["name"], done.name);

    let wait = report("explore?measure=wait&by=assignee").await;
    assert_eq!(wait["scope"], "completed");
    assert_eq!(wait["value"], 4.0);
    assert!(wait["groups"][0]["id"].is_null());
    assert_eq!(wait["points"][0]["key"], finished.key);
    assert_eq!(report("explore?measure=cycle").await["value"], 4.0);
    assert_eq!(report("explore?measure=age").await["value"], 20.0);
    assert_eq!(report("explore?assignee=none&scope=all").await["items"], 2);
    assert_eq!(report("explore?by=nonsense").await["by"], "assignee");

    Ok(())
}

#[laravel::test]
async fn closed_sprint_burndown_retains_rolled_over_remaining_and_filters_security_levels(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Report Math Sec Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: viewer.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let sec_scheme = create!(app::models::IssueSecurityScheme {
        organization_id: org.id,
        name: "Report Secret Scheme",
    })
    .await?;
    let secret_level = create!(app::models::IssueSecurityLevel {
        issue_security_scheme_id: sec_scheme.id,
        name: "Owner Only",
        is_default: false,
    })
    .await?;
    create!(app::models::IssueSecurityLevelMember {
        issue_security_level_id: secret_level.id,
        member_type: app::models::SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "RMS", "name": "Report Sec Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("RMS"))
        .await?
        .unwrap();
    update!(project {
        issue_security_scheme_id: Some(sec_scheme.id),
    })
    .await?;

    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers_role.id,
        subject_type: SubjectType::User,
        subject_id: viewer.id,
    })
    .await?;

    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let done_status = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();

    // Release version containing 1 public + 1 restricted issue
    let ver_res = app
        .post(format!("/projects/{}/releases", project.id))
        .acting_as(&owner)
        .json(json!({ "name": "v1.0 Sec" }))
        .await
        .assert_created()
        .json();
    let ver_id = ver_res["id"].as_u64().unwrap();

    let s1_res = app
        .post(format!("/projects/{}/sprints", project.id))
        .acting_as(&owner)
        .json(json!({ "name": "Closed Sprint Rollover" }))
        .await
        .assert_created()
        .json();
    let s1_id = s1_res["id"].as_u64().unwrap();

    let s2_res = app
        .post(format!("/projects/{}/sprints", project.id))
        .acting_as(&owner)
        .json(json!({ "name": "Empty Start Sprint" }))
        .await
        .assert_created()
        .json();
    let s2_id = s2_res["id"].as_u64().unwrap();

    // Create 3-pt done issue + 5-pt incomplete issue + 13-pt restricted issue in Sprint 1
    let done_iss = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Public Done",
            "story_points": 3.0,
            "sprint_id": s1_id,
            "fix_version_ids": [ver_id],
        }))
        .await
        .assert_created()
        .json();
    let done_id = done_iss["id"].as_u64().unwrap();
    app.post(format!("/issues/{done_id}/transitions"))
        .acting_as(&owner)
        .json(json!({ "to_status_id": done_status.id }))
        .await
        .assert_ok();

    let inc_iss = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Public Incomplete Rollover",
            "story_points": 5.0,
            "sprint_id": s1_id,
        }))
        .await
        .assert_created()
        .json();
    let inc_id = inc_iss["id"].as_u64().unwrap();

    let sec_iss = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "TOPSECRET_RELEASE_AND_REPORT",
            "story_points": 13.0,
            "sprint_id": s1_id,
            "fix_version_ids": [ver_id],
            "security_level_id": secret_level.id,
        }))
        .await
        .assert_created()
        .json();
    let sec_key = sec_iss["key"].as_str().unwrap().to_owned();
    let sec_id = sec_iss["id"].as_u64().unwrap();
    let filtered_url = format!("/projects/{}/summary?activity_issue_ids={done_id},{sec_id}", project.id);
    let filtered = app
        .get(&filtered_url)
        .acting_as(&viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let activity = filtered["recentActivities"].as_array().unwrap();
    assert!(!activity.is_empty());
    assert!(activity.iter().all(|event| event["issue_id"] == done_id));

    // Start and complete Sprint 1 rolling incomplete issues to Sprint 2
    app.post(format!("/sprints/{s1_id}/start"))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok();
    app.post(format!("/sprints/{s1_id}/complete"))
        .acting_as(&owner)
        .json(json!({ "target_sprint_id": s2_id }))
        .await
        .assert_ok();

    // 1. Owner sees Sprint 1 burndown retaining uncompleted 5 + 13 = 18.0 remaining (NOT 0.0!)
    let bd_owner = app
        .get(format!("/projects/{}/reports/burndown?sprint_id={s1_id}", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(bd_owner["initial_scope"], 21.0);
    assert_eq!(bd_owner["remaining_scope"], 18.0);
    assert_eq!(bd_owner["scope_events"].as_array().unwrap().len(), 0);

    // 2. Viewer sees ONLY public issues (initial=8.0, remaining=5.0), no secret 13.0!
    let bd_viewer = app
        .get(format!("/projects/{}/reports/burndown?sprint_id={s1_id}", project.id))
        .acting_as(&viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(bd_viewer["initial_scope"], 8.0);
    assert_eq!(bd_viewer["remaining_scope"], 5.0);

    // 3. Clear story_points -> null on rolled-over issue in Sprint 2; verify PointsChanged -> 0.0
    app.post(format!("/sprints/{s2_id}/start"))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok();
    app.patch(format!("/issues/{inc_id}"))
        .acting_as(&owner)
        .json(json!({ "story_points": null }))
        .await
        .assert_ok();
    let bd_s2_owner = app
        .get(format!("/projects/{}/reports/burndown?sprint_id={s2_id}", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(bd_s2_owner["remaining_scope"], 13.0);

    let bd_s2_viewer = app
        .get(format!("/projects/{}/reports/burndown?sprint_id={s2_id}", project.id))
        .acting_as(&viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(bd_s2_viewer["remaining_scope"], 0.0);

    // 4. Releases (index & show) do not expose restricted issue to viewer
    let rel_index = app
        .get(format!("/projects/{}/releases", project.id))
        .acting_as(&viewer)
        .await
        .assert_ok()
        .text();
    assert!(rel_index.contains("v1.0 Sec"));
    let rel_show = app
        .get(format!("/projects/{}/releases/{ver_id}", project.id))
        .acting_as(&viewer)
        .await
        .assert_ok()
        .text();
    assert!(!rel_show.contains(&sec_key));
    assert!(!rel_show.contains("TOPSECRET_RELEASE_AND_REPORT"));

    Ok(())
}
