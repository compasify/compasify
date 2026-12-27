use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::issues::update::{UpdateIssueParams, update_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::console::dispatch_due_scheduled_automations;
use app::listeners::automation_triggers::dispatch_single_automation_rule;
use app::models::{
    AutomationRule, AutomationRuleRun, AutomationRunStatus, Comment, GranteeType, Issue, IssueSecurityLevel,
    IssueSecurityScheme, IssueType, OrgRole, OrganizationMember, PermissionSchemeGrant, Priority, Project,
    ProjectPermission, ProjectRole, ProjectRoleAssignment, Sprint, SprintState, Status, SubjectType, User,
};
use app::workflows::AutomationRunWorkflow;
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
async fn automation_builder_previews_draft_and_saved_rule_runs_on_issue_created(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let (org, project) = setup_scrum_project(&app, &owner, &member, "PREV", "Preview Org").await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let example = make_issue(&project, &owner, task.id, None, None, None, "Service outage").await?;
    let rule_tree = json!({
        "conditions": [{ "type": "issue_fields", "field": "summary", "operator": "contains", "value": "outage" }],
        "actions": [{ "type": "add_comment", "body": "Review {{issue.key}}" }],
    });
    let base = format!("/projects/{}/automation", project.id);
    let preview_url = format!("{base}/preview");
    let mut draft = json!({
        "issue_key": example.key.to_ascii_lowercase(),
        "trigger_type": "issue_created",
        "rule_tree": rule_tree,
    });

    app.post(&preview_url)
        .acting_as(&owner)
        .json(draft.clone())
        .await
        .assert_ok()
        .assert_json(json!({
            "trigger_matched": true,
            "steps": [{ "step": "trigger", "status": "matched" }, { "status": "passed" }],
            "actions": [{ "type": "add_comment", "target_issue_id": example.id }],
        }));

    app.post("/admin/automation/preview")
        .acting_as(&owner)
        .json(draft.clone())
        .await
        .assert_ok()
        .assert_json_path("trigger_matched", true);
    for url in [preview_url.as_str(), "/admin/automation/preview"] {
        draft["trigger_config"] = json!(null);
        app.post(url)
            .acting_as(&owner)
            .json(draft.clone())
            .await
            .assert_ok()
            .assert_json_path("trigger_matched", true);
        draft["trigger_config"] = json!([]);
        app.post(url)
            .acting_as(&owner)
            .json(draft.clone())
            .await
            .assert_unprocessable()
            .assert_invalid(&["trigger_config"]);
    }
    draft.as_object_mut().unwrap().remove("trigger_config");

    let mut deep = json!(true);
    for _ in 0..8 {
        deep = json!({"child": deep});
    }
    for config in [
        json!({"extra": deep}),
        json!({"extra": vec![0; 256]}),
        json!({"extra": "x".repeat(16 * 1024)}),
    ] {
        app.post(&base).acting_as(&owner)
            .json(json!({"name":"Oversized config", "trigger_type":"issue_created", "trigger_config":config, "rule_tree":rule_tree}))
            .await.assert_unprocessable().assert_invalid(&["trigger_config"]);
        draft["trigger_config"] = config;
        app.post(&preview_url)
            .acting_as(&owner)
            .json(draft.clone())
            .await
            .assert_unprocessable()
            .assert_invalid(&["trigger_config"]);
    }
    draft.as_object_mut().unwrap().remove("trigger_config");

    draft["rule_tree"]["conditions"][0]["value"] = json!("unrelated");
    app.post(&preview_url)
        .acting_as(&owner)
        .json(draft.clone())
        .await
        .assert_ok()
        .assert_json_path("steps.1.status", "not_matched")
        .assert_json_count_at("actions", 0);

    draft["trigger_type"] = json!("field_value_changed");
    draft["trigger_config"] = json!({"fields": vec!["summary"; 64]});
    draft["changed_fields"] = json!("summary");
    app.post(&preview_url)
        .acting_as(&owner)
        .json(draft.clone())
        .await
        .assert_ok()
        .assert_json_path("trigger_matched", true);
    draft.as_object_mut().unwrap().remove("changed_fields");
    draft["trigger_config"] = json!({ "fields": ["status_id"] });
    app.post(&preview_url)
        .acting_as(&owner)
        .json(draft.clone())
        .await
        .assert_unprocessable();
    draft["changed_fields"] = json!("description, summary");
    app.post(&preview_url)
        .acting_as(&owner)
        .json(draft)
        .await
        .assert_ok()
        .assert_json_path("trigger_matched", false)
        .assert_json_count_at("actions", 0);

    app.assert_database_missing("comments", json!({ "issue_id": example.id }))
        .await;
    app.assert_database_missing("automation_rule_runs", json!({ "trigger_issue_id": example.id }))
        .await;
    app.post(&base)
        .acting_as(&owner)
        .json(json!({ "name": "Review outages", "trigger_type": "issue_created", "rule_tree": rule_tree }))
        .await
        .assert_status(201);
    let issue = make_issue(&project, &owner, task.id, None, None, None, "Second outage").await?;
    app.assert_database_has(
        "comments",
        json!({ "issue_id": issue.id, "body_text": format!("Review {}", issue.key) }),
    )
    .await;
    let run = AutomationRuleRun::first_where(AutomationRuleRun::trigger_issue_id.eq(issue.id))
        .await?
        .unwrap();
    assert_eq!(run.status, AutomationRunStatus::Success);
    Ok(())
}

#[laravel::test]
async fn automation_preview_excludes_unreadable_targets_and_checks_rule_scope(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let (org, mut project) = setup_scrum_project(&app, &owner, &member, "PREV", "Preview Org").await?;
    let other_owner = User::factory().create().await?;
    let other_member = User::factory().create().await?;
    let (other_org, other_project) =
        setup_scrum_project(&app, &other_owner, &other_member, "OTHER", "Other Org").await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let other_task = IssueType::first_where(IssueType::organization_id.eq(other_org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let example = make_issue(&project, &owner, task.id, None, None, None, "Visible issue").await?;
    let linked = make_issue(&project, &owner, task.id, None, None, None, "Visible linked issue").await?;
    let mut hidden = make_issue(&project, &owner, task.id, None, None, None, "Restricted issue").await?;
    let foreign = make_issue(
        &other_project,
        &other_owner,
        other_task.id,
        None,
        None,
        None,
        "Other tenant issue",
    )
    .await?;
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted issues"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "No viewers",
        is_default: false,
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    update!(hidden {
        security_level_id: Some(level.id)
    })
    .await?;
    create!(app::models::IssueLink {
        source_issue_id: example.id,
        target_issue_id: hidden.id,
        link_type: app::models::IssueLinkType::Blocks,
        created_by: owner.id,
    })
    .await?;
    create!(app::models::IssueLink {
        source_issue_id: example.id,
        target_issue_id: linked.id,
        link_type: app::models::IssueLinkType::Blocks,
        created_by: owner.id,
    })
    .await?;

    let preview_url = format!("/projects/{}/automation/preview", project.id);
    let mut draft = json!({
        "issue_key": example.key,
        "trigger_type": "issue_created",
        "rule_tree": { "branches": [{ "relation": "linked_issues", "actions": [{ "type": "add_comment" }] }] },
    });
    app.post(&preview_url).json(draft.clone()).await.assert_status(401);
    app.post(&preview_url)
        .acting_as(&member)
        .json(draft.clone())
        .await
        .assert_forbidden();
    app.post(&preview_url)
        .acting_as(&owner)
        .json(draft.clone())
        .await
        .assert_ok()
        .assert_json_path("steps.1.related_count", 1)
        .assert_json_count_at("actions", 1)
        .assert_json_path("actions.0.target_issue_id", linked.id);
    app.post("/admin/automation/preview")
        .acting_as(&owner)
        .json(draft.clone())
        .await
        .assert_ok()
        .assert_json_path("actions.0.target_issue_id", linked.id);

    draft["issue_key"] = json!(hidden.key);
    app.post(&preview_url)
        .acting_as(&owner)
        .json(draft.clone())
        .await
        .assert_not_found();
    draft["issue_key"] = json!(foreign.key);
    app.post(&preview_url)
        .acting_as(&owner)
        .json(draft.clone())
        .await
        .assert_not_found();
    app.post("/admin/automation/preview")
        .acting_as(&owner)
        .json(draft)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test(app = app_with_database_workflows)]
async fn rule_admin_cannot_change_or_reenable_another_actors_rule(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let developer = User::factory().create().await?;
    let (org, project) = setup_scrum_project(&app, &owner, &developer, "RULE", "Rule Owner Org").await?;
    let editor = User::factory().create().await?;
    let mut editor_membership = create!(OrganizationMember {
        organization_id: org.id,
        user_id: editor.id,
        role: OrgRole::Member,
        joined_at: laravel::now()
    })
    .await?;
    for permission in [ProjectPermission::AdministerProjects, ProjectPermission::BrowseProjects] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: project.permission_scheme_id,
            permission,
            grantee_type: GranteeType::User,
            grantee_id: Some(editor.id),
        })
        .await?;
    }
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issue = make_issue(&project, &owner, task.id, None, None, None, "Permission check").await?;
    let rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Owner rule",
        is_enabled: true,
        trigger_type: "issue_created",
        rule_tree: json!({ "actions": [{ "type": "add_comment", "body": "Original" }] }),
        actor_user_id: owner.id,
    })
    .await?;
    let url = format!("/projects/{}/automation/{}", project.id, rule.id);
    let edited_tree = json!({ "actions": [{ "type": "edit_issue", "fields": { "summary": "Changed" } }] });
    app.patch(&url)
        .acting_as(&editor)
        .json(json!({ "rule_tree": edited_tree }))
        .await
        .assert_forbidden();
    app.patch(&url)
        .acting_as(&editor)
        .json(json!({ "is_enabled": false }))
        .await
        .assert_ok();
    app.patch(&url)
        .acting_as(&editor)
        .json(json!({ "is_enabled": true }))
        .await
        .assert_forbidden();
    let current = AutomationRule::find_or_fail(rule.id).await?;
    assert_eq!(current.actor_user_id, owner.id);
    assert_eq!(current.rule_tree, rule.rule_tree);
    assert!(!current.is_enabled);

    app.post(format!("/projects/{}/automation/preview", project.id))
        .acting_as(&editor)
        .json(json!({ "issue_key": issue.key, "trigger_type": "issue_created", "rule_tree": edited_tree }))
        .await
        .assert_ok()
        .assert_json_path("actions.0.blocked", true);
    update!(editor_membership { role: OrgRole::Admin }).await?;
    app.patch(format!("/admin/automation/{}", rule.id))
        .acting_as(&editor)
        .json(json!({ "trigger_config": {}, "is_enabled": true }))
        .await
        .assert_forbidden();
    app.patch(&url)
        .acting_as(&owner)
        .json(json!({ "rule_tree": edited_tree, "is_enabled": true }))
        .await
        .assert_ok();
    let next = make_issue(&project, &owner, task.id, None, None, None, "Owner can change").await?;
    assert_eq!(Issue::find_or_fail(next.id).await?.summary, "Changed");
    Ok(())
}

#[laravel::test(app = app_with_database_workflows)]
async fn automation_audit_applies_current_issue_visibility_to_trigger_and_related_sources(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let (org, mut project) = setup_scrum_project(&app, &owner, &member, "AUD", "Audit Org").await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let visible = make_issue(&project, &owner, task.id, None, None, None, "Visible").await?;
    let mut hidden = make_issue(&project, &owner, task.id, None, None, None, "Hidden").await?;
    create!(app::models::IssueLink {
        source_issue_id: visible.id,
        target_issue_id: hidden.id,
        link_type: app::models::IssueLinkType::Blocks,
        created_by: owner.id,
    })
    .await?;
    let mut rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Audit filtering rule",
        is_enabled: true,
        trigger_type: "issue_created",
        rule_tree: json!({ "conditions": [{ "type": "related_issues", "relation": "linked_issues" }] }),
        actor_user_id: owner.id,
    })
    .await?;
    let related_run = dispatch_single_automation_rule(&rule, Some(visible.id), "issue_created", json!({}), 0).await?;
    let hidden_run = dispatch_single_automation_rule(&rule, Some(hidden.id), "issue_created", json!({}), 0).await?;
    update!(rule { rule_tree: json!({}) }).await?;
    let public_run = dispatch_single_automation_rule(&rule, Some(visible.id), "issue_created", json!({}), 0).await?;
    create!(AutomationRuleRun {
        automation_rule_id: rule.id,
        trigger_issue_id: Some(visible.id),
        status: AutomationRunStatus::Success,
        steps_log: json!([{ "step": "branch_0_linked_issues", "detail": "Resolved 1 related issue" }]),
        started_at: laravel::now(),
    })
    .await?;
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted audit issue"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "No viewers",
        is_default: false
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    update!(hidden {
        security_level_id: Some(level.id)
    })
    .await?;

    for path in [
        format!("/projects/{}/automation/{}/runs", project.id, rule.id),
        format!("/admin/automation/{}/runs", rule.id),
    ] {
        app.get(&path)
            .acting_as(&owner)
            .header("Accept", "application/json")
            .await
            .assert_ok()
            .assert_json_count(1)
            .assert_json_path("0.id", public_run.id);
        let page = app.get(&path).acting_as(&owner).await.assert_ok().assert_inertia();
        page.component("Settings/Automation/AuditLog").has_count("runs", 1);
    }
    app.get(format!("/projects/{}/automation/audit-log", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .assert_json_count_at("runs", 1)
        .assert_json_path("runs.0.id", public_run.id);
    assert_eq!(
        AutomationRuleRun::find_or_fail(hidden_run.id).await?.status,
        AutomationRunStatus::Success
    );
    assert_eq!(
        AutomationRuleRun::find_or_fail(related_run.id).await?.status,
        AutomationRunStatus::Success
    );
    Ok(())
}

#[laravel::test(app = app_with_database_workflows)]
async fn invalid_automation_nodes_and_oversized_rules_fail_safely(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let (org, project) = setup_scrum_project(&app, &owner, &member, "VALID", "Validation Org").await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issue = make_issue(&project, &owner, task.id, None, None, None, "Test validation").await?;
    let url = format!("/projects/{}/automation", project.id);
    let mut deeply_nested = json!({"type": "issue_fields", "field": "summary"});
    for _ in 0..16 {
        deeply_nested = json!({"type": "related_issues", "condition": deeply_nested});
    }
    for tree in [
        json!({"conditions": [{"type": "not_a_condition"}]}),
        json!({"conditions": [{"type": "issue_fields", "field": "summary", "operator": true}]}),
        json!({"conditions": [{"type": "user_condition", "user_field": "unknown"}]}),
        json!({"conditions": [{"type": "related_issues", "match": "none", "cql": []}]}),
        json!({"actions": [{"type": "assign", "mode": "typo"}]}),
        json!({"actions": [{"type": "edit_issue", "fields": {"due_date": "not a date"}}]}),
        json!({"actions": [{"type": "send_webhook"}]}),
        json!({"branches": [{"actions": [{"type": "not_an_action"}]}]}),
        json!({"conditions": [deeply_nested]}),
        json!({"actions": [{"type": "add_comment", "body": "x".repeat(65536)}]}),
        json!({"actions": vec![json!({"type": "add_comment"}); 201]}),
    ] {
        app.post(&url)
            .acting_as(&owner)
            .json(json!({"name": "Invalid", "trigger_type": "issue_created", "rule_tree": tree}))
            .await
            .assert_unprocessable()
            .assert_invalid(&["rule_tree"]);
        app.post(format!("{url}/preview"))
            .acting_as(&owner)
            .json(json!({"issue_key": issue.key, "trigger_type": "issue_created", "rule_tree": tree}))
            .await
            .assert_unprocessable()
            .assert_invalid(&["rule_tree"]);
    }

    let mut rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Legacy rule",
        is_enabled: true,
        trigger_type: "issue_created",
        actor_user_id: owner.id,
        rule_tree: json!({"conditions": [{"type": "unknown"}], "actions": [{"type": "add_comment"}]}),
    })
    .await?;
    let run = dispatch_single_automation_rule(&rule, Some(issue.id), "issue_created", json!({}), 0).await?;
    assert_eq!(run.status, AutomationRunStatus::Failed);
    app.assert_database_missing("comments", json!({ "issue_id": issue.id }))
        .await;

    update!(rule {
        rule_tree: json!({"actions": [{"type": "add_comment"}, {"type": "unknown"}]})
    })
    .await?;
    let run = dispatch_single_automation_rule(&rule, Some(issue.id), "issue_created", json!({}), 0).await?;
    assert_eq!(run.status, AutomationRunStatus::Failed);
    app.assert_database_missing("comments", json!({ "issue_id": issue.id }))
        .await;

    app.post("/admin/apps/install")
        .acting_as(&owner)
        .json(json!({
            "plugin_id":"outbound-webhooks", "ssrf_allowlist":["127.0.0.1"],
        }))
        .await
        .assert_created();
    let blocked_rule = json!({"name":"Blocked direct webhook", "trigger_type":"issue_created", "issue_key": issue.key,
        "rule_tree":{"actions":[{"type":"send_webhook", "url":"http://127.0.0.1/denied"}]}});
    for path in [
        format!("/projects/{}/automation", project.id),
        format!("/projects/{}/automation/preview", project.id),
    ] {
        app.post(path)
            .acting_as(&owner)
            .json(blocked_rule.clone())
            .await
            .assert_unprocessable()
            .assert_invalid(&["rule_tree"]);
    }
    update!(rule {
        rule_tree: json!({"actions": [{"type": "send_webhook", "url": "http://127.0.0.1/denied"}]})
    })
    .await?;
    let run = dispatch_single_automation_rule(&rule, Some(issue.id), "issue_created", json!({}), 0).await?;
    assert_eq!(run.status, AutomationRunStatus::Failed);
    assert_eq!(run.attempts, 1);
    let failed = run
        .steps_log
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["status"] == "failed")
        .unwrap();
    assert_eq!(failed["attempts"], json!(1));

    let unresolvable_url = "https://automation-webhook-fixture.invalid/hook";
    let redirect_url = "https://1.1.1.1/redirect-fixture";
    let http = client::fake()
        .with(unresolvable_url, 200)
        .with(
            redirect_url,
            client::response()
                .status(302)
                .header("location", "https://1.1.1.1/other"),
        )
        .prevent_stray_requests();
    update!(rule {
        rule_tree: json!({"actions":[{"type":"send_webhook", "url":redirect_url}]})
    })
    .await?;
    let run = dispatch_single_automation_rule(&rule, Some(issue.id), "issue_created", json!({}), 0).await?;
    assert_eq!(run.status, AutomationRunStatus::Failed);
    assert_eq!(run.attempts, 1);
    update!(rule {
        rule_tree: json!({"actions":[{"type":"send_webhook", "url":unresolvable_url}]})
    })
    .await?;
    let record = create!(AutomationRuleRun {
        automation_rule_id: rule.id,
        trigger_issue_id: Some(issue.id),
        status: AutomationRunStatus::Queued,
        started_at: laravel::now(),
    })
    .await?;
    let workflow = app
        .workflow(AutomationRunWorkflow {
            rule_id: rule.id,
            run_record_id: record.id,
            trigger_issue_id: Some(issue.id),
            trigger_event: "issue_created".to_owned(),
            trigger_payload: json!({}),
            automation_depth: 0,
            actor_type: "human".to_owned(),
            correlation_id: String::new(),
        })
        .await;
    workflow.assert_retrying("action_0_send_webhook");
    app.travel(2.seconds());
    workflow.advance().await.assert_retrying("action_0_send_webhook");
    app.travel(6.seconds());
    workflow
        .advance()
        .await
        .assert_failed()
        .assert_step_tries("action_0_send_webhook", 3);
    http.assert_sent_count(1)
        .assert_sent(|request| request.url() == redirect_url);
    drop(http);

    let url = "https://1.1.1.1/automation-test";
    let http = client::fake().with(url, 503);
    update!(rule {
        rule_tree: json!({"actions": [{"type": "send_webhook", "url": url}]})
    })
    .await?;
    let record = create!(AutomationRuleRun {
        automation_rule_id: rule.id,
        trigger_issue_id: Some(issue.id),
        status: AutomationRunStatus::Queued,
        started_at: laravel::now(),
    })
    .await?;
    let workflow = app
        .workflow(AutomationRunWorkflow {
            rule_id: rule.id,
            run_record_id: record.id,
            trigger_issue_id: Some(issue.id),
            trigger_event: "issue_created".to_owned(),
            trigger_payload: json!({}),
            automation_depth: 0,
            actor_type: "human".to_owned(),
            correlation_id: String::new(),
        })
        .await;
    workflow.assert_retrying("action_0_send_webhook");
    app.travel(2.seconds());
    workflow.advance().await.assert_retrying("action_0_send_webhook");
    app.travel(6.seconds());
    workflow
        .advance()
        .await
        .assert_failed()
        .assert_step_tries("action_0_send_webhook", 3);
    http.assert_sent_count(3);
    let run = AutomationRuleRun::find_or_fail(record.id).await?;
    assert_eq!(run.attempts, 3);
    assert_eq!(run.steps_log[1]["attempts"], json!(3));

    let pending = create!(AutomationRuleRun {
        automation_rule_id: rule.id,
        trigger_issue_id: Some(issue.id),
        status: AutomationRunStatus::Queued,
        started_at: laravel::now(),
    })
    .await?;
    let workflow = app
        .workflow(AutomationRunWorkflow {
            rule_id: rule.id,
            run_record_id: pending.id,
            trigger_issue_id: Some(issue.id),
            trigger_event: "issue_created".to_owned(),
            trigger_payload: json!({ "project_id": project.id }),
            automation_depth: 0,
            actor_type: "human".to_owned(),
            correlation_id: String::new(),
        })
        .await;
    workflow.assert_retrying("action_0_send_webhook");
    update!(rule {
        trigger_type: "comment_added"
    })
    .await?;
    app.travel(2.seconds());
    workflow
        .advance()
        .await
        .assert_failed()
        .assert_step_tries("action_0_send_webhook", 2);
    http.assert_sent_count(4);
    Ok(())
}

#[laravel::test(app = app_with_database_workflows)]
async fn incoming_webhook_hides_credential_and_does_not_trust_sender_identity(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let admin = User::factory().create().await?;
    let (org, project) = setup_scrum_project(&app, &owner, &admin, "HOOK", "Webhook Audit Org").await?;
    let mut membership = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(admin.id),
    )
    .await?
    .unwrap();
    update!(membership { role: OrgRole::Admin }).await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issue = make_issue(&project, &owner, task.id, None, None, None, "Webhook test").await?;
    let base = format!("/projects/{}/automation", project.id);
    let legacy_token = "jc_legacy_previously_visible_to_non_actors";
    let outbound = "https://example.com/outbound-credential-fixture";
    let mut rule = create!(AutomationRule {
        organization_id: org.id, project_id: Some(project.id), name: "Webhook actor", actor_user_id: owner.id,
        trigger_type: "incoming_webhook", is_enabled: true, webhook_token: Some(legacy_token),
        rule_tree: json!({ "conditions": [{ "type": "user_condition", "user_field": "actor", "check": "is_user", "target_id": admin.id }],
            "actions": [{ "type": "send_webhook", "url": outbound }] }),
    }).await?;
    app.post(format!("/api/v1/automation/webhooks/{legacy_token}"))
        .json(json!({}))
        .await
        .assert_not_found();
    let update = app
        .patch(format!("{base}/{}", rule.id))
        .acting_as(&owner)
        .json(json!({"is_enabled": true}))
        .await;
    let response = update.assert_ok().json();
    let token = response["webhook_token"].as_str().unwrap();
    assert_ne!(token, legacy_token);
    assert_eq!(response["rule_tree"]["actions"][0]["url"], outbound);
    app.get(&base)
        .acting_as(&admin)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .assert_json_missing_path("0.webhook_token")
        .assert_json_missing_path("0.rule_tree");
    app.get(format!("{base}/{}/edit", rule.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .missing("rule.webhook_token")
        .missing("rule.rule_tree");
    app.get(format!("/admin/automation/{}/edit", rule.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("rule.webhook_token", token);
    app.patch(format!("{base}/{}", rule.id))
        .acting_as(&admin)
        .json(json!({"name": "Renamed"}))
        .await
        .assert_ok()
        .assert_json_missing_path("webhook_token")
        .assert_json_missing_path("rule_tree");

    let response = app
        .post(format!("/api/v1/automation/webhooks/{token}"))
        .json(json!({"issue_id": issue.id, "actor_id": admin.id, "actor_type": "sync", "correlation_id": "spoofed"}))
        .await;
    let accepted = response.assert_status(202).json();
    let run = AutomationRuleRun::find_or_fail(accepted["run_id"].as_u64().unwrap()).await?;
    assert_eq!(run.actor_type, app::support::provenance::ActorType::Automation);
    assert_ne!(run.correlation_id.as_deref(), Some("spoofed"));
    assert_eq!(run.steps_log[1]["status"], json!("not_matched"));
    app.get(format!("{base}/{}/runs", rule.id))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .missing("rule.rule_tree");
    create!(AutomationRuleRun {
        automation_rule_id: rule.id,
        trigger_issue_id: Some(issue.id),
        status: AutomationRunStatus::Failed,
        error_message: Some(outbound),
        started_at: laravel::now(),
        steps_log: json!([
            {"step": "trigger", "related_issue_ids": []},
            {"step": "action_0_send_webhook", "action_type": "send_webhook", "status": "failed", "detail": outbound},
        ]),
    })
    .await?;
    let audit = app
        .get(format!("{base}/{}/runs", rule.id))
        .acting_as(&admin)
        .header("Accept", "application/json")
        .await;
    assert!(!audit.assert_ok().json().to_string().contains(outbound));
    update!(rule {
        trigger_config: json!({"extra": "x".repeat(17 * 1024)})
    })
    .await?;
    app.post(format!("/api/v1/automation/webhooks/{token}"))
        .json(json!({"issue_id": issue.id}))
        .await
        .assert_not_found();
    assert_eq!(
        AutomationRuleRun::query()
            .filter(AutomationRuleRun::automation_rule_id.eq(rule.id))
            .get()
            .await?
            .len(),
        2
    );
    app.assert_database_missing("comments", json!({"issue_id": issue.id}))
        .await;
    Ok(())
}

#[laravel::test(app = app_with_database_workflows)]
async fn subtask_batches_are_atomic_budgeted_and_audit_filters_created_issues(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let (org, mut project) = setup_scrum_project(&app, &owner, &member, "SUB", "Subtask Audit Org").await?;
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issue = make_issue(&project, &owner, task.id, None, None, None, "Parent").await?;
    let base = format!("/projects/{}/automation", project.id);
    for (trigger, config) in [
        ("issue_transitioned", json!({"to_status_id": "broken"})),
        ("field_value_changed", json!({"fields": "summary"})),
        ("field_value_changed", json!({"fields": vec!["summary"; 65]})),
    ] {
        app.post(&base)
            .acting_as(&owner)
            .json(json!({"name": "Malformed trigger", "trigger_type": trigger, "trigger_config": config}))
            .await
            .assert_unprocessable()
            .assert_invalid(&["trigger_config"]);
        let rule = create!(AutomationRule {
            organization_id: org.id,
            project_id: Some(project.id),
            name: "Legacy malformed trigger",
            actor_user_id: owner.id,
            trigger_type: trigger,
            trigger_config: config,
            is_enabled: true,
        })
        .await?;
        let started = app::listeners::automation_triggers::trigger_matching_rules(
            org.id,
            Some(project.id),
            trigger,
            Some(issue.id),
            json!({"updated_fields": ["summary"]}),
            0,
            Some(issue.status_id),
        )
        .await?;
        assert_eq!(started, 0);
        app.assert_database_missing("automation_rule_runs", json!({"automation_rule_id": rule.id}))
            .await;
    }
    app.post(&base)
        .acting_as(&owner)
        .json(
            json!({ "name": "Oversized subtask list", "trigger_type": "issue_created",
        "rule_tree": { "actions": [{"type": "create_subtasks", "subtasks": vec![json!({"summary": "Child"}); 21]}] } }),
        )
        .await
        .assert_unprocessable()
        .assert_invalid(&["rule_tree"]);
    let mut rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Subtask batch",
        actor_user_id: owner.id,
        trigger_type: "issue_created",
        is_enabled: true,
        rule_tree: json!({"actions": [{"type": "create_subtasks", "subtasks": [{"summary": "First child"},
            {"summary": "Invalid child", "issue_type_id": u32::MAX}]}]}),
    })
    .await?;
    dispatch_single_automation_rule(&rule, Some(issue.id), "issue_created", json!({}), 0).await?;
    app.assert_database_missing("issues", json!({"parent_id": issue.id}))
        .await;

    let mut inactive = member.clone();
    update!(inactive {
        suspended_at: Some(laravel::now())
    })
    .await?;
    update!(rule {
        rule_tree: json!({"actions": [{"type": "create_subtasks", "subtasks": [{"summary": "First child"},
            {"summary": "Ineligible assignee", "assignee_id": member.id}]}]})
    })
    .await?;
    let rejected = dispatch_single_automation_rule(&rule, Some(issue.id), "issue_created", json!({}), 0).await?;
    assert_eq!(rejected.status, AutomationRunStatus::Failed);
    assert!(!rejected.steps_log.to_string().contains("subtask_step_key"));
    app.assert_database_missing("issues", json!({"parent_id": issue.id}))
        .await;

    update!(project {
        lead_id: Some(member.id),
        default_assignee: app::models::DefaultAssignee::ProjectLead
    })
    .await?;
    update!(rule {
        rule_tree: json!({"actions": [{"type": "create_subtasks", "summary": "Audited child"}]})
    })
    .await?;
    let run = dispatch_single_automation_rule(&rule, Some(issue.id), "issue_created", json!({}), 0).await?;
    let mut child = Issue::first_where(Issue::parent_id.eq(issue.id)).await?.unwrap();
    assert_eq!(child.assignee_id, None);
    assert!(
        run.steps_log
            .as_array()
            .unwrap()
            .iter()
            .any(|step| step["created_issue_ids"] == json!([child.id]))
    );
    let nested = AutomationRuleRun::first_where(
        AutomationRuleRun::automation_rule_id.eq(rule.id) & AutomationRuleRun::trigger_issue_id.eq(child.id),
    )
    .await?
    .unwrap();
    assert_eq!(nested.status, AutomationRunStatus::SkippedCycleGuard);
    assert!(run.correlation_id.is_some());
    assert_eq!(nested.correlation_id, run.correlation_id);
    let audit = app
        .get(format!("{base}/{}/runs", rule.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    let rows = audit.assert_ok().json();
    assert!(rows.as_array().unwrap().iter().any(|row| row["id"] == json!(nested.id)));
    assert!(!rows.to_string().contains(run.correlation_id.as_deref().unwrap()));
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted children"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "No viewers",
        is_default: false
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    update!(child {
        security_level_id: Some(level.id)
    })
    .await?;
    let response = app
        .get(format!("{base}/{}/runs", rule.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    assert!(
        response
            .assert_ok()
            .json()
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["id"] != json!(run.id))
    );
    Ok(())
}

#[laravel::test(app = app_with_database_workflows)]
async fn durable_workflow_database_store_conditions_actions_and_audit_log(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let http = client::fake().with("https://1.1.1.1/services/*", json!({ "ok": true }));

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
                    { "type": "cql", "cql": "priority = High" },
                    { "type": "issue_fields", "field": "summary", "operator": "contains", "value": "Outage" }
                ],
                "branches": [],
                "actions": [
                    { "type": "edit_issue", "fields": { "labels": ["triage", "urgent"] } },
                    { "type": "add_comment", "body": "Auto-triaged {{issue.key}}: {{issue.summary}}" },
                    { "type": "create_subtasks", "subtasks": [{ "summary": "Investigate {{issue.key}}" }] },
                    { "type": "send_email", "to": "reporter", "subject": "Urgent {{issue.key}}", "body": "Created {{issue.key}}" },
                    { "type": "send_webhook", "channel_type": "slack", "url": "https://1.1.1.1/services/123", "message": "Alert {{issue.key}}" }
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
        req.url() == "https://1.1.1.1/services/123" && req.data()["text"].as_str().unwrap_or("").contains(&issue.key)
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
    app.patch(format!("/projects/{}/automation/{}", project.id, rr_rule.id))
        .acting_as(&owner)
        .json(json!({"trigger_config": {"round_robin_cursor": 0}}))
        .await
        .assert_ok()
        .assert_json_missing_path("trigger_config.round_robin_cursor");
    let i2 = make_issue(&project, &owner, task_type.id, None, None, None, "RR 2").await?;
    let i1_refreshed = Issue::find_or_fail(i1.id).await?;
    let i2_refreshed = Issue::find_or_fail(i2.id).await?;
    assert_eq!(i1_refreshed.assignee_id, Some(dev1.id));
    assert_eq!(i2_refreshed.assignee_id, Some(dev2.id));
    let rr_run = AutomationRuleRun::first_where(
        AutomationRuleRun::automation_rule_id.eq(rr_rule.id) & AutomationRuleRun::trigger_issue_id.eq(i1.id),
    )
    .await?
    .unwrap();
    assert_eq!(rr_run.status, AutomationRunStatus::Success);
    assert!(
        rr_run
            .steps_log
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry.get("round_robin_step_key").is_some())
    );
    let audit = app
        .get(format!("/projects/{}/automation/{}/runs", project.id, rr_rule.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await;
    assert!(!audit.assert_ok().json().to_string().contains("round_robin_step_key"));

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

    // 5. Scheduled automation trigger (* * * * * cron + CQL)
    let mut loop_mut = loop_rule;
    update!(loop_mut { is_enabled: false }).await?;

    let sched_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Scheduled Comment",
        description: None,
        is_enabled: true,
        trigger_type: "scheduled",
        trigger_config: json!({ "cron": "* * * * *", "cql": format!("key = {}", i2.key) }),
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
    let oversized_scheduled = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Oversized scheduled CQL",
        actor_user_id: owner.id,
        trigger_type: "scheduled",
        is_enabled: true,
        trigger_config: json!({"cron":"* * * * *", "cql": format!("{}key = {}", " ".repeat(4096), i2.key)}),
        rule_tree: json!({"actions": [{"type":"add_comment"}]}),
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
    app.assert_database_missing(
        "automation_rule_runs",
        json!({"automation_rule_id": oversized_scheduled.id}),
    )
    .await;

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
            "actions": [{ "type": "send_webhook", "channel_type": "discord", "url": "https://1.1.1.1/discord", "message": "Sprint started!" }]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;
    let _http = client::fake().with("https://1.1.1.1/discord", json!({ "ok": true }));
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
