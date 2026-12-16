use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Goal, GoalLink, Issue, IssueType, KeyResult, OrgRole, Organization, OrganizationMember, Priority, Project,
    ProjectRole, ProjectRoleAssignment, Status, StatusCategory, SubjectType, User, Workflow, WorkflowTransition,
};
use app::services::workflow_engine::{TransitionError, TransitionInput, WorkflowEngine};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

struct GoalsFixture {
    org: Organization,
    #[allow(dead_code)]
    other_org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    stranger: User,
    project: Project,
    dest_project: Project,
    other_project: Project,
    epic_type: IssueType,
    story_type: IssueType,
    subtask_type: IssueType,
    todo_status: Status,
    done_status: Status,
    high_priority: Priority,
}

async fn add_member(org_id: u64, user_id: u64, role: OrgRole) -> laravel::Result<()> {
    create!(OrganizationMember {
        organization_id: org_id,
        user_id,
        role,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(())
}

async fn assign_role(org_id: u64, project_id: u64, user_id: u64, role_name: &str) -> laravel::Result<()> {
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq(role_name))
        .await?
        .expect("role exists");
    create!(ProjectRoleAssignment {
        project_id,
        project_role_id: role.id,
        subject_type: SubjectType::User,
        subject_id: user_id,
    })
    .await?;
    Ok(())
}

async fn setup_goals_fixture(app: &Application) -> laravel::Result<GoalsFixture> {
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let stranger = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Goals Org", Some("goals-org")).await?;
    let other_org = create_organization_with_defaults(&stranger, "Other Goals Org", Some("other-goals-org")).await?;

    add_member(org.id, dev.id, OrgRole::Member).await?;
    add_member(org.id, viewer.id, OrgRole::Member).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "GOAL", "name": "Goals Project", "template": "scrum", "access_level": "private" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DEST", "name": "Dest Project", "template": "kanban", "access_level": "open" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&stranger)
        .json(json!({ "key": "EXT", "name": "External Project", "template": "kanban" }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("GOAL"))
        .await?
        .unwrap();
    let dest_project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DEST"))
        .await?
        .unwrap();
    let other_project = Project::first_where(Project::organization_id.eq(other_org.id) & Project::key.eq("EXT"))
        .await?
        .unwrap();

    assign_role(org.id, project.id, dev.id, "Developers").await?;
    assign_role(org.id, project.id, viewer.id, "Viewers").await?;
    assign_role(org.id, dest_project.id, dev.id, "Developers").await?;

    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let subtask_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("sub-task"))
        .await?
        .unwrap();

    let statuses = Status::query()
        .filter(Status::organization_id.eq(org.id))
        .order_by(Status::id)
        .get()
        .await?;
    let todo_status = statuses
        .iter()
        .find(|s| s.category == StatusCategory::ToDo)
        .unwrap()
        .clone();
    let done_status = statuses
        .iter()
        .find(|s| s.category == StatusCategory::Done)
        .unwrap_or(&todo_status)
        .clone();
    let high_priority = Priority::query()
        .filter(Priority::organization_id.eq(org.id))
        .order_by(Priority::rank)
        .first()
        .await?
        .unwrap();

    Ok(GoalsFixture {
        org,
        other_org,
        owner,
        dev,
        viewer,
        stranger,
        project,
        dest_project,
        other_project,
        epic_type,
        story_type,
        subtask_type,
        todo_status,
        done_status,
        high_priority,
    })
}

async fn create_issue_json(
    app: &Application,
    user: &User,
    project_id: u64,
    payload: serde_json::Value,
) -> serde_json::Value {
    app.post(format!("/projects/{project_id}/issues"))
        .acting_as(user)
        .json(payload)
        .await
        .assert_created()
        .json()
}

#[laravel::test]
async fn goals_hierarchy_cycle_prevention_and_authorization_work(app: Application) -> laravel::Result<()> {
    let f = setup_goals_fixture(&app).await?;

    // Unauthenticated redirects to login
    app.get("/goals").await.assert_redirect();

    // Enable project `goals` tab
    app.patch(format!("/projects/{}/views", f.project.id))
        .acting_as(&f.owner)
        .json(json!({ "enabled_views": ["board", "issues", "goals"] }))
        .await
        .assert_ok();

    // 1. Create Organization Goal -> Quarterly Goal -> Project Objective
    let org_goal = app
        .post("/goals")
        .acting_as(&f.owner)
        .json(json!({
            "title": "FY2027 Annual ARR Expansion",
            "level": "organization",
            "timeframe": "FY 2027",
            "status": "on_track",
            "target_value": 100.0,
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let org_goal_id = org_goal["id"].as_u64().unwrap();

    let reader = User::factory().create().await?;
    add_member(f.org.id, reader.id, OrgRole::Member).await?;
    app.post(format!("/goals/{org_goal_id}/links"))
        .acting_as(&f.owner)
        .json(json!({ "entity_type": "project", "entity_id": f.project.id }))
        .await
        .assert_created();
    for (user, expected_count) in [(&reader, 0), (&f.viewer, 1)] {
        let response = app
            .get(format!("/goals/{org_goal_id}"))
            .acting_as(user)
            .header("Accept", "application/json")
            .await
            .assert_ok()
            .json();
        assert_eq!(response["goal"]["links"].as_array().unwrap().len(), expected_count);
    }

    let quarterly_goal = app
        .post("/goals")
        .acting_as(&f.owner)
        .json(json!({
            "title": "Q1 2027 Platform Readiness",
            "level": "quarterly",
            "timeframe": "Q1 2027",
            "parent_goal_id": org_goal_id,
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let quarterly_id = quarterly_goal["id"].as_u64().unwrap();

    let proj_goal = app
        .post(format!("/projects/{}/goals", f.project.id))
        .acting_as(&f.dev)
        .json(json!({
            "title": "Ship Multi-Lens Workspace",
            "level": "project",
            "timeframe": "Q1 2027",
            "parent_goal_id": quarterly_id,
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let proj_goal_id = proj_goal["id"].as_u64().unwrap();
    assert_eq!(proj_goal["project_id"], f.project.id);

    // 2. Cycle prevention: cannot set org_goal.parent_goal_id to self or descendant (quarterly/project)
    app.patch(format!("/goals/{org_goal_id}"))
        .acting_as(&f.owner)
        .json(json!({ "parent_goal_id": org_goal_id }))
        .await
        .assert_unprocessable();

    app.patch(format!("/goals/{org_goal_id}"))
        .acting_as(&f.owner)
        .json(json!({
            "title": "Cycle Should Not Mutate",
            "parent_goal_id": proj_goal_id,
        }))
        .await
        .assert_unprocessable();
    assert_eq!(
        Goal::find_or_fail(org_goal_id).await?.title,
        "FY2027 Annual ARR Expansion"
    );

    // 3. Cross-org isolation & GoalPolicy checks
    // Stranger cannot view, update, or delete org_goal or link to it (404)
    app.get(format!("/goals/{org_goal_id}"))
        .acting_as(&f.stranger)
        .header("Accept", "application/json")
        .await
        .assert_not_found();
    app.patch(format!("/goals/{org_goal_id}"))
        .acting_as(&f.stranger)
        .json(json!({ "title": "Hacked" }))
        .await
        .assert_not_found();
    app.delete(format!("/goals/{org_goal_id}"))
        .acting_as(&f.stranger)
        .await
        .assert_not_found();

    // Stranger cannot create goal with parent_goal_id from another org
    app.post("/goals")
        .acting_as(&f.stranger)
        .json(json!({
            "title": "Cross-org child",
            "parent_goal_id": org_goal_id,
        }))
        .await
        .assert_client_error();

    // Viewer lacks EditIssues/Administer on project -> 403 creating project goal or modifying dev's goal
    app.post(format!("/projects/{}/goals", f.project.id))
        .acting_as(&f.viewer)
        .json(json!({ "title": "Viewer Project Goal" }))
        .await
        .assert_forbidden();
    app.patch(format!("/goals/{proj_goal_id}"))
        .acting_as(&f.viewer)
        .json(json!({ "title": "Viewer Hijack" }))
        .await
        .assert_forbidden();

    // Non-owner org member (dev) cannot update/delete owner's org-level goal (403)
    app.patch(format!("/goals/{org_goal_id}"))
        .acting_as(&f.dev)
        .json(json!({ "title": "Dev Hijack Org Goal" }))
        .await
        .assert_forbidden();
    app.delete(format!("/goals/{org_goal_id}"))
        .acting_as(&f.dev)
        .await
        .assert_forbidden();

    // 4. Inertia pages render cleanly
    app.get("/goals")
        .acting_as(&f.dev)
        .await
        .assert_inertia()
        .component("Goals/Index")
        .has("goals");

    app.get(format!("/projects/{}/goals", f.project.id))
        .acting_as(&f.viewer)
        .await
        .assert_inertia()
        .component("Projects/Goals")
        .has("goals");

    app.get(format!("/goals/{org_goal_id}"))
        .acting_as(&f.owner)
        .await
        .assert_inertia()
        .component("Goals/Show")
        .has("goal")
        .has("childGoals");

    // 5. Manual Key Result metric calculation (boolean & currency)
    let manual_goal = app
        .post("/goals")
        .acting_as(&f.dev)
        .json(json!({
            "title": "Dev Manual Goal",
            "level": "quarterly",
            "timeframe": "Q1 2027",
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let manual_goal_id = manual_goal["id"].as_u64().unwrap();

    let kr_bool = app
        .post(format!("/goals/{manual_goal_id}/key-results"))
        .acting_as(&f.dev)
        .json(json!({
            "title": "SOC2 Type II Signed",
            "metric_type": "boolean",
            "start_value": 0.0,
            "target_value": 1.0,
            "current_value": 1.0,
            "weight": 1.0,
            "auto_calculate": false,
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(kr_bool["progress_percent"], 100.0);

    let kr_num = app
        .post(format!("/goals/{manual_goal_id}/key-results"))
        .acting_as(&f.dev)
        .json(json!({
            "title": "Reach 50k MRR",
            "metric_type": "currency",
            "start_value": 10000.0,
            "target_value": 50000.0,
            "current_value": 30000.0,
            "weight": 1.0,
            "auto_calculate": false,
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(kr_num["progress_percent"], 50.0);

    // Goal progress = average of 100.0 and 50.0 = 75.0
    let reloaded_manual = Goal::find_or_fail(manual_goal_id).await?;
    assert!((reloaded_manual.progress_percent - 75.0).abs() < 0.1);

    // Updating KR current_value recalculates goal progress
    let kr_num_id = kr_num["id"].as_u64().unwrap();
    app.patch(format!("/goals/{manual_goal_id}/key-results/{kr_num_id}"))
        .acting_as(&f.dev)
        .json(json!({ "current_value": 50000.0 }))
        .await
        .assert_ok();
    let reloaded_manual = Goal::find_or_fail(manual_goal_id).await?;
    assert!((reloaded_manual.progress_percent - 100.0).abs() < 0.1);

    // Nested mismatch (kr belongs to manual_goal, not org_goal) returns 404
    app.patch(format!("/goals/{org_goal_id}/key-results/{kr_num_id}"))
        .acting_as(&f.owner)
        .json(json!({ "title": "Mismatch" }))
        .await
        .assert_not_found();

    // Deleting KR and deleting child goal recalculates parent
    app.delete(format!("/goals/{manual_goal_id}/key-results/{kr_num_id}"))
        .acting_as(&f.dev)
        .header("Accept", "application/json")
        .await
        .assert_successful();
    assert!(KeyResult::find(kr_num_id).await?.is_none());

    app.delete(format!("/goals/{proj_goal_id}"))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_successful();
    assert!(Goal::find(proj_goal_id).await?.is_none());

    Ok(())
}

struct EpicTransitionFixture {
    owner: User,
    done_status_id: u64,
    story_id: u64,
    subtask_id: u64,
    original_epic_id: u64,
    destination_epic_id: u64,
    original_goal_id: u64,
    destination_goal_id: u64,
}

async fn setup_epic_transition(app: &Application) -> laravel::Result<EpicTransitionFixture> {
    let f = setup_goals_fixture(app).await?;
    let mut epic_ids = Vec::new();
    for title in ["Original Epic", "Destination Epic"] {
        let epic = create_issue_json(
            app,
            &f.owner,
            f.project.id,
            json!({"issue_type_id": f.epic_type.id, "summary": title}),
        )
        .await;
        epic_ids.push(epic["id"].as_u64().unwrap());
    }
    let original_epic_id = epic_ids[0];
    let destination_epic_id = epic_ids[1];

    create_issue_json(
        app,
        &f.owner,
        f.project.id,
        json!({
            "issue_type_id": f.story_type.id, "summary": "Completed work stays",
            "epic_id": original_epic_id, "status_id": f.done_status.id,
        }),
    )
    .await;
    let story = create_issue_json(
        app,
        &f.owner,
        f.project.id,
        json!({"issue_type_id": f.story_type.id, "summary": "Story moves", "epic_id": original_epic_id}),
    )
    .await;
    let story_id = story["id"].as_u64().unwrap();
    let subtask = create_issue_json(
        app,
        &f.owner,
        f.project.id,
        json!({"issue_type_id": f.subtask_type.id, "summary": "Subtask moves", "parent_id": story_id}),
    )
    .await;
    let subtask_id = subtask["id"].as_u64().unwrap();

    let mut goal_ids = Vec::new();
    for (epic_id, title) in [
        (original_epic_id, "Original Epic goal"),
        (destination_epic_id, "Destination Epic goal"),
    ] {
        let goal = app
            .post(format!("/projects/{}/goals", f.project.id))
            .acting_as(&f.owner)
            .json(json!({"title": title, "level": "project", "auto_calculate": true}))
            .await
            .assert_created()
            .json();
        let goal_id = goal["id"].as_u64().unwrap();
        app.post(format!("/goals/{goal_id}/links"))
            .acting_as(&f.owner)
            .json(json!({"entity_type": "epic", "entity_id": epic_id}))
            .await
            .assert_created();
        goal_ids.push(goal_id);
    }
    Ok(EpicTransitionFixture {
        owner: f.owner,
        done_status_id: f.done_status.id,
        story_id,
        subtask_id,
        original_epic_id,
        destination_epic_id,
        original_goal_id: goal_ids[0],
        destination_goal_id: goal_ids[1],
    })
}

#[laravel::test]
async fn board_transition_recalculates_goals_for_both_epics(app: Application) -> laravel::Result<()> {
    let f = setup_epic_transition(&app).await?;
    assert_eq!(Goal::find_or_fail(f.original_goal_id).await?.progress_percent, 33.3);
    assert_eq!(Goal::find_or_fail(f.destination_goal_id).await?.progress_percent, 0.0);

    app.patch(format!("/issues/{}/rank", f.story_id))
        .acting_as(&f.owner)
        .json(json!({"target_status_id": f.done_status_id, "epic_id": f.destination_epic_id}))
        .await
        .assert_ok();

    let subtask = Issue::find_or_fail(f.subtask_id).await?;
    assert_eq!(
        (subtask.parent_id, subtask.epic_id),
        (Some(f.story_id), Some(f.destination_epic_id))
    );
    assert_eq!(Goal::find_or_fail(f.original_goal_id).await?.progress_percent, 100.0);
    assert_eq!(Goal::find_or_fail(f.destination_goal_id).await?.progress_percent, 50.0);
    Ok(())
}

#[laravel::test]
async fn workflow_transition_recalculates_goals_only_after_outer_commit(app: Application) -> laravel::Result<()> {
    let f = setup_epic_transition(&app).await?;
    for should_commit in [false, true] {
        let result = db::transaction(async |_| {
            let story = Issue::find_or_fail(f.story_id).await?;
            let moved = WorkflowEngine::execute_transition(
                story,
                &f.owner,
                TransitionInput {
                    to_status_id: Some(f.done_status_id),
                    epic_id: Some(f.destination_epic_id),
                    ..Default::default()
                },
                0,
            )
            .await
            .map_err(TransitionError::into_laravel_error)?;
            assert_eq!(moved.epic_id, Some(f.destination_epic_id));
            assert_eq!(Goal::find_or_fail(f.original_goal_id).await?.progress_percent, 33.3);
            assert_eq!(Goal::find_or_fail(f.destination_goal_id).await?.progress_percent, 0.0);
            laravel::abort_unless(should_commit, 409)
        })
        .await;
        if should_commit {
            result?;
        } else {
            assert_eq!(result.unwrap_err().status().as_u16(), 409);
            assert_eq!(
                Issue::find_or_fail(f.subtask_id).await?.epic_id,
                Some(f.original_epic_id)
            );
            assert_eq!(Goal::find_or_fail(f.original_goal_id).await?.progress_percent, 33.3);
            assert_eq!(Goal::find_or_fail(f.destination_goal_id).await?.progress_percent, 0.0);
        }
    }

    assert_eq!(Goal::find_or_fail(f.original_goal_id).await?.progress_percent, 100.0);
    assert_eq!(Goal::find_or_fail(f.destination_goal_id).await?.progress_percent, 50.0);
    Ok(())
}

#[laravel::test]
async fn goal_links_and_automatic_issue_transition_archive_move_delete_rollup_work(
    app: Application,
) -> laravel::Result<()> {
    let f = setup_goals_fixture(&app).await?;

    // Hierarchy: Org Goal -> Quarterly Goal -> Project Objective
    let org_goal = app
        .post("/goals")
        .acting_as(&f.owner)
        .json(json!({
            "title": "Company Delivery Excellence",
            "level": "organization",
            "timeframe": "2027",
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let org_goal_id = org_goal["id"].as_u64().unwrap();

    let q_goal = app
        .post("/goals")
        .acting_as(&f.owner)
        .json(json!({
            "title": "Q1 Core Execution",
            "level": "quarterly",
            "timeframe": "Q1 2027",
            "parent_goal_id": org_goal_id,
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let q_goal_id = q_goal["id"].as_u64().unwrap();

    let obj_goal = app
        .post(format!("/projects/{}/goals", f.project.id))
        .acting_as(&f.owner)
        .json(json!({
            "title": "Ship Project Milestones",
            "level": "project",
            "timeframe": "Q1 2027",
            "parent_goal_id": q_goal_id,
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let obj_goal_id = obj_goal["id"].as_u64().unwrap();

    // Two KRs under Project Objective:
    // KR1 linked to Epic (2 stories under it)
    // KR2 linked directly to Project (plus a standalone Issue link)
    let kr_epic = app
        .post(format!("/goals/{obj_goal_id}/key-results"))
        .acting_as(&f.owner)
        .json(json!({
            "title": "Complete Epic Scope",
            "metric_type": "percentage",
            "weight": 1.0,
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let kr_epic_id = kr_epic["id"].as_u64().unwrap();

    let kr_proj = app
        .post(format!("/goals/{obj_goal_id}/key-results"))
        .acting_as(&f.owner)
        .json(json!({
            "title": "Complete Project Backlog",
            "metric_type": "percentage",
            "weight": 1.0,
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let kr_proj_id = kr_proj["id"].as_u64().unwrap();

    // Seed Epic + 2 Stories in project
    let epic = create_issue_json(
        &app,
        &f.owner,
        f.project.id,
        json!({
            "issue_type_id": f.epic_type.id,
            "summary": "Goal Linked Epic",
            "priority_id": f.high_priority.id,
        }),
    )
    .await;
    let epic_id = epic["id"].as_u64().unwrap();

    let story1 = create_issue_json(
        &app,
        &f.owner,
        f.project.id,
        json!({
            "issue_type_id": f.story_type.id,
            "summary": "Story 1",
            "epic_id": epic_id,
        }),
    )
    .await;
    let story1_id = story1["id"].as_u64().unwrap();

    let story2 = create_issue_json(
        &app,
        &f.owner,
        f.project.id,
        json!({
            "issue_type_id": f.story_type.id,
            "summary": "Story 2",
            "epic_id": epic_id,
        }),
    )
    .await;
    let story2_id = story2["id"].as_u64().unwrap();

    // Subtask under story2
    let subtask = create_issue_json(
        &app,
        &f.owner,
        f.project.id,
        json!({
            "issue_type_id": f.subtask_type.id,
            "summary": "Subtask of Story 2",
            "parent_id": story2_id,
        }),
    )
    .await;
    let subtask_id = subtask["id"].as_u64().unwrap();

    // Link Epic -> KR1, Project -> KR2, and Story1 -> direct Goal link on a separate goal
    let link_epic = app
        .post(format!("/goals/{obj_goal_id}/links"))
        .acting_as(&f.owner)
        .json(json!({
            "key_result_id": kr_epic_id,
            "entity_type": "epic",
            "entity_id": epic_id,
        }))
        .await
        .assert_created()
        .json();
    let link_epic_id = link_epic["id"].as_u64().unwrap();

    app.post(format!("/goals/{obj_goal_id}/links"))
        .acting_as(&f.owner)
        .json(json!({
            "key_result_id": kr_proj_id,
            "entity_type": "project",
            "entity_id": f.project.id,
        }))
        .await
        .assert_created();

    // Duplicate link rejected (422)
    app.post(format!("/goals/{obj_goal_id}/links"))
        .acting_as(&f.owner)
        .json(json!({
            "key_result_id": kr_epic_id,
            "entity_type": "epic",
            "entity_id": epic_id,
        }))
        .await
        .assert_unprocessable();

    // Cross-org project link rejected (404 or 422)
    app.post(format!("/goals/{obj_goal_id}/links"))
        .acting_as(&f.owner)
        .json(json!({
            "key_result_id": kr_proj_id,
            "entity_type": "project",
            "entity_id": f.other_project.id,
        }))
        .await
        .assert_client_error();

    // Direct issue-linked Goal
    let issue_goal = app
        .post("/goals")
        .acting_as(&f.owner)
        .json(json!({
            "title": "Direct Issue Goal",
            "level": "project",
            "project_id": f.project.id,
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let issue_goal_id = issue_goal["id"].as_u64().unwrap();
    let direct_link = app
        .post(format!("/goals/{issue_goal_id}/links"))
        .acting_as(&f.owner)
        .json(json!({
            "entity_type": "issue",
            "entity_id": story1_id,
        }))
        .await
        .assert_created()
        .json();
    let direct_link_id = direct_link["id"].as_u64().unwrap();

    // Initially all issues are To Do -> 0% everywhere
    assert_eq!(KeyResult::find_or_fail(kr_epic_id).await?.progress_percent, 0.0);
    assert_eq!(Goal::find_or_fail(org_goal_id).await?.progress_percent, 0.0);
    assert_eq!(Goal::find_or_fail(issue_goal_id).await?.progress_percent, 0.0);

    // 1. Transition Story 1 -> Done via POST /issues/{id}/transitions -> triggers automatic rollup!
    let wf = Workflow::first_where(Workflow::organization_id.eq(f.org.id))
        .await?
        .unwrap();
    let to_done = WorkflowTransition::query()
        .filter(WorkflowTransition::workflow_id.eq(wf.id))
        .get()
        .await?
        .into_iter()
        .find(|t| t.to_status_id == f.done_status.id)
        .unwrap();

    app.post(format!("/issues/{story1_id}/transitions"))
        .acting_as(&f.owner)
        .json(json!({ "transition_id": to_done.id }))
        .await
        .assert_ok();

    // Direct issue goal linked to story1 is now 100%!
    assert!((Goal::find_or_fail(issue_goal_id).await?.progress_percent - 100.0).abs() < 0.1);

    // Epic has 3 non-archived children in project (story1 Done, story2 ToDo, subtask ToDo) or 2 stories depending on epic_id inheritance -> KR1 > 0%
    let kr1_after = KeyResult::find_or_fail(kr_epic_id).await?.progress_percent;
    let kr2_after = KeyResult::find_or_fail(kr_proj_id).await?.progress_percent;
    assert!(kr1_after > 0.0, "KR1 should roll up automatically on transition");
    assert!(kr2_after > 0.0, "KR2 should roll up automatically on transition");

    // Objective -> Quarterly -> Org Goal must all reflect positive progress automatically!
    let obj_after = Goal::find_or_fail(obj_goal_id).await?.progress_percent;
    let q_after = Goal::find_or_fail(q_goal_id).await?.progress_percent;
    let org_after = Goal::find_or_fail(org_goal_id).await?.progress_percent;
    assert!(obj_after > 0.0);
    assert!((q_after - obj_after).abs() < 0.2);
    assert!((org_after - q_after).abs() < 0.2);

    // 2. PATCH /issues/{story2_id} -> Done also triggers automatic rollup
    app.patch(format!("/issues/{story2_id}"))
        .acting_as(&f.owner)
        .json(json!({ "status_id": f.done_status.id }))
        .await
        .assert_ok();
    assert!(KeyResult::find_or_fail(kr_epic_id).await?.progress_percent > kr1_after);

    // 3. Archive subtask -> excluded from denominators -> epic children (story1 & story2) are now 100% done!
    app.post(format!("/issues/{subtask_id}/archive"))
        .acting_as(&f.owner)
        .await
        .assert_redirect();
    assert!((KeyResult::find_or_fail(kr_epic_id).await?.progress_percent - 100.0).abs() < 0.1);

    // 4. Move story1 to dest_project -> recalculates both source project and target
    app.post(format!("/issues/{story1_id}/move"))
        .acting_as(&f.owner)
        .json(json!({ "target_project_id": f.dest_project.id }))
        .await
        .assert_ok();

    // 4b. Bulk move with status_mapping -> Done automatically updates linked Goal progress
    let bulk_story = create_issue_json(
        &app,
        &f.owner,
        f.project.id,
        json!({
            "issue_type_id": f.story_type.id,
            "summary": "Bulk Move Goal Story",
        }),
    )
    .await;
    let bulk_story_id = bulk_story["id"].as_u64().unwrap();
    let bulk_goal = app
        .post("/goals")
        .acting_as(&f.owner)
        .json(json!({
            "title": "Bulk Move Linked Goal",
            "level": "project",
            "project_id": f.dest_project.id,
            "auto_calculate": true,
        }))
        .await
        .assert_created()
        .json();
    let bulk_goal_id = bulk_goal["id"].as_u64().unwrap();
    app.post(format!("/goals/{bulk_goal_id}/links"))
        .acting_as(&f.owner)
        .json(json!({
            "entity_type": "issue",
            "entity_id": bulk_story_id,
        }))
        .await
        .assert_created();
    assert_eq!(Goal::find_or_fail(bulk_goal_id).await?.progress_percent, 0.0);

    app.post("/issues/bulk")
        .acting_as(&f.owner)
        .json(json!({
            "operation": "move",
            "issue_ids": [bulk_story_id],
            "move": {
                "target_project_id": f.dest_project.id,
                "status_mapping": {
                    f.todo_status.id.to_string(): f.done_status.id
                }
            }
        }))
        .await
        .assert_ok();
    assert!((Goal::find_or_fail(bulk_goal_id).await?.progress_percent - 100.0).abs() < 0.1);

    // 5. Delete story1 -> cleans up GoalLink(entity_type=issue, entity_id=story1_id) and recalculates issue_goal cleanly
    app.delete(format!("/issues/{story1_id}"))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    assert!(GoalLink::find(direct_link_id).await?.is_none());
    assert_eq!(Goal::find_or_fail(issue_goal_id).await?.progress_percent, 0.0);

    // Explicit recalculate endpoint + unlink endpoint
    app.delete(format!("/goals/{obj_goal_id}/links/{link_epic_id}"))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_successful();
    app.post(format!("/goals/{obj_goal_id}/recalculate"))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok();

    Ok(())
}
