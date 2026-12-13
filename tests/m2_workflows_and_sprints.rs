use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::events::{BoardCardMoved, SprintUpdated};
use app::models::{
    Comment, Group, GroupMember, Issue, IssueActivity, IssueStatusHistory, IssueType, OrgRole, OrganizationMember,
    Project, ProjectPermission, ProjectRole, ProjectRoleAssignment, Resolution, Sprint, SprintEvent, SprintEventType,
    SprintState, Status, StatusCategory, SubjectType, User, Workflow,
};
use app::support::lexorank;
use laravel::broadcast;
use laravel::model::{create, update};
use laravel::testing::prelude::*;

#[laravel::test(app = app::testing::create)]
async fn stored_validator_errors_are_visible_and_repairs_preserve_valid_rules(app: Application) -> laravel::Result<()> {
    use app::models::WorkflowTransition;
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Repair", Some("repair")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"REP","name":"Repair","template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("REP"))
        .await?
        .unwrap();
    let todo = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let wf=app.post("/organizations/workflows").acting_as(&owner).json(json!({"name":"Legacy","statuses":[{"status_id":todo.id,"is_initial":true},{"status_id":done.id}],"transitions":[{"name":"Close","to_status_id":done.id}]})).await.assert_created().json();
    let id = wf["id"].as_u64().unwrap();
    let edit = format!("/organizations/workflows/{id}");
    let mut edge = WorkflowTransition::first_where(WorkflowTransition::workflow_id.eq(id))
        .await?
        .unwrap();
    let scheme = app
        .post("/organizations/workflow-schemes")
        .acting_as(&owner)
        .json(json!({"name":"Repair","entries":[{"issue_type_id":null,"workflow_id":id}]}))
        .await
        .assert_created()
        .json();
    let sid = scheme["id"].as_u64().unwrap();
    let settings = format!("/projects/{}/settings", project.id);
    app.patch(&settings)
        .acting_as(&owner)
        .json(json!({"workflow_scheme_id":sid}))
        .await
        .assert_redirect();
    let delete = format!("/organizations/workflow-schemes/{sid}");
    app.delete(&delete)
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_unprocessable();
    let project = Project::find_or_fail(project.id).await?;
    assert_eq!(project.workflow_scheme_id, Some(sid));
    let created = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({"issue_type_id":task.id,"summary":"Protected"}))
        .await
        .assert_created()
        .json();
    let issue = Issue::find_or_fail(created["id"].as_u64().unwrap()).await?;
    let repair =
        |rules: serde_json::Value| json!({"transitions":[{"name":"Close","to_status_id":done.id,"validators":rules}]});
    let comment = json!({"type":"required_comment"});
    for (raw, idx) in [
        (json!({"legacy":true}), json!(null)),
        (json!([comment, null]), json!(1)),
        (json!([comment,{"type":"legacy_check","config":12}]), json!(1)),
    ] {
        update!(edge {
            validators: raw.clone()
        })
        .await?;
        app.get("/organizations/workflows")
            .acting_as(&owner)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("workflows.1.transitions.0.validators", raw.clone())
            .equals("workflows.1.transitions.0.validator_errors.0.index", idx);
        app.patch(&edit)
            .acting_as(&owner)
            .json(repair(raw.clone()))
            .await
            .assert_unprocessable();
        app.patch(&edit)
            .acting_as(&member)
            .json(repair(json!([])))
            .await
            .assert_forbidden();
        assert_eq!(WorkflowTransition::find_or_fail(edge.id).await?.validators, raw);
        assert!(
            app::services::workflow_engine::WorkflowEngine::available_transitions(&owner, &project, &issue)
                .await?
                .is_empty()
        );
        app.patch(format!("/issues/{}", issue.id))
            .acting_as(&owner)
            .json(json!({"status_id":done.id}))
            .await
            .assert_unprocessable();
        assert_eq!(Issue::find_or_fail(issue.id).await?.status_id, todo.id);
    }
    app.patch(&edit)
        .acting_as(&owner)
        .json(repair(json!([comment])))
        .await
        .assert_ok();
    let routes =
        app::services::workflow_engine::WorkflowEngine::available_transitions(&owner, &project, &issue).await?;
    assert_eq!(routes.len(), 1);
    assert!(routes[0].requires_comment);
    app.patch(&settings)
        .acting_as(&owner)
        .json(json!({"workflow_scheme_id":null}))
        .await
        .assert_redirect();
    app.delete(&delete).acting_as(&owner).await.assert_redirect();
    assert!(app::models::WorkflowScheme::find(sid).await?.is_none());
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn workflow_initial_is_explicit_and_legacy_graphs_require_repair(app: Application) -> laravel::Result<()> {
    use app::models::{OrganizationProjectTemplate, WorkflowSchemeEntry, WorkflowStatus};
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Initial checks", Some("initial-checks")).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"INIT","name":"Initial","template":"scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("INIT"))
        .await?
        .unwrap();
    let todo = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let done = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let created = app
        .post("/organizations/workflows")
        .acting_as(&owner)
        .json(json!({"name":"Fresh"}))
        .await
        .assert_created()
        .json();
    let wid = created["id"].as_u64().unwrap();
    let edit = format!("/organizations/workflows/{wid}");
    let mut initial = WorkflowStatus::first_where(WorkflowStatus::workflow_id.eq(wid))
        .await?
        .unwrap();
    assert!(initial.is_initial && initial.status_id == todo.id);
    for statuses in [
        json!([]),
        json!([{"status_id":done.id}]),
        json!([{"status_id":todo.id,"is_initial":true},{"status_id":done.id,"is_initial":true}]),
    ] {
        let payload = json!({"name":"Invalid","statuses":statuses});
        app.post("/organizations/workflows")
            .acting_as(&owner)
            .json(payload.clone())
            .await
            .assert_unprocessable();
        app.patch(&edit)
            .acting_as(&owner)
            .json(payload)
            .await
            .assert_unprocessable();
    }
    assert_eq!(Workflow::find_or_fail(wid).await?.name, "Fresh");
    let binding = json!({"name":"Binding","entries":[{"issue_type_id":null,"workflow_id":wid}]});
    let scheme = app
        .post("/organizations/workflow-schemes")
        .acting_as(&owner)
        .json(binding.clone())
        .await
        .assert_created()
        .json();
    let settings = format!("/projects/{}/settings", project.id);
    let assign = json!({"workflow_scheme_id":scheme["id"]});
    update!(initial { is_initial: false }).await?;
    app.patch(&settings)
        .acting_as(&owner)
        .json(json!({"name":"Rollback","workflow_scheme_id":scheme["id"]}))
        .await
        .assert_unprocessable();
    assert_eq!(Project::find_or_fail(project.id).await?.name, "Initial");
    app.post("/organizations/workflow-schemes")
        .acting_as(&owner)
        .json(json!({"name":"Rejected","entries":binding["entries"]}))
        .await
        .assert_unprocessable();
    let original = project.workflow_scheme_id.unwrap();
    app.patch(format!("/organizations/workflow-schemes/{original}"))
        .acting_as(&owner)
        .json(json!({"entries":binding["entries"]}))
        .await
        .assert_unprocessable();
    assert!(
        !WorkflowSchemeEntry::query()
            .filter(WorkflowSchemeEntry::workflow_scheme_id.eq(original) & WorkflowSchemeEntry::workflow_id.eq(wid))
            .exists()
            .await?
    );
    app.patch(&edit)
        .acting_as(&owner)
        .json(json!({"name":"Unrepaired"}))
        .await
        .assert_unprocessable();
    update!(initial { is_initial: true }).await?;
    app.patch(&settings)
        .acting_as(&owner)
        .json(assign)
        .await
        .assert_redirect();
    let templates = format!("/projects/{}/templates", project.id);
    let tpl = app
        .post(&templates)
        .acting_as(&owner)
        .json(json!({"name":"Snapshot","category":"software"}))
        .await
        .assert_created()
        .json();
    let mut saved = OrganizationProjectTemplate::find_or_fail(tpl["custom_template_id"].as_u64().unwrap()).await?;
    let mut bad = saved.blueprint_json.clone();
    bad["workflow"]["statuses"][0]["is_initial"] = json!(false);
    update!(saved { blueprint_json: bad }).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"BAD","name":"Broken","template":"scrum","blueprint_key":format!("custom:{}",saved.id)}))
        .await
        .assert_unprocessable();
    assert!(
        Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("BAD"))
            .await?
            .is_none()
    );
    let issues = format!("/projects/{}/issues", project.id);
    let issue = json!({"summary":"Must start safely","issue_type_id":task.id});
    update!(initial { is_initial: false }).await?;
    for multiple in [false, true] {
        if multiple {
            update!(initial { is_initial: true }).await?;
            create!(WorkflowStatus {
                workflow_id: wid,
                status_id: done.id,
                is_initial: true
            })
            .await?;
        }
        let error = app
            .post(&issues)
            .acting_as(&owner)
            .json(issue.clone())
            .await
            .assert_unprocessable()
            .json();
        assert!(error.to_string().contains("exactly one initial status"), "{error}");
        app.post(&templates)
            .acting_as(&owner)
            .json(json!({"name":"Broken snapshot","category":"software"}))
            .await
            .assert_unprocessable();
    }
    assert_eq!(Project::find_or_fail(project.id).await?.issue_counter, 0);
    app.patch(&edit).acting_as(&owner).json(json!({
        "statuses":[{"status_id":done.id},{"status_id":todo.id,"is_initial":true}],
        "transitions":[{"name":"Complete","from_status_id":todo.id,"to_status_id":done.id,"validators":[{"type":"require_comment"}]}]
    })).await.assert_ok();
    let row = app
        .post(&issues)
        .acting_as(&owner)
        .json(issue)
        .await
        .assert_created()
        .json();
    let persisted = Issue::find_or_fail(row["id"].as_u64().unwrap()).await?;
    assert_eq!(persisted.status_id, todo.id);
    // Legacy template spelling must enforce the same comment requirement.
    app.patch(format!("/issues/{}", persisted.id))
        .acting_as(&owner)
        .json(json!({"status_id":done.id}))
        .await
        .assert_unprocessable();
    let repaired = Project::find_or_fail(project.id).await?;
    let routes =
        app::services::workflow_engine::WorkflowEngine::available_transitions(&owner, &repaired, &persisted).await?;
    assert!(routes.iter().any(|t| t.requires_comment));
    app.post(&issues)
        .acting_as(&owner)
        .json(json!({"summary":"Skip","issue_type_id":task.id,"status_id":done.id}))
        .await
        .assert_unprocessable();
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn project_admin_cannot_change_schemes_or_partially_write_settings(app: Application) -> laravel::Result<()> {
    use app::models::{IssueSecurityLevel, IssueSecurityScheme};
    let owner = User::factory().create().await?;
    let lead = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Scheme checks", Some("scheme-checks")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: lead.id,
        role: OrgRole::Member,
        joined_at: laravel::now()
    })
    .await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key":"GUARD","name":"Guard","template":"scrum","lead_id":lead.id}))
        .await
        .assert_redirect();
    let p = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("GUARD"))
        .await?
        .unwrap();
    let url = format!("/projects/{}/settings", p.id);
    let security = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Private"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: security.id,
        name: "Secret"
    })
    .await?;
    let wf = app
        .post("/organizations/workflow-schemes")
        .acting_as(&owner)
        .json(json!({"name":"Alternative","entries":[]}))
        .await
        .assert_created()
        .json();
    for (field, value) in [
        ("workflow_scheme_id", wf["id"].clone()),
        ("workflow_scheme_id", json!(null)),
        ("issue_security_scheme_id", json!(security.id)),
        ("permission_scheme_id", json!(p.permission_scheme_id + 100)),
        ("notification_scheme_id", json!(99999)),
        ("field_screen_scheme_id", json!(99999)),
    ] {
        app.patch(&url)
            .acting_as(&lead)
            .json(json!({"name":"Unauthorized",(field):value}))
            .await
            .assert_status(403);
        let after = Project::find_or_fail(p.id).await?;
        assert_eq!(after.name, p.name);
        assert_eq!(after.workflow_scheme_id, p.workflow_scheme_id);
        assert_eq!(after.issue_security_scheme_id, None);
    }
    app.patch(&url).acting_as(&lead).json(json!({"name":"Allowed","workflow_scheme_id":p.workflow_scheme_id,"permission_scheme_id":p.permission_scheme_id,"notification_scheme_id":p.notification_scheme_id,"issue_security_scheme_id":null,"field_screen_scheme_id":null})).await.assert_redirect();
    app.patch(&url).acting_as(&owner).json(json!({"name":"Rollback","workflow_scheme_id":wf["id"],"issue_security_scheme_id":security.id,"issue_type_ids":[]})).await.assert_unprocessable();
    let after = Project::find_or_fail(p.id).await?;
    assert_eq!(after.name, "Allowed");
    assert_eq!(after.workflow_scheme_id, p.workflow_scheme_id);
    assert_eq!(after.issue_security_scheme_id, None);
    app.patch(&url)
        .acting_as(&owner)
        .json(json!({"workflow_scheme_id":wf["id"],"issue_security_scheme_id":security.id}))
        .await
        .assert_redirect();
    let after = Project::find_or_fail(p.id).await?;
    assert_eq!(after.workflow_scheme_id, wf["id"].as_u64());
    assert_eq!(after.issue_security_scheme_id, Some(security.id));
    app.patch(&url)
        .acting_as(&lead)
        .json(json!({"issue_security_scheme_id":null}))
        .await
        .assert_status(403);
    let security_url = format!("/admin/security-schemes/{}", security.id);
    app.delete(&security_url)
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_unprocessable();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let row = app
        .post(format!("/projects/{}/issues", p.id))
        .acting_as(&owner)
        .json(json!({"summary":"Restricted","issue_type_id":task.id}))
        .await
        .assert_created()
        .json();
    let mut secret = Issue::find_or_fail(row["id"].as_u64().unwrap()).await?;
    update!(secret {
        security_level_id: Some(level.id)
    })
    .await?;
    app.patch(&url)
        .acting_as(&owner)
        .json(json!({"issue_security_scheme_id":null}))
        .await
        .assert_redirect();
    app.patch(&security_url)
        .acting_as(&owner)
        .json(json!({"levels":[]}))
        .await
        .assert_unprocessable();
    app.delete(&security_url)
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_unprocessable();
    assert_eq!(Issue::find_or_fail(secret.id).await?.security_level_id, Some(level.id));
    let unused = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Unused"
    })
    .await?;
    create!(IssueSecurityLevel {
        issue_security_scheme_id: unused.id,
        name: "Unused level"
    })
    .await?;
    app.delete(format!("/admin/security-schemes/{}", unused.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok();
    assert!(IssueSecurityScheme::find(unused.id).await?.is_none());
    Ok(())
}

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
        .json(json!({ "name": "In Review", "category": "in_progress", "description": "  Awaiting feedback  " }))
        .await
        .assert_created()
        .json();
    let review_status_id = review_status["id"].as_u64().unwrap();
    let duplicate = app
        .post("/organizations/statuses")
        .acting_as(&owner)
        .json(json!({ "name": "In-Review", "category": "done", "description": "Do not overwrite" }))
        .await
        .assert_unprocessable()
        .json();
    assert_eq!(
        duplicate["errors"]["name"][0],
        "A status with this name already exists."
    );
    app.post("/organizations/statuses")
        .acting_as(&dev)
        .json(json!({ "name": "Unauthorized status", "category": "done" }))
        .await
        .assert_forbidden();
    let persisted = Status::find_or_fail(review_status_id).await?;
    assert_eq!(persisted.name, "In Review");
    assert_eq!(persisted.category, StatusCategory::InProgress);
    assert_eq!(persisted.description.as_deref(), Some("Awaiting feedback"));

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

    // A group move that fails midway leaves the first issue in its original bucket.
    app.patch(format!("/issues/{a_id}/rank"))
        .acting_as(&owner)
        .json(json!({ "issue_ids": [a_id, foreign_epic_id], "target_sprint_id": sp2_id }))
        .await
        .assert_status(404);
    assert_eq!(Issue::find_or_fail(a_id).await?.sprint_id, None);

    app.patch(format!("/issues/{a_id}/rank"))
        .acting_as(&editor_no_sprint)
        .json(json!({ "issue_ids": [b_id, a_id], "target_sprint_id": sp2_id }))
        .await
        .assert_status(403);

    app.patch(format!("/issues/{a_id}/rank"))
        .acting_as(&owner)
        .json(json!({ "issue_ids": [b_id, a_id], "target_sprint_id": sp2_id }))
        .await
        .assert_ok();
    let moved_a = Issue::find_or_fail(a_id).await?;
    let moved_b = Issue::find_or_fail(b_id).await?;
    assert_eq!(moved_a.sprint_id, Some(sp2_id));
    assert_eq!(moved_b.sprint_id, Some(sp2_id));
    assert!(moved_b.rank < moved_a.rank);

    app.patch(format!("/issues/{a_id}/rank"))
        .acting_as(&owner)
        .json(json!({ "issue_ids": [b_id, a_id], "target_sprint_id": null }))
        .await
        .assert_ok();
    assert_eq!(Issue::find_or_fail(a_id).await?.sprint_id, None);
    assert_eq!(Issue::find_or_fail(b_id).await?.sprint_id, None);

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

    app.patch(format!("/issues/{a_id}/rank"))
        .acting_as(&transitioner)
        .json(json!({ "issue_ids": [a_id, b_id], "target_status_id": in_prog.id }))
        .await
        .assert_status(403);
    assert_ne!(Issue::find_or_fail(a_id).await?.status_id, in_prog.id);

    app.patch(format!("/issues/{a_id}/rank"))
        .acting_as(&owner)
        .json(json!({ "issue_ids": [a_id, b_id], "target_status_id": in_prog.id }))
        .await
        .assert_ok();
    assert_eq!(Issue::find_or_fail(a_id).await?.status_id, in_prog.id);
    assert_eq!(Issue::find_or_fail(b_id).await?.status_id, in_prog.id);

    Ok(())
}
