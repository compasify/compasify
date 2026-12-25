use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Board, BoardQuickFilter, DevIntegration, DevLinkKind, DevProvider, Issue, IssueDevLink, IssueSecurityLevel,
    IssueSecurityLevelMember, IssueSecurityScheme, IssueType, OrgRole, OrganizationMember, PermissionSchemeGrant,
    Priority, Project, ProjectPermission, ProjectRole, ProjectRoleAssignment, SecurityMemberType, Sprint, SprintEvent,
    SprintPolicy, SprintState, Status, SubjectType, SwimlaneBy, User,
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
    fixture: &BoardParityFixture,
    sprint_id: u64,
    summary: &str,
    assignee_id: Option<u64>,
    priority_id: u64,
) -> laravel::Result<Issue> {
    let res = app
        .post(format!("/projects/{}/issues", fixture.project.id))
        .acting_as(&fixture.owner)
        .json(json!({
            "issue_type_id": fixture.task_type.id,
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
async fn sprint_counts_hide_restricted_and_deleted_issues_without_skipping_restricted_rollover(
    app: Application,
) -> laravel::Result<()> {
    let f = setup_board_fixture(&app, "HSC").await?;
    let sprint = create!(Sprint {
        project_id: f.project.id,
        name: "Active",
        state: SprintState::Active,
        position: 1,
    })
    .await?;
    let scheme = create!(IssueSecurityScheme {
        organization_id: f.org_id,
        name: "Private work"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Owner only"
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(f.owner.id),
    })
    .await?;
    let mut issues = Vec::new();
    for summary in ["Visible done", "Restricted incomplete", "Deleted incomplete"] {
        issues.push(create_sprint_issue(&app, &f, sprint.id, summary, None, f.low_prio.id).await?);
    }
    let [mut done, mut restricted, mut deleted]: [Issue; 3] = issues.try_into().unwrap();
    update!(done { status_id: f.done.id }).await?;
    update!(restricted {
        security_level_id: Some(level.id)
    })
    .await?;
    update!(deleted {
        deleted_at: Some(laravel::now())
    })
    .await?;

    let summary_url = format!("/sprints/{}/completion-summary", sprint.id);
    let expected = json!({ "sprint_id": sprint.id, "total_count": 1, "done_count": 1, "incomplete_count": 0 });
    assert_eq!(
        app.get(&summary_url).acting_as(&f.user_a).await.assert_ok().json(),
        expected
    );
    let owner_summary = app.get(&summary_url).acting_as(&f.owner).await.assert_ok().json();
    assert_eq!(owner_summary["incomplete_count"], 1);

    for (view, prop) in [("board", "activeSprintCounts"), ("backlog", "sprintCounts")] {
        let page = app
            .get(format!("/projects/{}/{view}", f.project.id))
            .acting_as(&f.user_a)
            .await
            .assert_inertia();
        let counts = &page.page().props[prop];
        assert_eq!(
            if view == "board" {
                counts
            } else {
                &counts[sprint.id.to_string()]
            },
            &expected
        );
    }

    let broadcasts = laravel::broadcast::fake();
    app.patch(format!("/issues/{}/rank", restricted.id))
        .acting_as(&f.owner)
        .json(json!({ "next_issue_id": done.id }))
        .await
        .assert_ok();
    broadcasts.assert_broadcasted_where::<app::events::BoardCardMoved>(|event| {
        event.channels == [format!("private-projects.{}.board", f.project.id)]
            && event.payload == json!({ "project_id": f.project.id })
    });

    let response = app
        .post(format!("/sprints/{}/complete", sprint.id))
        .acting_as(&f.user_a)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(response["completed_count"], 1);
    assert_eq!(response["rolled_over_count"], 0);
    assert_eq!(Issue::find_or_fail(restricted.id).await?.sprint_id, None);
    assert_eq!(Issue::find_or_fail(deleted.id).await?.sprint_id, Some(sprint.id));
    assert!(
        !SprintEvent::query()
            .filter(SprintEvent::issue_id.eq(deleted.id) & SprintEvent::sprint_id.eq(sprint.id))
            .get()
            .await?
            .iter()
            .any(|event| event.event_type != app::models::SprintEventType::Added)
    );
    Ok(())
}

#[laravel::test]
async fn grouped_rank_moves_with_stale_anchors_allocate_distinct_ranks(app: Application) -> laravel::Result<()> {
    let f = setup_board_fixture(&app, "GRA").await?;
    let mut ids = Vec::new();
    for rank in [
        "0|bzzzzz:",
        "0|hzzzzz:",
        "0|jzzzzz:",
        "0|lzzzzz:",
        "0|nzzzzz:",
        "0|pzzzzz:",
    ] {
        let created = app
            .post(format!("/projects/{}/issues", f.project.id))
            .acting_as(&f.owner)
            .json(json!({ "issue_type_id": f.task_type.id, "summary": rank }))
            .await
            .assert_created()
            .json();
        let mut issue = Issue::find_or_fail(created["id"].as_u64().unwrap()).await?;
        update!(issue { rank }).await?;
        ids.push(issue.id);
    }
    let [prev, next, first, second, third, fourth]: [u64; 6] = ids.try_into().unwrap();
    let broadcasts = laravel::broadcast::fake();
    for group in [[first, second], [third, fourth]] {
        app.patch(format!("/issues/{}/rank", group[0]))
            .acting_as(&f.owner)
            .json(json!({ "issue_ids": group, "prev_issue_id": prev, "next_issue_id": next }))
            .await
            .assert_ok();
    }

    let ranked = Issue::query()
        .filter(Issue::project_id.eq(f.project.id))
        .order_by(Issue::rank.asc())
        .get()
        .await?;
    assert_eq!(
        ranked.iter().map(|issue| issue.id).collect::<Vec<_>>(),
        [prev, third, fourth, first, second, next]
    );
    assert!(ranked.windows(2).all(|pair| pair[0].rank < pair[1].rank));
    assert_eq!(broadcasts.broadcast_named("BoardCardMoved").len(), 2);

    let mut left = Issue::find_or_fail(prev).await?;
    let right = Issue::find_or_fail(next).await?;
    update!(left { rank: &right.rank }).await?;
    app.patch(format!("/issues/{first}/rank"))
        .acting_as(&f.owner)
        .json(json!({ "prev_issue_id": prev, "next_issue_id": next }))
        .await
        .assert_ok();
    let left = Issue::find_or_fail(prev).await?;
    let moved = Issue::find_or_fail(first).await?;
    let right = Issue::find_or_fail(next).await?;
    assert!(left.rank < moved.rank && moved.rank < right.rank);

    let mut tied = Issue::find_or_fail(second).await?;
    update!(tied { rank: &right.rank }).await?;
    app.patch(format!("/issues/{first}/rank"))
        .acting_as(&f.owner)
        .json(json!({ "next_issue_id": next }))
        .await
        .assert_ok();
    let anchor = Issue::find_or_fail(next).await?;
    assert_ne!(anchor.rank, Issue::find_or_fail(second).await?.rank);
    assert!(Issue::find_or_fail(first).await?.rank < anchor.rank);

    let mut tied = Issue::find_or_fail(second).await?;
    update!(tied { rank: &anchor.rank }).await?;
    app.patch(format!("/issues/{first}/rank"))
        .acting_as(&f.owner)
        .json(json!({ "prev_issue_id": prev, "next_issue_id": next }))
        .await
        .assert_ok();
    assert_ne!(
        Issue::find_or_fail(next).await?.rank,
        Issue::find_or_fail(second).await?.rank
    );
    Ok(())
}

#[laravel::test]
async fn completion_action_rechecks_manage_permission_before_closing_sprint(app: Application) -> laravel::Result<()> {
    let f = setup_board_fixture(&app, "RSP").await?;
    let sprint = create!(Sprint {
        project_id: f.project.id,
        name: "Active",
        state: SprintState::Active,
        position: 1
    })
    .await?;
    assert_eq!(
        SprintPolicy::manage(&f.user_a, &sprint).await?,
        laravel::auth::Access::allow()
    );
    let grants = PermissionSchemeGrant::query()
        .filter(
            PermissionSchemeGrant::permission_scheme_id.eq(f.project.permission_scheme_id)
                & PermissionSchemeGrant::permission.eq(ProjectPermission::ManageSprints),
        )
        .get()
        .await?;
    for grant in grants {
        grant.delete().await?;
    }
    let result = app::actions::sprints::complete::complete_sprint(sprint.clone(), &f.user_a, None).await;
    assert_eq!(result.unwrap_err().status().as_u16(), 403);
    assert_eq!(Sprint::find_or_fail(sprint.id).await?.state, SprintState::Active);
    Ok(())
}

#[laravel::test]
async fn group_transition_response_omits_issues_the_actor_can_no_longer_view(app: Application) -> laravel::Result<()> {
    let mut f = setup_board_fixture(&app, "RVA").await?;
    update!(f.project { lead_id: Some(f.owner.id) }).await?;
    let workflow = app::services::workflow_engine::WorkflowEngine::resolve_workflow(&f.project, f.task_type.id)
        .await?
        .unwrap();
    let mut transition = app::models::WorkflowTransition::first_where(
        app::models::WorkflowTransition::workflow_id.eq(workflow.id)
            & app::models::WorkflowTransition::to_status_id.eq(f.in_prog.id),
    )
    .await?
    .unwrap();
    update!(transition {
        post_functions: json!([{ "type": "assign_to_lead" }])
    })
    .await?;
    let scheme = create!(IssueSecurityScheme {
        organization_id: f.org_id,
        name: "Private by assignee"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Assignee only"
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::Assignee,
    })
    .await?;
    let mut ids = Vec::new();
    for (summary, rank, restricted) in [
        ("Anchor", "0|bzzzzz:", false),
        ("Restricted", "0|hzzzzz:", true),
        ("Visible", "0|pzzzzz:", false),
    ] {
        let created = app
            .post(format!("/projects/{}/issues", f.project.id))
            .acting_as(&f.owner)
            .json(json!({ "issue_type_id": f.task_type.id, "summary": summary, "assignee_id": f.user_a.id }))
            .await
            .assert_created()
            .json();
        let mut issue = Issue::find_or_fail(created["id"].as_u64().unwrap()).await?;
        update!(issue {
            rank,
            security_level_id: restricted.then_some(level.id)
        })
        .await?;
        ids.push(issue.id);
    }
    let [anchor, restricted, visible]: [u64; 3] = ids.try_into().unwrap();
    let response = app
        .patch(format!("/issues/{restricted}/rank"))
        .acting_as(&f.user_a)
        .json(json!({ "issue_ids": [restricted, visible], "prev_issue_id": anchor, "target_status_id": f.in_prog.id }))
        .await
        .assert_ok()
        .json();
    let returned = response["issues"].as_array().unwrap();
    assert_eq!(returned.len(), 1);
    assert_eq!(returned[0]["id"], visible);
    let moved = Issue::find_or_fail(restricted).await?;
    assert_eq!(moved.status_id, f.in_prog.id);
    assert_eq!(moved.assignee_id, Some(f.owner.id));
    Ok(())
}

#[laravel::test]
async fn restoring_unfinished_issues_from_a_closed_sprint_returns_them_to_backlog(
    app: Application,
) -> laravel::Result<()> {
    let f = setup_board_fixture(&app, "SRC").await?;
    let sprint = create!(Sprint {
        project_id: f.project.id,
        name: "Closing",
        state: SprintState::Active,
        position: 1
    })
    .await?;
    let mut ids = Vec::new();
    for (summary, archived, done) in [("Trash", false, false), ("Archive", true, false), ("Done", true, true)] {
        let mut issue = create_sprint_issue(&app, &f, sprint.id, summary, None, f.low_prio.id).await?;
        let now: Timestamp = laravel::now().into();
        update!(issue {
            status_id: if done { f.done.id } else { f.todo.id },
            archived_at: archived.then_some(now),
            deleted_at: (!archived).then_some(now),
            deleted_by: (!archived).then_some(f.owner.id),
        })
        .await?;
        ids.push(issue.id);
    }
    let [trashed, archived, done]: [u64; 3] = ids.try_into().unwrap();
    app.post(format!("/sprints/{}/complete", sprint.id))
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_ok();
    let broadcasts = laravel::broadcast::fake();
    app.post(format!("/projects/{}/trash/restore", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "kind": "issue", "id": trashed }))
        .await
        .assert_ok();
    for id in [archived, done] {
        app.delete(format!("/issues/{id}/archive"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .await
            .assert_ok();
    }
    for id in [trashed, archived] {
        let issue = Issue::find_or_fail(id).await?;
        assert!(issue.deleted_at.is_none() && issue.archived_at.is_none());
        assert_eq!(issue.sprint_id, None);
        assert_eq!(
            SprintEvent::query()
                .filter(
                    SprintEvent::issue_id.eq(id)
                        & SprintEvent::sprint_id.eq(sprint.id)
                        & SprintEvent::event_type.eq(app::models::SprintEventType::Removed)
                )
                .count()
                .await?,
            1
        );
    }
    assert_eq!(Issue::find_or_fail(done).await?.sprint_id, Some(sprint.id));
    assert_eq!(broadcasts.broadcast_named("BoardCardMoved").len(), 3);
    let backlog = app
        .get(format!("/projects/{}/backlog", f.project.id))
        .acting_as(&f.owner)
        .await
        .assert_inertia();
    let issues = backlog.page().props["issues"].as_array().unwrap();
    assert!(
        [trashed, archived]
            .into_iter()
            .all(|id| issues.iter().any(|issue| issue["id"] == id))
    );
    Ok(())
}

#[laravel::test]
async fn starting_a_sprint_rechecks_the_current_state_instead_of_the_caller_snapshot(
    app: Application,
) -> laravel::Result<()> {
    let f = setup_board_fixture(&app, "SSF").await?;
    let first = create!(Sprint {
        project_id: f.project.id,
        name: "First",
        state: SprintState::Future,
        position: 1
    })
    .await?;
    let second = create!(Sprint {
        project_id: f.project.id,
        name: "Second",
        state: SprintState::Future,
        position: 2
    })
    .await?;
    app.post(format!("/sprints/{}/start", first.id))
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_ok();
    let retry = app::actions::sprints::start::start_sprint(
        first.clone(),
        &f.owner,
        Some("Stale name".into()),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(retry.unwrap_err().status().as_u16(), 422);
    let active = Sprint::find_or_fail(first.id).await?;
    assert_eq!(active.name, first.name);
    app.patch(format!("/sprints/{}", first.id))
        .acting_as(&f.owner)
        .json(json!({ "name": "Sprint renamed", "goal": "Ship", "position": 3 }))
        .await
        .assert_ok()
        .assert_json_path("state", "active");
    let edited = Sprint::find_or_fail(first.id).await?;
    assert_eq!(edited.name, "Sprint renamed");
    assert_eq!(edited.goal.as_deref(), Some("Ship"));
    assert_eq!(edited.position, 3);
    app.post(format!("/sprints/{}/start", second.id))
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_unprocessable();
    app.delete(format!("/sprints/{}", first.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_unprocessable();
    app.delete(format!("/sprints/{}", second.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    let stale = app::actions::sprints::start::start_sprint(second, &f.owner, None, None, None, None).await;
    assert_eq!(stale.unwrap_err().status().as_u16(), 404);
    Ok(())
}

#[laravel::test]
async fn sprint_dates_validate_partial_updates_and_creation_appends_after_max_position(
    app: Application,
) -> laravel::Result<()> {
    let f = setup_board_fixture(&app, "SDP").await?;
    create!(Sprint {
        project_id: f.project.id,
        name: "Manually moved",
        position: 20
    })
    .await?;
    let url = format!("/projects/{}/sprints", f.project.id);
    let start = "2026-12-10T00:00:00Z";
    let end = "2026-12-12T00:00:00Z";
    app.post(&url)
        .acting_as(&f.owner)
        .json(json!({"start_date": end, "end_date": start}))
        .await
        .assert_unprocessable();
    let created = app
        .post(&url)
        .acting_as(&f.owner)
        .json(json!({"start_date": start, "end_date": end}))
        .await
        .assert_created()
        .json();
    assert_eq!(created["position"], 21);
    let id = created["id"].as_u64().unwrap();
    let edit_url = format!("/sprints/{id}");
    for body in [
        json!({"start_date": "2026-12-13T00:00:00Z", "name": "Must not save"}),
        json!({"end_date": "2026-12-09T00:00:00Z"}),
    ] {
        app.patch(&edit_url)
            .acting_as(&f.owner)
            .json(body)
            .await
            .assert_unprocessable();
    }
    let unchanged = Sprint::find_or_fail(id).await?;
    assert_eq!(json!(unchanged.start_date), created["start_date"]);
    assert_eq!(json!(unchanged.end_date), created["end_date"]);
    assert_eq!(json!(unchanged.name), created["name"]);
    app.patch(&edit_url)
        .acting_as(&f.owner)
        .json(json!({"start_date": "2026-12-13T00:00:00Z", "end_date": null}))
        .await
        .assert_ok()
        .assert_json_path("end_date", serde_json::Value::Null);
    app.post(&url)
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_created()
        .assert_json_path("position", 22);
    Ok(())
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
    let mut done_a = create_sprint_issue(&app, &f, sp1_id, "Done A alpha", Some(f.user_a.id), f.high_prio.id).await?;
    update!(done_a { status_id: f.done.id }).await?;

    let mut done_unassigned = create_sprint_issue(&app, &f, sp1_id, "Done Unassigned", None, f.low_prio.id).await?;
    update!(done_unassigned { status_id: f.done.id }).await?;

    let _todo_a = create_sprint_issue(&app, &f, sp1_id, "Todo A task", Some(f.user_a.id), f.high_prio.id).await?;

    let mut prog_b1 = create_sprint_issue(&app, &f, sp1_id, "InProg B1", Some(f.user_b.id), f.low_prio.id).await?;
    update!(prog_b1 {
        status_id: f.in_prog.id
    })
    .await?;

    let _todo_b2 = create_sprint_issue(&app, &f, sp1_id, "Todo B2", Some(f.user_b.id), f.low_prio.id).await?;

    let mut archived_done =
        create_sprint_issue(&app, &f, sp1_id, "Archived Done", Some(f.user_a.id), f.high_prio.id).await?;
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
        &f,
        sp_id,
        "High Priority Flagged Card",
        Some(f.user_a.id),
        f.high_prio.id,
    )
    .await?;

    let low_issue = create_sprint_issue(
        &app,
        &f,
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
        let url = format!("/projects/{}/board/settings", f.project.id);
        let settings = app.get(&url).acting_as(&f.owner).await.assert_inertia();
        app.patch(&url)
            .acting_as(&f.owner)
            .json(json!({
                "expected_metadata": settings.page().props["metadataFingerprint"],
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

#[laravel::test]
async fn open_project_pages_hear_about_every_listed_issue_change(app: Application) -> laravel::Result<()> {
    let f = setup_board_fixture(&app, "LIV").await?;
    let heard = |broadcasts: &laravel::broadcast::BroadcastFake| {
        let events = broadcasts.broadcast_named("ProjectIssuesChanged");
        for event in &events {
            assert_eq!(event.channels, [format!("private-projects.{}.board", f.project.id)]);
            assert_eq!(event.payload, json!({ "project_id": f.project.id }), "names no issue");
        }
        events.len()
    };

    let broadcasts = laravel::broadcast::fake();
    let created = app
        .post(format!("/projects/{}/issues", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "issue_type_id": f.task_type.id, "summary": "New work" }))
        .await
        .assert_created()
        .json();
    let id = created["id"].as_u64().unwrap();
    assert_eq!(heard(&broadcasts), 1, "created");

    for (sent, change) in [
        json!({ "summary": "Renamed work" }),
        json!({ "assignee_id": f.user_a.id }),
        json!({ "priority_id": f.high_prio.id }),
    ]
    .into_iter()
    .enumerate()
    {
        app.patch(format!("/issues/{id}"))
            .acting_as(&f.owner)
            .json(change)
            .await
            .assert_ok();
        assert_eq!(heard(&broadcasts), sent + 2, "edited");
    }

    app.delete(format!("/issues/{id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert_eq!(heard(&broadcasts), 5, "removed");
    Ok(())
}
