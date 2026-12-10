use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::events::{BoardCardMoved, SprintUpdated};
use app::models::{
    Comment, Group, GroupMember, Issue, IssueActivity, IssueStatusHistory, IssueType, OrgRole, OrganizationMember,
    Project, ProjectPermission, ProjectRole, ProjectRoleAssignment, Resolution, Sprint, SprintEvent, SprintEventType,
    SprintState, Status, SubjectType, User, Workflow,
};
use app::support::lexorank;
use laravel::broadcast;
use laravel::model::{create, update};
use laravel::testing::prelude::*;

#[laravel::test]
async fn custom_workflows_conditions_validators_screens_and_post_functions_work(
    app: Application,
) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();

    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let qa_user = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Workflow Org", Some("wf-org")).await?;
    for u in [&dev, &viewer, &qa_user] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    // Create a QA group containing qa_user
    let qa_group = create!(Group {
        organization_id: org.id,
        name: "QA Engineers",
        slug: "qa-engineers",
        is_system: false,
    })
    .await?;
    create!(GroupMember {
        group_id: qa_group.id,
        user_id: qa_user.id,
        created_at: laravel::now(),
    })
    .await?;

    // Create Scrum project
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "WF", "name": "Workflow Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("WF"))
        .await?
        .unwrap();

    // Assign Developers role to dev & qa_user, Viewers role to viewer
    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();
    for u in [&dev, &qa_user] {
        create!(ProjectRoleAssignment {
            project_id: project.id,
            project_role_id: devs_role.id,
            subject_type: SubjectType::User,
            subject_id: u.id,
        })
        .await?;
    }
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers_role.id,
        subject_type: SubjectType::User,
        subject_id: viewer.id,
    })
    .await?;

    // Create custom status "In Review" (in_progress)
    let review_status = app
        .post("/organizations/statuses")
        .acting_as(&owner)
        .json(json!({ "name": "In Review", "category": "in_progress" }))
        .await
        .assert_created()
        .json();
    let review_status_id = review_status["id"].as_u64().unwrap();

    let todo = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let in_prog = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();
    let done_res = Resolution::first_where(Resolution::organization_id.eq(org.id) & Resolution::slug.eq("done"))
        .await?
        .unwrap();
    let bug_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("bug"))
        .await?
        .unwrap();
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();

    // Create strict custom workflow for Bugs:
    // To Do -> In Progress (Condition: only_assignee; Post-function: clear_resolution)
    // In Progress -> In Review (Validator: required_comment; Post-function: assign_to_lead)
    // In Review -> Done (Condition: user_in_group(qa_group); Transition Screen + Validator: resolution_id; Post-function: set_resolved_at + add_comment)
    let wf_res = app
        .post("/organizations/workflows")
        .acting_as(&owner)
        .json(json!({
            "name": "Strict Bug Workflow",
            "statuses": [
                { "status_id": todo.id, "pos_x": 80, "pos_y": 100, "is_initial": true },
                { "status_id": in_prog.id, "pos_x": 260, "pos_y": 100, "is_initial": false },
                { "status_id": review_status_id, "pos_x": 440, "pos_y": 100, "is_initial": false },
                { "status_id": done.id, "pos_x": 620, "pos_y": 100, "is_initial": false }
            ],
            "transitions": [
                {
                    "from_status_id": todo.id,
                    "to_status_id": in_prog.id,
                    "name": "Start Work",
                    "conditions": [{ "type": "only_assignee" }],
                    "post_functions": [{ "type": "clear_resolution" }]
                },
                {
                    "from_status_id": in_prog.id,
                    "to_status_id": review_status_id,
                    "name": "Send to Review",
                    "validators": [{ "type": "required_comment" }],
                    "post_functions": [{ "type": "assign_to_lead" }]
                },
                {
                    "from_status_id": review_status_id,
                    "to_status_id": done.id,
                    "name": "QA Approve",
                    "conditions": [{ "type": "user_in_group", "group_id": qa_group.id }],
                    "transition_fields": [{ "field": "resolution_id", "required": true }],
                    "validators": [{ "type": "required_fields", "fields": ["resolution_id"] }],
                    "post_functions": [
                        { "type": "set_resolved_at" },
                        { "type": "add_comment", "body": "Approved by QA workflow." }
                    ]
                }
            ]
        }))
        .await
        .assert_created()
        .json();
    let strict_wf_id = wf_res["id"].as_u64().unwrap();

    // Map Strict Bug Workflow ONLY to Bug in a new WorkflowScheme, keep default for Story
    let default_wf = Workflow::first_where(Workflow::organization_id.eq(org.id) & Workflow::is_default.eq(true))
        .await?
        .unwrap();
    let scheme_res = app
        .post("/organizations/workflow-schemes")
        .acting_as(&owner)
        .json(json!({
            "name": "Engineering Scheme",
            "entries": [
                { "issue_type_id": null, "workflow_id": default_wf.id },
                { "issue_type_id": bug_type.id, "workflow_id": strict_wf_id }
            ]
        }))
        .await
        .assert_created()
        .json();
    let scheme_id = scheme_res["id"].as_u64().unwrap();

    // Attach scheme to project
    app.patch(format!("/projects/{}/settings", project.id))
        .acting_as(&owner)
        .json(json!({ "workflow_scheme_id": scheme_id }))
        .await
        .assert_redirect();

    // Create a Bug assigned to `dev` -> initial status is To Do + initial IssueStatusHistory recorded
    let bug_json = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": bug_type.id,
            "summary": "Fix race condition",
            "assignee_id": dev.id,
        }))
        .await
        .assert_created()
        .json();
    let bug_id = bug_json["id"].as_u64().unwrap();

    let initial_histories = IssueStatusHistory::query()
        .filter(IssueStatusHistory::issue_id.eq(bug_id))
        .get()
        .await?;
    assert_eq!(initial_histories.len(), 1);
    assert_eq!(initial_histories[0].to_status_id, todo.id);
    assert!(initial_histories[0].exited_at.is_none());

    // Viewer lacks TransitionIssues -> 403
    app.post(format!("/issues/{}/transitions", bug_id))
        .acting_as(&viewer)
        .json(json!({ "to_status_id": in_prog.id }))
        .await
        .assert_status(403);

    // Owner is NOT assignee -> fails `only_assignee` condition -> 403
    app.post(format!("/issues/{}/transitions", bug_id))
        .acting_as(&owner)
        .json(json!({ "to_status_id": in_prog.id }))
        .await
        .assert_status(403);

    // Trying to jump directly from To Do -> Done fails (no matching transition in Strict Bug Workflow) -> 422
    app.post(format!("/issues/{}/transitions", bug_id))
        .acting_as(&dev)
        .json(json!({ "to_status_id": done.id }))
        .await
        .assert_status(422);

    // Dev IS assignee -> To Do -> In Progress succeeds!
    app.post(format!("/issues/{}/transitions", bug_id))
        .acting_as(&dev)
        .json(json!({ "to_status_id": in_prog.id }))
        .await
        .assert_ok();

    // Verify status history closed previous row and opened new row
    let histories_after_first = IssueStatusHistory::query()
        .filter(IssueStatusHistory::issue_id.eq(bug_id))
        .order_by(IssueStatusHistory::id.asc())
        .get()
        .await?;
    assert_eq!(histories_after_first.len(), 2);
    assert!(histories_after_first[0].exited_at.is_some());
    assert!(histories_after_first[0].duration_seconds.is_some());
    assert_eq!(histories_after_first[1].from_status_id, Some(todo.id));
    assert_eq!(histories_after_first[1].to_status_id, in_prog.id);

    // In Progress -> In Review without comment fails validator -> 422 requires_screen
    let missing_comment_res = app
        .post(format!("/issues/{}/transitions", bug_id))
        .acting_as(&dev)
        .json(json!({ "to_status_id": review_status_id }))
        .await
        .assert_status(422)
        .json();
    assert_eq!(missing_comment_res["requires_screen"], true);
    assert!(
        missing_comment_res["missing_fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "comment")
    );

    // With comment -> succeeds AND post-function `assign_to_lead` assigns to `owner`!
    app.post(format!("/issues/{}/transitions", bug_id))
        .acting_as(&dev)
        .json(json!({
            "to_status_id": review_status_id,
            "comment": "Ready for QA verification."
        }))
        .await
        .assert_ok();
    let bug_in_review = Issue::find_or_fail(bug_id).await?;
    assert_eq!(bug_in_review.status_id, review_status_id);
    assert_eq!(bug_in_review.assignee_id, Some(owner.id));

    // Dev is NOT in qa_group -> fails `user_in_group` condition -> 403
    app.post(format!("/issues/{}/transitions", bug_id))
        .acting_as(&dev)
        .json(json!({
            "to_status_id": done.id,
            "resolution_id": done_res.id
        }))
        .await
        .assert_status(403);

    // qa_user IS in qa_group, missing resolution_id -> 422 Transition Screen prompt
    let missing_res = app
        .post(format!("/issues/{}/transitions", bug_id))
        .acting_as(&qa_user)
        .json(json!({ "to_status_id": done.id }))
        .await
        .assert_status(422)
        .json();
    assert_eq!(missing_res["requires_screen"], true);
    assert!(
        missing_res["missing_fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "resolution_id")
    );

    // qa_user submits resolution_id -> succeeds, sets resolved_at, adds automated comment, broadcasts BoardCardMoved
    app.post(format!("/issues/{}/transitions", bug_id))
        .acting_as(&qa_user)
        .json(json!({
            "to_status_id": done.id,
            "resolution_id": done_res.id
        }))
        .await
        .assert_ok();

    let bug_done = Issue::find_or_fail(bug_id).await?;
    assert_eq!(bug_done.status_id, done.id);
    assert_eq!(bug_done.resolution_id, Some(done_res.id));
    assert!(bug_done.resolved_at.is_some());

    let comments = Comment::query().filter(Comment::issue_id.eq(bug_id)).get().await?;
    assert!(
        comments
            .iter()
            .any(|c| c.body_text.contains("Approved by QA workflow."))
    );

    let activities = IssueActivity::query()
        .filter(IssueActivity::issue_id.eq(bug_id) & IssueActivity::field_name.eq("status_id"))
        .get()
        .await?;
    assert!(activities.len() >= 4); // baseline + 3 transitions

    broadcasts.assert_broadcasted::<BoardCardMoved>();

    // Verify Story in same project still uses Default Simplified Workflow (To Do -> Done directly works!)
    let story_json = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&dev)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "User profile page",
        }))
        .await
        .assert_created()
        .json();
    let story_id = story_json["id"].as_u64().unwrap();
    app.post(format!("/issues/{}/transitions", story_id))
        .acting_as(&dev)
        .json(json!({ "to_status_id": done.id }))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn lexorank_sprint_lifecycle_permissions_and_rollover_work(app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();

    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Scrum Org", Some("scrum-org")).await?;
    for u in [&dev, &viewer] {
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
        .json(json!({ "key": "SCR", "name": "Scrum Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("SCR"))
        .await?
        .unwrap();

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers_role.id,
        subject_type: SubjectType::User,
        subject_id: viewer.id,
    })
    .await?;

    // Viewer cannot create sprints (ManageSprints -> 403); outsider gets 404
    app.post(format!("/projects/{}/sprints", project.id))
        .acting_as(&viewer)
        .json(json!({ "name": "Unauthorized Sprint" }))
        .await
        .assert_status(403);
    app.post(format!("/projects/{}/sprints", project.id))
        .acting_as(&outsider)
        .json(json!({ "name": "Cross-Org Sprint" }))
        .await
        .assert_status(404);

    // Developer creates Sprint 1 and Sprint 2
    let sp1_json = app
        .post(format!("/projects/{}/sprints", project.id))
        .acting_as(&dev)
        .json(json!({ "name": "Sprint 1", "goal": "Core API" }))
        .await
        .assert_created()
        .json();
    let sp2_json = app
        .post(format!("/projects/{}/sprints", project.id))
        .acting_as(&dev)
        .json(json!({ "name": "Sprint 2", "goal": "Polish" }))
        .await
        .assert_created()
        .json();
    let sp1_id = sp1_json["id"].as_u64().unwrap();
    let sp2_id = sp2_json["id"].as_u64().unwrap();

    // Create 3 issues in backlog
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();

    let mut issue_ids = Vec::new();
    for (idx, pts) in [(1, 5.0), (2, 3.0), (3, 8.0)] {
        let res = app
            .post(format!("/projects/{}/issues", project.id))
            .acting_as(&dev)
            .json(json!({
                "issue_type_id": story_type.id,
                "summary": format!("Backlog item {idx}"),
                "story_points": pts,
            }))
            .await
            .assert_created()
            .json();
        issue_ids.push(res["id"].as_u64().unwrap());
    }

    // Move issue 1 & issue 2 into Sprint 1, and LexoRank issue 3 before issue 1 inside backlog/sprint
    app.patch(format!("/issues/{}/rank", issue_ids[0]))
        .acting_as(&dev)
        .json(json!({ "target_sprint_id": sp1_id }))
        .await
        .assert_ok();
    app.patch(format!("/issues/{}/rank", issue_ids[1]))
        .acting_as(&dev)
        .json(json!({
            "target_sprint_id": sp1_id,
            "next_issue_id": issue_ids[0],
        }))
        .await
        .assert_ok();

    let iss0 = Issue::find_or_fail(issue_ids[0]).await?;
    let iss1 = Issue::find_or_fail(issue_ids[1]).await?;
    assert_eq!(iss0.sprint_id, Some(sp1_id));
    assert_eq!(iss1.sprint_id, Some(sp1_id));
    assert!(
        iss1.rank < iss0.rank,
        "expected iss1 ({}) < iss0 ({})",
        iss1.rank,
        iss0.rank
    );

    // Start Sprint 1
    app.post(format!("/sprints/{}/start", sp1_id))
        .acting_as(&dev)
        .json(json!({ "goal": "Deliver Sprint 1" }))
        .await
        .assert_ok();

    let sp1_active = Sprint::find_or_fail(sp1_id).await?;
    assert_eq!(sp1_active.state, SprintState::Active);

    // Starting Sprint 2 while Sprint 1 is still active -> 422
    app.post(format!("/sprints/{}/start", sp2_id))
        .acting_as(&dev)
        .json(json!({}))
        .await
        .assert_status(422);

    // Complete issue 0 (Done), leave issue 1 incomplete (To Do)
    app.post(format!("/issues/{}/transitions", issue_ids[0]))
        .acting_as(&dev)
        .json(json!({ "to_status_id": done.id }))
        .await
        .assert_ok();

    // Viewer cannot complete sprint -> 403
    app.post(format!("/sprints/{}/complete", sp1_id))
        .acting_as(&viewer)
        .json(json!({ "target_sprint_id": sp2_id }))
        .await
        .assert_status(403);

    // Dev completes Sprint 1 rolling incomplete issues over to Sprint 2
    let complete_res = app
        .post(format!("/sprints/{}/complete", sp1_id))
        .acting_as(&dev)
        .json(json!({ "target_sprint_id": sp2_id }))
        .await
        .assert_ok()
        .json();
    assert_eq!(complete_res["completed_count"], 1);
    assert_eq!(complete_res["rolled_over_count"], 1);

    let sp1_closed = Sprint::find_or_fail(sp1_id).await?;
    assert_eq!(sp1_closed.state, SprintState::Closed);
    assert_eq!(sp1_closed.completed_by, Some(dev.id));

    let done_issue = Issue::find_or_fail(issue_ids[0]).await?;
    let rolled_issue = Issue::find_or_fail(issue_ids[1]).await?;
    assert_eq!(done_issue.sprint_id, Some(sp1_id));
    assert_eq!(rolled_issue.sprint_id, Some(sp2_id));

    // SprintEvents recorded for Completed on Sprint 1 and Added on Sprint 2
    let sp1_completed_events = SprintEvent::query()
        .filter(
            SprintEvent::sprint_id.eq(sp1_id)
                & SprintEvent::issue_id.eq(issue_ids[0])
                & SprintEvent::event_type.eq(SprintEventType::Completed),
        )
        .count()
        .await?;
    assert_eq!(sp1_completed_events, 1);

    let sp2_added_events = SprintEvent::query()
        .filter(
            SprintEvent::sprint_id.eq(sp2_id)
                & SprintEvent::issue_id.eq(issue_ids[1])
                & SprintEvent::event_type.eq(SprintEventType::Added),
        )
        .count()
        .await?;
    assert!(sp2_added_events >= 1);

    // Now Sprint 2 can be started!
    app.post(format!("/sprints/{}/start", sp2_id))
        .acting_as(&dev)
        .json(json!({}))
        .await
        .assert_ok();

    broadcasts.assert_broadcasted::<SprintUpdated>();

    // Verify LexoRank between helper directly
    let r_mid = lexorank::between(Some("0|hzzzzz:"), Some("0|mzzzzz:"));
    assert!("0|hzzzzz:" < r_mid.as_str() && r_mid.as_str() < "0|mzzzzz:");

    Ok(())
}

#[laravel::test]
async fn transition_only_user_can_move_columns_and_sprint_mutation_guards_hold(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let transitioner = User::factory().create().await?;
    let editor_no_sprint = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Reorder Perm Org", None).await?;
    for u in [&transitioner, &editor_no_sprint] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    let other_owner = User::factory().create().await?;
    let other_org = create_organization_with_defaults(&other_owner, "Foreign Epic Org", None).await?;
    app.post("/projects")
        .acting_as(&other_owner)
        .json(json!({ "key": "FEPC", "name": "Foreign Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let foreign_proj = Project::first_where(Project::organization_id.eq(other_org.id) & Project::key.eq("FEPC"))
        .await?
        .unwrap();
    let foreign_epic_type =
        IssueType::first_where(IssueType::organization_id.eq(other_org.id) & IssueType::hierarchy_level.eq(2))
            .await?
            .unwrap();
    let foreign_epic_res = app
        .post(format!("/projects/{}/issues", foreign_proj.id))
        .acting_as(&other_owner)
        .json(json!({ "issue_type_id": foreign_epic_type.id, "summary": "Foreign Epic" }))
        .await
        .assert_created()
        .json();
    let foreign_epic_id = foreign_epic_res["id"].as_u64().unwrap();

    // Custom scheme with two distinct roles: transitioner (Browse + Transition only) & editor_no_sprint (Browse + Edit only)
    let custom_scheme = create!(app::models::PermissionScheme {
        organization_id: org.id,
        name: "Split Board Perms",
        is_default: false,
    })
    .await?;
    let tr_role = create!(ProjectRole {
        organization_id: org.id,
        name: "Transitioners",
        description: None,
        is_system: false,
    })
    .await?;
    let ed_role = create!(ProjectRole {
        organization_id: org.id,
        name: "EditorsWithoutSprint",
        description: None,
        is_system: false,
    })
    .await?;
    for perm in [ProjectPermission::BrowseProjects, ProjectPermission::TransitionIssues] {
        create!(app::models::PermissionSchemeGrant {
            permission_scheme_id: custom_scheme.id,
            permission: perm,
            grantee_type: app::models::GranteeType::ProjectRole,
            grantee_id: Some(tr_role.id),
        })
        .await?;
    }
    for perm in [ProjectPermission::BrowseProjects, ProjectPermission::EditIssues] {
        create!(app::models::PermissionSchemeGrant {
            permission_scheme_id: custom_scheme.id,
            permission: perm,
            grantee_type: app::models::GranteeType::ProjectRole,
            grantee_id: Some(ed_role.id),
        })
        .await?;
    }

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "RPR", "name": "Rank Perm Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("RPR"))
        .await?
        .unwrap();
    update!(project {
        permission_scheme_id: custom_scheme.id,
    })
    .await?;

    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: tr_role.id,
        subject_type: SubjectType::User,
        subject_id: transitioner.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: ed_role.id,
        subject_type: SubjectType::User,
        subject_id: editor_no_sprint.id,
    })
    .await?;

    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let in_prog = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();

    let cf_num = create!(app::models::CustomField {
        organization_id: org.id,
        name: "Budget",
        field_key: "budget",
        field_type: app::models::CustomFieldType::Number,
        options: json!([]),
    })
    .await?;

    let sp1_res = app
        .post(format!("/projects/{}/sprints", project.id))
        .acting_as(&owner)
        .json(json!({ "name": "Closed S1" }))
        .await
        .assert_created()
        .json();
    let sp1_id = sp1_res["id"].as_u64().unwrap();
    app.post(format!("/sprints/{sp1_id}/start"))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok();
    app.post(format!("/sprints/{sp1_id}/complete"))
        .acting_as(&owner)
        .json(json!({ "target_sprint_id": null }))
        .await
        .assert_ok();

    let sp2_res = app
        .post(format!("/projects/{}/sprints", project.id))
        .acting_as(&owner)
        .json(json!({ "name": "Future S2" }))
        .await
        .assert_created()
        .json();
    let sp2_id = sp2_res["id"].as_u64().unwrap();

    let a_res = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_id": story_type.id, "summary": "Card A" }))
        .await
        .assert_created()
        .json();
    let b_res = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({ "issue_type_id": story_type.id, "summary": "Card B" }))
        .await
        .assert_created()
        .json();
    let a_id = a_res["id"].as_u64().unwrap();
    let b_id = b_res["id"].as_u64().unwrap();

    // 1. Transition-only user CANNOT pure-reorder within same column -> 403
    app.patch(format!("/issues/{b_id}/rank"))
        .acting_as(&transitioner)
        .json(json!({ "prev_issue_id": a_id }))
        .await
        .assert_status(403);

    // 2. Transition-only user CAN drag Card B to In Progress column (with prev_issue_id) -> 200 OK
    app.patch(format!("/issues/{b_id}/rank"))
        .acting_as(&transitioner)
        .json(json!({ "target_status_id": in_prog.id, "prev_issue_id": a_id }))
        .await
        .assert_ok();
    assert_eq!(Issue::find_or_fail(b_id).await?.status_id, in_prog.id);

    // 3. Editor WITHOUT ManageSprints gets 403 on PATCH /issues/{id} changing sprint_id
    app.patch(format!("/issues/{b_id}"))
        .acting_as(&editor_no_sprint)
        .json(json!({ "sprint_id": sp2_id }))
        .await
        .assert_status(403);

    // 4. Owner CANNOT move issue into Closed sprint via PATCH /issues/{id} -> 422
    app.patch(format!("/issues/{b_id}"))
        .acting_as(&owner)
        .json(json!({ "sprint_id": sp1_id }))
        .await
        .assert_unprocessable();

    // 5. Transition with cross-org epic_id -> 422, and invalid custom field -> 422 (not 500)
    app.post(format!("/issues/{a_id}/transitions"))
        .acting_as(&owner)
        .json(json!({ "to_status_id": in_prog.id, "epic_id": foreign_epic_id }))
        .await
        .assert_unprocessable();
    app.post(format!("/issues/{a_id}/transitions"))
        .acting_as(&owner)
        .json(json!({
            "to_status_id": in_prog.id,
            "fields": { format!("cf_{}", cf_num.id): "not-a-number" }
        }))
        .await
        .assert_unprocessable();

    Ok(())
}
