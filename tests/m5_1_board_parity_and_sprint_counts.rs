use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Board, BoardQuickFilter, DevIntegration, DevLinkKind, DevProvider, Issue, IssueDevLink, IssueType, OrgRole,
    OrganizationMember, Priority, Project, ProjectRole, ProjectRoleAssignment, Status, SubjectType, SwimlaneBy, User,
};
use laravel::db;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};

struct BoardParityFixture {
    owner: User,
    user_a: User,
    user_b: User,
    org_id: u64,
    project: Project,
    board: Board,
    task_type: IssueType,
    todo: Status,
    in_prog: Status,
    done: Status,
    high_prio: Priority,
    low_prio: Priority,
}

async fn setup_board_fixture(app: &Application, key: &str) -> laravel::Result<BoardParityFixture> {
    let owner = User::factory().create().await?;
    let user_a = User::factory().create().await?;
    let user_b = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, &format!("{key} Org"), None).await?;
    for u in [&user_a, &user_b] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": key, "name": format!("{key} Board Project"), "template": "scrum" }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq(key))
        .await?
        .expect("project created");
    let board = Board::first_where(Board::project_id.eq(project.id))
        .await?
        .expect("board created");

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    for u in [&user_a, &user_b] {
        create!(ProjectRoleAssignment {
            project_id: project.id,
            project_role_id: devs_role.id,
            subject_type: SubjectType::User,
            subject_id: u.id,
        })
        .await?;
    }

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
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
    let high_prio = Priority::first_where(Priority::organization_id.eq(org.id) & Priority::slug.eq("high"))
        .await?
        .unwrap();
    let low_prio = Priority::first_where(Priority::organization_id.eq(org.id) & Priority::slug.eq("low"))
        .await?
        .unwrap();

    Ok(BoardParityFixture {
        owner,
        user_a,
        user_b,
        org_id: org.id,
        project,
        board,
        task_type,
        todo,
        in_prog,
        done,
        high_prio,
        low_prio,
    })
}

async fn create_sprint_issue(
    app: &Application,
    actor: &User,
    project_id: u64,
    issue_type_id: u64,
    sprint_id: u64,
    summary: &str,
    assignee_id: Option<u64>,
    priority_id: u64,
) -> laravel::Result<Issue> {
    let res = app
        .post(format!("/projects/{}/issues", project_id))
        .acting_as(actor)
        .json(json!({
            "issue_type_id": issue_type_id,
            "summary": summary,
            "assignee_id": assignee_id,
            "priority_id": priority_id,
            "sprint_id": sprint_id,
        }))
        .await
        .assert_created()
        .json();
    Issue::find_or_fail(res["id"].as_u64().unwrap()).await
}

#[laravel::test]
async fn complete_sprint_counts_reflect_whole_sprint_regardless_of_filters(app: Application) -> laravel::Result<()> {
    let f = setup_board_fixture(&app, "SPC").await?;

    // Create & start Sprint 1, plus future Sprint 2 for rollover target
    let sp1_json = app
        .post(format!("/projects/{}/sprints", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Sprint 1" }))
        .await
        .assert_created()
        .json();
    let sp1_id = sp1_json["id"].as_u64().unwrap();

    let sp2_json = app
        .post(format!("/projects/{}/sprints", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Sprint 2" }))
        .await
        .assert_created()
        .json();
    let sp2_id = sp2_json["id"].as_u64().unwrap();

    app.post(format!("/sprints/{}/start", sp1_id))
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_ok();

    // Seed 5 non-archived issues:
    // - 2 Done (1 assigned to user A, 1 unassigned)
    // - 3 To Do / In Progress (1 assigned to user A, 2 assigned to user B)
    // Plus 1 archived Done issue (must be excluded from sprint counts)
    let mut done_a = create_sprint_issue(
        &app,
        &f.owner,
        f.project.id,
        f.task_type.id,
        sp1_id,
        "Done A alpha",
        Some(f.user_a.id),
        f.high_prio.id,
    )
    .await?;
    update!(done_a { status_id: f.done.id }).await?;

    let mut done_unassigned = create_sprint_issue(
        &app,
        &f.owner,
        f.project.id,
        f.task_type.id,
        sp1_id,
        "Done Unassigned",
        None,
        f.low_prio.id,
    )
    .await?;
    update!(done_unassigned { status_id: f.done.id }).await?;

    let _todo_a = create_sprint_issue(
        &app,
        &f.owner,
        f.project.id,
        f.task_type.id,
        sp1_id,
        "Todo A task",
        Some(f.user_a.id),
        f.high_prio.id,
    )
    .await?;

    let mut prog_b1 = create_sprint_issue(
        &app,
        &f.owner,
        f.project.id,
        f.task_type.id,
        sp1_id,
        "InProg B1",
        Some(f.user_b.id),
        f.low_prio.id,
    )
    .await?;
    update!(prog_b1 {
        status_id: f.in_prog.id
    })
    .await?;

    let _todo_b2 = create_sprint_issue(
        &app,
        &f.owner,
        f.project.id,
        f.task_type.id,
        sp1_id,
        "Todo B2",
        Some(f.user_b.id),
        f.low_prio.id,
    )
    .await?;

    let mut archived_done = create_sprint_issue(
        &app,
        &f.owner,
        f.project.id,
        f.task_type.id,
        sp1_id,
        "Archived Done",
        Some(f.user_a.id),
        f.high_prio.id,
    )
    .await?;
    update!(archived_done {
        status_id: f.done.id,
        archived_at: Some(laravel::now()),
        archived_by: Some(f.owner.id),
    })
    .await?;

    let qfs = BoardQuickFilter::query()
        .filter(BoardQuickFilter::board_id.eq(f.board.id))
        .get()
        .await?;
    let my_qf = qfs
        .iter()
        .find(|q| q.name == "Only My Issues")
        .expect("Only My Issues quick filter exists");

    let initial_board = app
        .get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.user_a)
        .await
        .assert_inertia();
    let inertia_version = initial_board.page().version.clone();

    // 1. Query board with ?qf=<only_my_issues> as user A -> 2 filtered issues, activeSprintCounts = {5, 2, 3}
    let qf_page = app
        .get(format!("/projects/{}/board?qf={}", f.project.id, my_qf.id))
        .acting_as(&f.user_a)
        .header("x-inertia", "true")
        .header("x-inertia-version", &inertia_version)
        .await
        .assert_inertia();
    assert_eq!(qf_page.page().props["issues"].as_array().unwrap().len(), 2);
    assert_eq!(
        qf_page.page().props["activeSprintCounts"],
        json!({
            "sprint_id": sp1_id,
            "total_count": 5,
            "done_count": 2,
            "incomplete_count": 3,
        })
    );

    // 2. Query board with ?q=alpha -> 1 filtered issue, activeSprintCounts = {5, 2, 3}
    let search_page = app
        .get(format!("/projects/{}/board?q=alpha", f.project.id))
        .acting_as(&f.user_a)
        .header("x-inertia", "true")
        .header("x-inertia-version", &inertia_version)
        .await
        .assert_inertia();
    assert_eq!(search_page.page().props["issues"].as_array().unwrap().len(), 1);
    assert_eq!(
        search_page.page().props["activeSprintCounts"],
        json!({
            "sprint_id": sp1_id,
            "total_count": 5,
            "done_count": 2,
            "incomplete_count": 3,
        })
    );

    // 3. Query board with ?jql=assignee=currentUser() -> 2 filtered issues, activeSprintCounts = {5, 2, 3}
    let jql_page = app
        .get(format!("/projects/{}/board?jql=assignee=currentUser()", f.project.id))
        .acting_as(&f.user_a)
        .header("x-inertia", "true")
        .header("x-inertia-version", &inertia_version)
        .await
        .assert_inertia();
    assert_eq!(jql_page.page().props["issues"].as_array().unwrap().len(), 2);
    assert_eq!(jql_page.page().props["jqlError"], serde_json::Value::Null);
    assert_eq!(
        jql_page.page().props["activeSprintCounts"],
        json!({
            "sprint_id": sp1_id,
            "total_count": 5,
            "done_count": 2,
            "incomplete_count": 3,
        })
    );

    // 4. Backlog sprintCounts matches {5, 2, 3}
    let backlog_page = app
        .get(format!("/projects/{}/backlog", f.project.id))
        .acting_as(&f.user_a)
        .await
        .assert_inertia();
    assert_eq!(
        backlog_page.page().props["sprintCounts"][sp1_id.to_string()],
        json!({
            "sprint_id": sp1_id,
            "total_count": 5,
            "done_count": 2,
            "incomplete_count": 3,
        })
    );

    // 5. GET /sprints/{sprint}/completion-summary matches {5, 2, 3}
    app.get(format!("/sprints/{}/completion-summary", sp1_id))
        .acting_as(&f.user_a)
        .await
        .assert_ok()
        .assert_json(json!({
            "sprint_id": sp1_id,
            "total_count": 5,
            "done_count": 2,
            "incomplete_count": 3,
        }));

    // 6. POST /sprints/{sprint}/complete -> completed_count == 2, rolled_over_count == 3
    let complete_res = app
        .post(format!("/sprints/{}/complete", sp1_id))
        .acting_as(&f.owner)
        .json(json!({ "target_sprint_id": sp2_id }))
        .await
        .assert_ok()
        .json();
    assert_eq!(complete_res["completed_count"], 2);
    assert_eq!(complete_res["rolled_over_count"], 3);

    Ok(())
}

#[laravel::test]
async fn board_jql_filter_insights_status_time_flagged_and_swimlane_settings_work(
    app: Application,
) -> laravel::Result<()> {
    let f = setup_board_fixture(&app, "BP").await?;

    let sp_json = app
        .post(format!("/projects/{}/sprints", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Parity Sprint" }))
        .await
        .assert_created()
        .json();
    let sp_id = sp_json["id"].as_u64().unwrap();
    app.post(format!("/sprints/{}/start", sp_id))
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_ok();

    let high_issue = create_sprint_issue(
        &app,
        &f.owner,
        f.project.id,
        f.task_type.id,
        sp_id,
        "High Priority Flagged Card",
        Some(f.user_a.id),
        f.high_prio.id,
    )
    .await?;

    let low_issue = create_sprint_issue(
        &app,
        &f.owner,
        f.project.id,
        f.task_type.id,
        sp_id,
        "Low Priority Normal Card",
        Some(f.user_b.id),
        f.low_prio.id,
    )
    .await?;

    let initial_bp = app
        .get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    let inertia_version = initial_bp.page().version.clone();

    // 1. Board JQL Filter: valid JQL filters issues & sets jqlError: null; invalid JQL returns 200 with non-null jqlError
    let valid_jql_page = app
        .get(format!("/projects/{}/board?jql=priority%20%3D%20High", f.project.id))
        .acting_as(&f.owner)
        .header("x-inertia", "true")
        .header("x-inertia-version", &inertia_version)
        .await
        .assert_inertia();
    let jql_issues = valid_jql_page.page().props["issues"].as_array().unwrap();
    assert_eq!(jql_issues.len(), 1);
    assert_eq!(jql_issues[0]["id"], high_issue.id);
    assert_eq!(valid_jql_page.page().props["jqlError"], serde_json::Value::Null);

    let invalid_jql_page = app
        .get(format!("/projects/{}/board?jql=invalidField%20%3D%20foo", f.project.id))
        .acting_as(&f.owner)
        .header("x-inertia", "true")
        .header("x-inertia-version", &inertia_version)
        .await
        .assert_inertia();
    assert!(
        invalid_jql_page.page().props["jqlError"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "expected non-empty jqlError"
    );

    // 2. Insights: IssueStatusHistory + Flagged + DevLink + resolved_at
    // Backdate initial status history entered_at by 1 hour so transitioning to In Progress records >= 3600s duration
    let now: Timestamp = laravel::now().into();
    let one_hour_ago = now.minus(1.hour());
    let hi_id = high_issue.id as i64;
    db::query!("UPDATE issue_status_histories SET entered_at = {one_hour_ago} WHERE issue_id = {hi_id}")
        .update()
        .await?;

    app.post(format!("/issues/{}/transitions", high_issue.id))
        .acting_as(&f.owner)
        .json(json!({ "to_status_id": f.in_prog.id }))
        .await
        .assert_ok();

    // Flag high_issue
    app.post(format!("/issues/{}/flag", high_issue.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("is_flagged", true);

    // Attach dev link to high_issue
    let dev_int = create!(DevIntegration {
        organization_id: f.org_id,
        provider: DevProvider::Github,
        name: "GitHub",
        webhook_secret: "secret",
        is_active: true,
    })
    .await?;
    create!(IssueDevLink {
        issue_id: high_issue.id,
        dev_integration_id: dev_int.id,
        kind: DevLinkKind::PullRequest,
        external_id: "pr-42",
        title: "fix: board parity",
        url: "https://github.com/acme/repo/pull/42",
        repo_name: "acme/repo",
        branch_name: Some("fix/board-parity"),
        status: "open",
        author_name: Some("Owner"),
        occurred_at: laravel::now(),
    })
    .await?;

    // Transition low_issue to Done so resolved_at is populated
    app.post(format!("/issues/{}/transitions", low_issue.id))
        .acting_as(&f.owner)
        .json(json!({ "to_status_id": f.done.id }))
        .await
        .assert_ok();

    let insights_page = app
        .get(format!("/projects/{}/board", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia();

    let status_stats = insights_page.page().props["statusTimeStats"].as_array().unwrap();
    let todo_stat = status_stats
        .iter()
        .find(|s| s["status_id"] == f.todo.id)
        .expect("To Do statusTimeStats entry present");
    assert!(todo_stat["total_seconds"].as_i64().unwrap() >= 3500);
    assert!(todo_stat["issue_count"].as_u64().unwrap() >= 1);

    let board_issues = insights_page.page().props["issues"].as_array().unwrap();
    let high_dto = board_issues
        .iter()
        .find(|i| i["id"] == high_issue.id)
        .expect("high_issue on board");
    assert_eq!(high_dto["project_id"], f.project.id);
    assert_eq!(high_dto["is_flagged"], true);
    assert_eq!(high_dto["dev_links"].as_array().unwrap().len(), 1);
    assert_eq!(high_dto["dev_links"][0]["external_id"], "pr-42");

    let low_dto = board_issues
        .iter()
        .find(|i| i["id"] == low_issue.id)
        .expect("low_issue on board");
    assert_eq!(low_dto["project_id"], f.project.id);
    assert!(low_dto["resolved_at"].is_string());

    // 3. Board Group by (`SwimlaneBy`) & card_layout persistence
    for (swimlane_str, expected_enum) in [
        ("labels", SwimlaneBy::Labels),
        ("subtask", SwimlaneBy::Subtask),
        ("team", SwimlaneBy::Team),
        ("project", SwimlaneBy::Project),
        ("issue_type", SwimlaneBy::IssueType),
    ] {
        app.patch(format!("/projects/{}/board/settings", f.project.id))
            .acting_as(&f.owner)
            .json(json!({
                "swimlane_by": swimlane_str,
                "card_layout": {
                    "show_key": true,
                    "show_flagged": false,
                    "show_development": true
                }
            }))
            .await
            .assert_ok()
            .assert_json_path("updated", true);

        let updated_board = Board::find_or_fail(f.board.id).await?;
        assert_eq!(updated_board.swimlane_by, expected_enum);
        assert_eq!(updated_board.card_layout["show_flagged"], false);
        assert_eq!(updated_board.card_layout["show_development"], true);
    }

    Ok(())
}
