use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::issues::update::{UpdateIssueParams, update_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::console::dispatch_due_scheduled_automations;
use app::listeners::automation_triggers::dispatch_single_automation_rule;
use app::models::{
    AutomationRule, AutomationRuleRun, AutomationRunStatus, Comment, Issue, IssueType, OrgRole, OrganizationMember,
    Priority, Project, ProjectRole, ProjectRoleAssignment, Sprint, SprintState, Status, SubjectType, User,
};
use laravel::db;
use laravel::http::client;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use serde_json::json;

#[derive(db::FromRow)]
struct WfRow {
    status: String,
}

fn app_with_database_workflows() -> Application {
    app::testing::configure()
        .with_env("WORKFLOW_STORE", "database")
        .create()
}

async fn make_issue(
    project: &Project,
    reporter: &User,
    issue_type_id: u64,
    priority_id: Option<u64>,
    assignee_id: Option<u64>,
    parent_id: Option<u64>,
    summary: &str,
) -> laravel::Result<Issue> {
    create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: reporter.clone(),
        issue_type_id,
        status_id: None,
        priority_id,
        summary: summary.to_owned(),
        description_json: None,
        assignee_id,
        team_id: None,
        parent_id,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec![],
        component_ids: vec![],
        fix_version_ids: vec![],
        affects_version_ids: vec![],
        automation_depth: 0,
    })
    .await
}

async fn setup_scrum_project(
    app: &Application,
    owner: &User,
    member: &User,
    key: &str,
    org_name: &str,
) -> laravel::Result<(app::models::Organization, Project)> {
    let org = create_organization_with_defaults(owner, org_name, None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(owner)
        .json(json!({ "key": key, "name": format!("{key} Project"), "template": "scrum" }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq(key))
        .await?
        .unwrap();

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;

    Ok((org, project))
}

#[laravel::test(app = app_with_database_workflows)]
async fn durable_workflow_database_store_conditions_actions_and_audit_log(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let http = client::fake().with("hooks.example.test/*", json!({ "ok": true }));

    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let (org, project) = setup_scrum_project(&app, &owner, &member, "AUT", "Automation Org").await?;

    // Member without Project Admin permission gets 403 on project automation CRUD
    app.post(format!("/projects/{}/automation", project.id))
        .acting_as(&member)
        .json(json!({
            "name": "Unauthorized Rule",
            "trigger_type": "issue_created",
            "trigger_config": {},
            "rule_tree": { "conditions": [], "branches": [], "actions": [] }
        }))
        .await
        .assert_forbidden();

    // Create durable automation rule via HTTP handler
    app.post(format!("/projects/{}/automation", project.id))
        .acting_as(&owner)
        .json(json!({
            "name": "High Priority Auto-Triage",
            "description": "Adds comment, creates sub-task, notifies webhook and email",
            "is_enabled": true,
            "trigger_type": "issue_created",
            "trigger_config": {},
            "rule_tree": {
                "conditions": [
                    { "type": "jql", "jql": "priority = High" },
                    { "type": "issue_fields", "field": "summary", "operator": "contains", "value": "Outage" }
                ],
                "branches": [],
                "actions": [
                    { "type": "edit_issue", "fields": { "labels": ["triage", "urgent"] } },
                    { "type": "add_comment", "body": "Auto-triaged {{issue.key}}: {{issue.summary}}" },
                    { "type": "create_subtasks", "subtasks": [{ "summary": "Investigate {{issue.key}}" }] },
                    { "type": "send_email", "to": "reporter", "subject": "Urgent {{issue.key}}", "body": "Created {{issue.key}}" },
                    { "type": "send_webhook", "channel_type": "slack", "url": "https://hooks.example.test/services/123", "message": "Alert {{issue.key}}" }
                ]
            }
        }))
        .await
        .assert_status(201);

    let rule = AutomationRule::first_where(
        AutomationRule::organization_id.eq(org.id) & AutomationRule::name.eq("High Priority Auto-Triage"),
    )
    .await?
    .expect("automation rule created");

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let high_priority = Priority::first_where(Priority::organization_id.eq(org.id) & Priority::name.eq("High"))
        .await?
        .unwrap();

    let closed_sprint = create!(Sprint {
        project_id: project.id,
        name: "Previously completed sprint",
        state: SprintState::Closed,
        position: 1,
    })
    .await?;
    let issue = db::transaction(async |_| {
        let mut issue = make_issue(
            &project,
            &owner,
            task_type.id,
            Some(high_priority.id),
            Some(member.id),
            None,
            "Production Outage on API",
        )
        .await?;
        update!(issue {
            sprint_id: Some(closed_sprint.id)
        })
        .await?;
        Ok(issue)
    })
    .await?;

    // Verify durable workflow run persisted in database `workflow_runs` and `automation_rule_runs`
    let runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.eq(rule.id) & AutomationRuleRun::trigger_issue_id.eq(issue.id))
        .get()
        .await?;
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    assert_eq!(run.status, AutomationRunStatus::Success);
    assert_eq!(run.trigger_issue_id, Some(issue.id));
    assert!(run.workflow_run_id.is_some());
    assert!(run.attempts >= 1);
    assert!(run.duration_ms.is_some());

    let wf_id = run.workflow_run_id.as_deref().unwrap_or_default();
    let mut wf_rows: Vec<WfRow> = Vec::new();
    db::query!("SELECT status FROM workflow_runs WHERE id::text = {wf_id}")
        .each_as::<WfRow, _, _>(|row| {
            wf_rows.push(row);
            async { Ok(()) }
        })
        .await?;
    assert_eq!(wf_rows.len(), 1, "durable workflow run must be stored in postgres");
    assert!(!wf_rows[0].status.is_empty());

    // Verify actions executed: comment + sub-task + webhook
    let comments = Comment::query().filter(Comment::issue_id.eq(issue.id)).get().await?;
    assert!(
        comments
            .iter()
            .any(|c| c.body_text.contains(&format!("Auto-triaged {}", issue.key))),
        "automation add_comment must render issue template tokens"
    );

    let subtasks = Issue::query().filter(Issue::parent_id.eq(issue.id)).get().await?;
    assert_eq!(subtasks.len(), 1);
    assert_eq!(subtasks[0].summary, format!("Investigate {}", issue.key));
    assert_eq!(subtasks[0].sprint_id, None);
    assert_eq!(subtasks[0].priority_id, high_priority.id);

    http.assert_sent(|req| {
        req.url() == "https://hooks.example.test/services/123"
            && req.data()["text"].as_str().unwrap_or("").contains(&issue.key)
    });

    // Builder & Edit Inertia routes
    app.get(format!("/projects/{}/automation/builder", project.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Automation/Builder");
    app.get(format!("/projects/{}/automation/{}/edit", project.id, rule.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Automation/Builder");
    app.get("/admin/automation/builder")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Automation/Builder");

    // Rule Audit Log Inertia endpoint
    app.get(format!("/projects/{}/automation/{}/runs", project.id, rule.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Settings/Automation/AuditLog")
        .has("runs");

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn automation_triggers_strategies_branches_cycle_guard_scheduled_and_webhook(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let dev1 = User::factory().create().await?;
    let dev2 = User::factory().create().await?;
    let (org, project) = setup_scrum_project(&app, &owner, &dev1, "CYC", "Cycle Guard Org").await?;

    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev2.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: dev2.id,
    })
    .await?;

    // Another org cannot access this project's automation rules -> 404
    let other_owner = User::factory().create().await?;
    let _other_org = create_organization_with_defaults(&other_owner, "Other Org", None).await?;
    app.get(format!("/projects/{}/automation", project.id))
        .acting_as(&other_owner)
        .await
        .assert_not_found();

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let subtask_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Sub-task"))
        .await?
        .unwrap();
    let done_status = Status::first_where(Status::organization_id.eq(org.id) & Status::name.eq("Done"))
        .await?
        .unwrap();

    // 1. Round-robin assignment rule on issue_created
    let rr_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Round Robin Assign",
        description: None,
        is_enabled: true,
        trigger_type: "issue_created",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [
                {
                    "type": "assign",
                    "mode": "round_robin",
                    "candidate_user_ids": [dev1.id, dev2.id]
                }
            ]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let i1 = make_issue(&project, &owner, task_type.id, None, None, None, "RR 1").await?;
    let i2 = make_issue(&project, &owner, task_type.id, None, None, None, "RR 2").await?;
    let i1_refreshed = Issue::find_or_fail(i1.id).await?;
    let i2_refreshed = Issue::find_or_fail(i2.id).await?;
    assert_eq!(i1_refreshed.assignee_id, Some(dev1.id));
    assert_eq!(i2_refreshed.assignee_id, Some(dev2.id));

    // Disable RR rule before next tests
    let mut rr_mut = rr_rule;
    update!(rr_mut { is_enabled: false }).await?;

    // 2. Balanced workload assignment + incoming_webhook trigger
    app.post("/admin/automation")
        .acting_as(&owner)
        .json(json!({
            "name": "Incoming Webhook Balanced Assign",
            "is_enabled": true,
            "trigger_type": "incoming_webhook",
            "trigger_config": {},
            "rule_tree": {
                "conditions": [],
                "branches": [],
                "actions": [
                    {
                        "type": "assign",
                        "mode": "balanced_workload",
                        "candidate_user_ids": [dev1.id, dev2.id]
                    }
                ]
            }
        }))
        .await
        .assert_status(201);

    let hook_rule = AutomationRule::first_where(
        AutomationRule::organization_id.eq(org.id) & AutomationRule::name.eq("Incoming Webhook Balanced Assign"),
    )
    .await?
    .unwrap();
    let token = hook_rule
        .webhook_token
        .clone()
        .expect("incoming webhook token generated");

    // Give dev1 an extra open issue so dev2 has fewer open issues -> balanced_workload picks dev2
    let _extra_for_dev1 = make_issue(&project, &owner, task_type.id, None, Some(dev1.id), None, "Dev1 Load").await?;
    let target_issue = make_issue(
        &project,
        &owner,
        task_type.id,
        None,
        None,
        None,
        "Needs Balanced Assign",
    )
    .await?;

    app.post(format!(
        "/api/v1/automation/webhooks/{token}?issue_key={}",
        target_issue.key
    ))
    .json(json!({ "source": "ci" }))
    .await
    .assert_status(202);

    let target_refreshed = Issue::find_or_fail(target_issue.id).await?;
    assert_eq!(target_refreshed.assignee_id, Some(dev2.id));

    // 3. Branch Related Issues: when sub-task transitions to Done, transition parent to Done
    let parent = make_issue(&project, &owner, task_type.id, None, None, None, "Parent Task").await?;
    let sub = make_issue(
        &project,
        &owner,
        subtask_type.id,
        None,
        None,
        Some(parent.id),
        "Subtask 1",
    )
    .await?;

    let branch_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Close Parent When Subtasks Done",
        description: None,
        is_enabled: true,
        trigger_type: "issue_transitioned",
        trigger_config: json!({ "to_status_id": done_status.id }),
        rule_tree: json!({
            "conditions": [],
            "branches": [
                {
                    "relation": "parent",
                    "conditions": [],
                    "actions": [
                        { "type": "transition_issue", "status_name": "Done" }
                    ]
                }
            ],
            "actions": []
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    update_issue(
        sub,
        &owner,
        UpdateIssueParams {
            status_id: Sometimes::Present(done_status.id),
            ..Default::default()
        },
        0,
    )
    .await?;
    let parent_after = Issue::find_or_fail(parent.id).await?;
    assert_eq!(
        parent_after.status_id, done_status.id,
        "parent should transition to Done via branch rule"
    );

    // 4. Cycle guard: dispatching at automation_depth = 3 skips execution cleanly
    let guard_run =
        dispatch_single_automation_rule(&branch_rule, Some(parent.id), "issue_transitioned", json!({}), 3).await?;
    assert_eq!(guard_run.status, AutomationRunStatus::SkippedCycleGuard);

    // Also test self-loop field_value_changed rule terminates without infinite recursion
    let loop_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Self Loop Guard Rule",
        description: None,
        is_enabled: true,
        trigger_type: "field_value_changed",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [
                { "type": "edit_issue", "fields": { "summary": "Loop {{issue.summary}}" } }
            ]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;
    let loop_issue = Issue::find_or_fail(i1.id).await?;
    update_issue(
        loop_issue,
        &owner,
        UpdateIssueParams {
            summary: Sometimes::Present("Trigger Loop".to_owned()),
            ..Default::default()
        },
        0,
    )
    .await?;
    let loop_runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.eq(loop_rule.id))
        .get()
        .await?;
    assert!(
        loop_runs
            .iter()
            .any(|r| r.status == AutomationRunStatus::SkippedCycleGuard),
        "recursive automation must halt at depth 3 with skipped_cycle_guard"
    );

    // 5. Scheduled automation trigger (* * * * * cron + JQL)
    let mut loop_mut = loop_rule;
    update!(loop_mut { is_enabled: false }).await?;

    let sched_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Scheduled Comment",
        description: None,
        is_enabled: true,
        trigger_type: "scheduled",
        trigger_config: json!({ "cron": "* * * * *", "jql": format!("key = {}", i2.key) }),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [{ "type": "add_comment", "body": "Scheduled ping on {{issue.key}}" }]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let dispatched = dispatch_due_scheduled_automations().await?;
    assert!(dispatched >= 1);
    let sched_runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.eq(sched_rule.id))
        .get()
        .await?;
    assert_eq!(sched_runs.len(), 1);
    assert_eq!(sched_runs[0].status, AutomationRunStatus::Success);

    // 6. Sprint started trigger
    let sprint_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Sprint Started Action",
        description: None,
        is_enabled: true,
        trigger_type: "sprint_started",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [{ "type": "send_webhook", "channel_type": "discord", "url": "https://hooks.example.test/discord", "message": "Sprint started!" }]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;
    let _http = client::fake().with("hooks.example.test/*", json!({ "ok": true }));
    let sprint = create!(Sprint {
        project_id: project.id,
        name: "Auto Sprint",
        goal: None,
        state: SprintState::Future,
        position: 1,
        start_date: None,
        end_date: None,
    })
    .await?;
    app.post(format!("/sprints/{}/start", sprint.id))
        .acting_as(&owner)
        .json(json!({ "name": "Auto Sprint", "goal": "Go" }))
        .await
        .assert_ok();

    let sprint_runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.eq(sprint_rule.id))
        .get()
        .await?;
    assert_eq!(sprint_runs.len(), 1);
    assert_eq!(sprint_runs[0].status, AutomationRunStatus::Success);

    Ok(())
}
