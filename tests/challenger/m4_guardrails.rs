use std::collections::HashSet;

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::issues::move_issue::move_issue;
use app::actions::issues::update::{UpdateIssueParams, update_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::config::services::OAuthConfig;
use app::console::cron_matches_timestamp;
use app::models::{
    AutomationRule, AutomationRuleRun, AutomationRunStatus, Board, DevIntegration, DevProvider, GranteeType, Group,
    ImportJob, Issue, IssueDevLink, IssueType, OrgRole, OrganizationMember, PermissionScheme, PermissionSchemeGrant,
    PersonalApiToken, Project, ProjectPermission, ProjectRole, Status, User, Workflow, WorkflowTransition,
};
use app::services::oauth::{OAuthMode, resolve_mode};
use hmac::{Hmac, KeyInit, Mac};
use laravel::auth::social::Provider;
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::ZonedDateTime;
use laravel::validation::Sometimes;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

fn sign_github(secret: &str, payload: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(payload);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

async fn make_issue(
    project: &Project,
    reporter: &User,
    issue_type_id: u64,
    assignee_id: Option<u64>,
    summary: &str,
) -> laravel::Result<Issue> {
    create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: reporter.clone(),
        issue_type_id,
        status_id: None,
        priority_id: None,
        summary: summary.to_owned(),
        description_json: None,
        assignee_id,
        team_id: None,
        parent_id: None,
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

async fn make_token(user_id: u64, raw: &str, expires_at: Option<laravel::time::Timestamp>) -> laravel::Result<()> {
    create!(PersonalApiToken {
        user_id,
        name: "Challenger Token",
        token_prefix: &raw.chars().take(12).collect::<String>(),
        token_hash: &hex::encode(Sha256::digest(raw.as_bytes())),
        scopes: laravel::db::Json(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at,
    })
    .await?;
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_1a_automation_self_recursion_loops_halt_at_depth_limit(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Recursion Org", None).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "REC", "name": "Recursion Project", "template": "kanban" }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("REC"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    // 1. IssueUpdated (field_value_changed) -> EditIssue -> IssueUpdated self-loop
    let edit_loop_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Edit Loop",
        description: None,
        is_enabled: true,
        trigger_type: "field_value_changed",
        trigger_config: json!({ "fields": ["summary"] }),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [{ "type": "edit_issue", "fields": { "summary": "Mutated {{issue.summary}}" } }]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let issue1 = make_issue(&project, &owner, task_type.id, None, "Seed").await?;
    update_issue(
        issue1,
        &owner,
        UpdateIssueParams {
            summary: Sometimes::Present("Start".to_owned()),
            ..Default::default()
        },
        0,
    )
    .await?;

    let edit_runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.eq(edit_loop_rule.id))
        .order_by(AutomationRuleRun::id.asc())
        .get()
        .await?;
    assert_eq!(edit_runs.len(), 2, "the originating rule must stop on first re-entry");
    assert_eq!(edit_runs[0].status, AutomationRunStatus::Success);
    assert_eq!(edit_runs.last().unwrap().status, AutomationRunStatus::SkippedCycleGuard);

    let mut edit_mut = edit_loop_rule;
    update!(edit_mut { is_enabled: false }).await?;

    // 2. CommentAdded -> AddComment -> CommentAdded self-loop
    let comment_loop_rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Comment Loop",
        description: None,
        is_enabled: true,
        trigger_type: "comment_added",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [{ "type": "add_comment", "body": "Echo reply" }]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let issue2 = make_issue(&project, &owner, task_type.id, None, "Comment Seed").await?;
    app.post(format!("/issues/{}/comments", issue2.id))
        .acting_as(&owner)
        .json(json!({ "body_text": "Initial comment" }))
        .await
        .assert_status(201);

    let comment_runs = AutomationRuleRun::query()
        .filter(AutomationRuleRun::automation_rule_id.eq(comment_loop_rule.id))
        .order_by(AutomationRuleRun::id.asc())
        .get()
        .await?;
    assert!(
        comment_runs
            .iter()
            .any(|r| r.status == AutomationRunStatus::SkippedCycleGuard),
        "comment_added -> add_comment loop must halt with skipped_cycle_guard"
    );
    assert_eq!(comment_runs.len(), 2);
    assert_eq!(comment_runs[0].status, AutomationRunStatus::Success);
    assert_eq!(comment_runs[1].status, AutomationRunStatus::SkippedCycleGuard);

    let mut comment_mut = comment_loop_rule;
    update!(comment_mut { is_enabled: false }).await?;

    // 3. IssueTransitioned ping-pong (To Do <-> In Progress) -> TransitionIssue self-loop
    let todo = Status::first_where(Status::organization_id.eq(org.id) & Status::name.eq("To Do"))
        .await?
        .unwrap();
    let in_prog = Status::first_where(Status::organization_id.eq(org.id) & Status::name.eq("In Progress"))
        .await?
        .unwrap();

    // Ensure workflow allows In Progress -> To Do as well
    if let Some(wf) = Workflow::first_where(Workflow::organization_id.eq(org.id)).await? {
        let has_to_todo = WorkflowTransition::first_where(
            WorkflowTransition::workflow_id.eq(wf.id)
                & WorkflowTransition::from_status_id.eq(Some(in_prog.id))
                & WorkflowTransition::to_status_id.eq(todo.id),
        )
        .await?;
        if has_to_todo.is_none() {
            create!(WorkflowTransition {
                workflow_id: wf.id,
                from_status_id: Some(in_prog.id),
                to_status_id: todo.id,
                name: "Back to To Do",
                description: None,
                transition_fields: json!([]),
                conditions: json!([]),
                validators: json!([]),
                post_functions: json!([]),
            })
            .await?;
        }
    }

    let r_to_todo = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Ping Back To Do",
        description: None,
        is_enabled: true,
        trigger_type: "issue_transitioned",
        trigger_config: json!({ "to_status_id": in_prog.id }),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [{ "type": "transition_issue", "to_status_id": todo.id }]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let r_to_inprog = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Pong To In Progress",
        description: None,
        is_enabled: true,
        trigger_type: "issue_transitioned",
        trigger_config: json!({ "to_status_id": todo.id }),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [{ "type": "transition_issue", "to_status_id": in_prog.id }]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let issue3 = make_issue(&project, &owner, task_type.id, None, "Ping Pong").await?;
    app.post(format!("/issues/{}/transitions", issue3.id))
        .acting_as(&owner)
        .json(json!({ "to_status_id": in_prog.id }))
        .await
        .assert_ok();

    let ping_runs = AutomationRuleRun::query()
        .filter(
            AutomationRuleRun::automation_rule_id.eq(r_to_todo.id)
                | AutomationRuleRun::automation_rule_id.eq(r_to_inprog.id),
        )
        .get()
        .await?;
    assert!(
        ping_runs
            .iter()
            .any(|r| r.status == AutomationRunStatus::SkippedCycleGuard),
        "ping-pong issue_transitioned rules must halt with skipped_cycle_guard"
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_1b_round_robin_empty_group_or_candidates_must_not_fallback(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let restricted_member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Zero Assignable RR Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: restricted_member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Strict Scheme RR",
        description: None,
        is_default: false,
    })
    .await?;
    for perm in [ProjectPermission::BrowseProjects, ProjectPermission::CreateIssues] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission: perm,
            grantee_type: GranteeType::AnyLoggedIn,
            grantee_id: None,
        })
        .await?;
    }

    let project = create!(Project {
        organization_id: org.id,
        key: "ZRR",
        name: "Zero Assignable RR Project",
        template: app::models::ProjectTemplate::Kanban,
        lead_id: None,
        permission_scheme_id: scheme.id,
        issue_counter: 0,
    })
    .await?;

    let empty_group = create!(Group {
        organization_id: org.id,
        name: "Empty Group",
        slug: "empty-group",
        description: None,
        is_system: false,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    // RoundRobin targeting an explicit empty group must NOT fall back to random org members
    let _rr_empty_group = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "RR Empty Group",
        description: None,
        is_enabled: true,
        trigger_type: "issue_created",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [{ "type": "assign", "mode": "round_robin", "group_id": empty_group.id }]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let issue_a = make_issue(&project, &owner, task_type.id, None, "Empty Group Issue").await?;
    let issue_a_after = Issue::find_or_fail(issue_a.id).await?;
    assert_eq!(
        issue_a_after.assignee_id, None,
        "BUG: round_robin with empty group_id fell back to assigning org member {:?}",
        issue_a_after.assignee_id
    );

    let _ = app;
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_1b_balanced_workload_empty_role_must_not_fallback(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let restricted_member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Zero Assignable BW Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: restricted_member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Strict Scheme BW",
        description: None,
        is_default: false,
    })
    .await?;
    for perm in [ProjectPermission::BrowseProjects, ProjectPermission::CreateIssues] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission: perm,
            grantee_type: GranteeType::AnyLoggedIn,
            grantee_id: None,
        })
        .await?;
    }

    let project = create!(Project {
        organization_id: org.id,
        key: "ZBW",
        name: "Zero Assignable BW Project",
        template: app::models::ProjectTemplate::Kanban,
        lead_id: None,
        permission_scheme_id: scheme.id,
        issue_counter: 0,
    })
    .await?;

    let empty_role = create!(ProjectRole {
        organization_id: org.id,
        name: "Empty Role",
        description: None,
        is_system: false,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let _bw_empty_role = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "BW Empty Role",
        description: None,
        is_enabled: true,
        trigger_type: "issue_created",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [{ "type": "assign", "mode": "balanced_workload", "role_id": empty_role.id }]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let issue_b = make_issue(&project, &owner, task_type.id, None, "Empty Role Issue").await?;
    let issue_b_after = Issue::find_or_fail(issue_b.id).await?;
    assert_eq!(
        issue_b_after.assignee_id, None,
        "BUG: balanced_workload with empty role_id fell back to assigning org member {:?}",
        issue_b_after.assignee_id
    );

    let _ = app;
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_1b_unfiltered_round_robin_must_respect_assignable_user_permission(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let restricted_member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Assignable Perm Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: restricted_member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "No Assignable Scheme",
        description: None,
        is_default: false,
    })
    .await?;
    for perm in [ProjectPermission::BrowseProjects, ProjectPermission::CreateIssues] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission: perm,
            grantee_type: GranteeType::AnyLoggedIn,
            grantee_id: None,
        })
        .await?;
    }

    let project = create!(Project {
        organization_id: org.id,
        key: "NAP",
        name: "No Assignable Perm Project",
        template: app::models::ProjectTemplate::Kanban,
        lead_id: None,
        permission_scheme_id: scheme.id,
        issue_counter: 0,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let _rr_unfiltered = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "RR Respects Assignable",
        description: None,
        is_enabled: true,
        trigger_type: "issue_created",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [{ "type": "assign", "mode": "round_robin" }]
        }),
        webhook_token: None,
        actor_user_id: owner.id,
        last_triggered_at: None,
    })
    .await?;

    let i1 = make_issue(&project, &owner, task_type.id, None, "Perm Check 1").await?;
    let i2 = make_issue(&project, &owner, task_type.id, None, "Perm Check 2").await?;
    assert_ne!(
        Issue::find_or_fail(i1.id).await?.assignee_id,
        Some(restricted_member.id),
        "BUG: round_robin assigned user lacking AssignableUser permission"
    );
    assert_ne!(
        Issue::find_or_fail(i2.id).await?.assignee_id,
        Some(restricted_member.id),
        "BUG: round_robin assigned user lacking AssignableUser permission"
    );

    let _ = app;
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_1c_incoming_webhook_invalid_disabled_and_cross_org_token(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let owner_b = User::factory().create().await?;
    let org_a = create_organization_with_defaults(&owner_a, "Hook Org A", None).await?;
    let org_b = create_organization_with_defaults(&owner_b, "Hook Org B", None).await?;

    app.post("/projects")
        .acting_as(&owner_b)
        .json(json!({ "key": "ORGB", "name": "Org B Project", "template": "kanban" }))
        .await
        .assert_redirect();
    let proj_b = Project::first_where(Project::organization_id.eq(org_b.id) & Project::key.eq("ORGB"))
        .await?
        .unwrap();
    let task_b = IssueType::first_where(IssueType::organization_id.eq(org_b.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issue_b = make_issue(&proj_b, &owner_b, task_b.id, None, "Org B Secret Issue").await?;

    // Create incoming webhook rule in Org A
    app.post("/admin/automation")
        .acting_as(&owner_a)
        .json(json!({
            "name": "Org A Incoming Hook",
            "is_enabled": true,
            "trigger_type": "incoming_webhook",
            "trigger_config": {},
            "rule_tree": {
                "conditions": [],
                "branches": [],
                "actions": [{ "type": "edit_issue", "fields": { "summary": "HIJACKED BY ORG A" } }]
            }
        }))
        .await
        .assert_status(201);

    let mut rule_a = AutomationRule::first_where(
        AutomationRule::organization_id.eq(org_a.id) & AutomationRule::name.eq("Org A Incoming Hook"),
    )
    .await?
    .unwrap();
    let token_a = rule_a.webhook_token.clone().unwrap();

    // 1. Unknown token -> 404
    app.post("/api/v1/automation/webhooks/nonexistent-token-xyz")
        .json(json!({ "issue_key": issue_b.key }))
        .await
        .assert_not_found();

    // 2. Org A's token targeting Org B's issue (via query param AND JSON issue_id) -> must NOT modify Org B's issue
    app.post(format!(
        "/api/v1/automation/webhooks/{token_a}?issue_key={}",
        issue_b.key
    ))
    .json(json!({ "issue_id": issue_b.id }))
    .await
    .assert_not_found();

    let issue_b_after = Issue::find_or_fail(issue_b.id).await?;
    assert_eq!(issue_b_after.summary, "Org B Secret Issue");

    // 3. Disabled incoming webhook rule -> 404
    update!(rule_a { is_enabled: false }).await?;
    app.post(format!("/api/v1/automation/webhooks/{token_a}"))
        .json(json!({}))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_1d_scheduled_cron_validation_and_matcher_edges(app: Application) -> laravel::Result<()> {
    let dt: ZonedDateTime = "2026-12-10T14:30:00Z[UTC]".parse().unwrap();
    assert!(cron_matches_timestamp("30 14 10 12 *", &dt));
    assert!(cron_matches_timestamp("*/15 * * * *", &dt));
    assert!(!cron_matches_timestamp("@hourly", &dt));
    assert!(!cron_matches_timestamp("invalid", &dt));
    assert!(!cron_matches_timestamp("* * *", &dt));
    assert!(!cron_matches_timestamp("60 * * * *", &dt));
    assert!(!cron_matches_timestamp("*/0 * * * *", &dt));
    assert!(!cron_matches_timestamp("10-5 * * * *", &dt));

    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Cron Val Org", None).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "CRON", "name": "Cron Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("CRON"))
        .await?
        .unwrap();

    // Probe: creating a scheduled rule with a completely invalid cron expression should be rejected (422)
    let resp = app
        .post(format!("/projects/{}/automation", project.id))
        .acting_as(&owner)
        .json(json!({
            "name": "Bad Cron Rule",
            "trigger_type": "scheduled",
            "trigger_config": { "cron": "not-a-valid-cron" },
            "rule_tree": { "conditions": [], "branches": [], "actions": [] }
        }))
        .await;
    assert_eq!(
        resp.status(),
        422,
        "BUG: invalid cron expression 'not-a-valid-cron' was accepted (HTTP {}) instead of 422",
        resp.status()
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_2_dev_webhook_security_and_cross_org_isolation(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let owner_b = User::factory().create().await?;
    let org_a = create_organization_with_defaults(&owner_a, "DevSec Org A", None).await?;
    let org_b = create_organization_with_defaults(&owner_b, "DevSec Org B", None).await?;

    // Org B projects & moved issue
    app.post("/projects")
        .acting_as(&owner_b)
        .json(json!({ "key": "SECB", "name": "Sec B", "template": "kanban" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner_b)
        .json(json!({ "key": "MOVB", "name": "Moved B", "template": "kanban" }))
        .await
        .assert_redirect();

    let proj_b1 = Project::first_where(Project::organization_id.eq(org_b.id) & Project::key.eq("SECB"))
        .await?
        .unwrap();
    let proj_b2 = Project::first_where(Project::organization_id.eq(org_b.id) & Project::key.eq("MOVB"))
        .await?
        .unwrap();
    let task_b = IssueType::first_where(IssueType::organization_id.eq(org_b.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();

    let org_b_issue = make_issue(&proj_b1, &owner_b, task_b.id, None, "Org B Target").await?;
    let org_b_moved = make_issue(&proj_b1, &owner_b, task_b.id, None, "Org B Moved").await?;
    let old_b_key = org_b_moved.key.clone();
    let org_b_moved_after = move_issue(org_b_moved, proj_b2, None, &owner_b).await?;
    let initial_status_b = org_b_issue.status_id;

    // Org A integrations
    app.post("/admin/integrations")
        .acting_as(&owner_a)
        .json(json!({
            "provider": "github",
            "name": "Org A GitHub",
            "webhook_secret": "gh-sec-a",
            "smart_transitions_enabled": true,
            "is_active": true
        }))
        .await
        .assert_status(201);
    app.post("/admin/integrations")
        .acting_as(&owner_a)
        .json(json!({
            "provider": "gitlab",
            "name": "Org A GitLab",
            "webhook_secret": "gl-sec-a",
            "smart_transitions_enabled": true,
            "is_active": true
        }))
        .await
        .assert_status(201);

    let gh_a = DevIntegration::first_where(
        DevIntegration::organization_id.eq(org_a.id) & DevIntegration::provider.eq(DevProvider::Github),
    )
    .await?
    .unwrap();
    let gl_a = DevIntegration::first_where(
        DevIntegration::organization_id.eq(org_a.id) & DevIntegration::provider.eq(DevProvider::Gitlab),
    )
    .await?
    .unwrap();

    // 1. Missing X-Hub-Signature-256 -> 401
    let body = serde_json::to_vec(&json!({ "ref": "main" })).unwrap();
    app.post(format!("/webhooks/github/{}", gh_a.id))
        .header("X-GitHub-Event", "push")
        .header("Content-Type", "application/json")
        .body(body.clone())
        .await
        .assert_unauthorized();

    // 2. Tampered body with signature of original body -> 401
    let sig_for_orig = sign_github("gh-sec-a", &body);
    let tampered = serde_json::to_vec(&json!({ "ref": "tampered" })).unwrap();
    app.post(format!("/webhooks/github/{}", gh_a.id))
        .header("X-GitHub-Event", "push")
        .header("X-Hub-Signature-256", sig_for_orig)
        .header("Content-Type", "application/json")
        .body(tampered)
        .await
        .assert_unauthorized();

    // 3. GitHub endpoint called with GitLab integration ID -> 404
    app.post(format!("/webhooks/github/{}", gl_a.id))
        .header("X-GitHub-Event", "push")
        .header("X-Hub-Signature-256", sign_github("gl-sec-a", &body))
        .header("Content-Type", "application/json")
        .body(body)
        .await
        .assert_not_found();

    // 4. GitLab missing and wrong X-Gitlab-Token -> 401
    app.post(format!("/webhooks/gitlab/{}", gl_a.id))
        .header("X-Gitlab-Event", "Merge Request Hook")
        .json(json!({}))
        .await
        .assert_unauthorized();
    app.post(format!("/webhooks/gitlab/{}", gl_a.id))
        .header("X-Gitlab-Event", "Merge Request Hook")
        .header("X-Gitlab-Token", "gl-sec-a-wrong")
        .json(json!({}))
        .await
        .assert_unauthorized();

    // 5. Cross-org GitHub PR (merged) referencing Org B's issue key AND Org B's moved old key
    let cross_pr = serde_json::to_vec(&json!({
        "action": "closed",
        "repository": { "full_name": "org-a/repo", "html_url": "https://github.com/org-a/repo" },
        "pull_request": {
            "number": 99,
            "title": format!("Closes {} and {}", org_b_issue.key, old_b_key),
            "body": format!("Fixes {}", org_b_moved_after.key),
            "state": "closed",
            "merged": true,
            "html_url": "https://github.com/org-a/repo/pull/99",
            "head": { "ref": format!("feat/{}", org_b_issue.key) },
            "user": { "login": "attacker" }
        }
    }))
    .unwrap();
    let res: Value = app
        .post(format!("/webhooks/github/{}", gh_a.id))
        .header("X-GitHub-Event", "pull_request")
        .header("X-Hub-Signature-256", sign_github("gh-sec-a", &cross_pr))
        .header("Content-Type", "application/json")
        .body(cross_pr)
        .await
        .assert_ok()
        .json();
    assert_eq!(res["links_upserted"], 0);
    assert_eq!(res["smart_transitions"], 0);
    assert_eq!(res["matched_issue_keys"], json!([]));

    // 6. Cross-org GitLab MR referencing Org B's issue
    let gl_res: Value = app
        .post(format!("/webhooks/gitlab/{}", gl_a.id))
        .header("X-Gitlab-Event", "Merge Request Hook")
        .header("X-Gitlab-Token", "gl-sec-a")
        .json(json!({
            "project": { "path_with_namespace": "org-a/gl" },
            "object_attributes": {
                "iid": 55,
                "title": format!("{} cross-org MR", org_b_issue.key),
                "description": "",
                "state": "merged",
                "source_branch": format!("gl/{}", org_b_issue.key),
                "url": "https://gitlab.com/org-a/gl/-/merge_requests/55"
            }
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(gl_res["links_upserted"], 0);
    assert_eq!(gl_res["smart_transitions"], 0);

    // Confirm ZERO dev links and ZERO transitions on Org B's issues
    let links_b1 = IssueDevLink::query()
        .filter(IssueDevLink::issue_id.eq(org_b_issue.id))
        .count()
        .await?;
    let links_b2 = IssueDevLink::query()
        .filter(IssueDevLink::issue_id.eq(org_b_moved_after.id))
        .count()
        .await?;
    assert_eq!(links_b1, 0);
    assert_eq!(links_b2, 0);
    assert_eq!(Issue::find_or_fail(org_b_issue.id).await?.status_id, initial_status_b);
    assert_eq!(
        Issue::find_or_fail(org_b_moved_after.id).await?.status_id,
        initial_status_b
    );

    Ok(())
}

async fn enable_sync_jira_for_test(owner: &User, org_id: u64) -> laravel::Result<()> {
    let org = org_id as i64;
    for change in [
        json!({"action":"install"}),
        json!({"action":"configure","settings":{"grants":["sync:read"],"config":{"source_verified":true},"secrets":{},"activate_required":false}}),
        json!({"action":"enable"}),
    ] {
        let mut command = laravel::db::query!(
            "SELECT jsonb_build_object('organization_id',{org}::bigint,'project_id',NULL::bigint,
            'app',p.app,'catalog_revision',p.revision,'org_revision',COALESCE(r.revision,0),'revision',COALESCE(r.revision,0))
            FROM app_products p LEFT JOIN app_scopes r ON r.app=p.app AND r.org={org} AND r.scope=0 WHERE p.app='sync-jira'"
        )
        .scalar::<serde_json::Value>()
        .await?
        .or_abort(404)?;
        command["change"] = change;
        Box::pin(app::actions::apps::catalog::tenant(
            owner,
            org_id,
            serde_json::from_value(command).unwrap(),
        ))
        .await?;
    }
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_3a_importer_empty_duplicate_keys_and_cross_org(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let owner_b = User::factory().create().await?;
    let org_a = create_organization_with_defaults(&owner_a, "Import Org A", None).await?;
    let _org_b = create_organization_with_defaults(&owner_b, "Import Org B", None).await?;
    enable_sync_jira_for_test(&owner_a, org_a.id).await?;

    // 1. Empty JSON "{}" completes cleanly with 0 issues
    let empty_resp: Value = app
        .post("/admin/importer")
        .acting_as(&owner_a)
        .json(json!({ "source_type": "jira_json", "payload": "{}" }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(empty_resp["status"], "completed");
    assert_eq!(empty_resp["summary"]["issues_imported"], 0);

    // 2. Empty CSV (headers only) completes cleanly with 0 issues
    let empty_csv_resp: Value = app
        .post("/admin/importer")
        .acting_as(&owner_a)
        .json(json!({ "source_type": "jira_csv", "payload": "Issue key,Summary\n" }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(empty_csv_resp["status"], "completed");

    // 3. Duplicate keys AND duplicate labels in JSON import must not crash
    let dup_payload = json!({
        "projects": [{
            "key": "DUP",
            "name": "Duplicate Test",
            "issues": [
                { "key": "OLD-1", "summary": "First with OLD-1", "labels": ["dup-label", "dup-label"] },
                { "key": "OLD-1", "summary": "Second with OLD-1", "labels": ["dup-label"] }
            ]
        }]
    });
    let dup_resp: Value = app
        .post("/admin/importer")
        .acting_as(&owner_a)
        .json(json!({ "source_type": "jira_json", "payload": dup_payload.to_string() }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(dup_resp["status"], "completed");
    assert_eq!(dup_resp["summary"]["issues_imported"], 2);

    let dup_proj = Project::first_where(Project::organization_id.eq(org_a.id) & Project::key.eq("DUP"))
        .await?
        .unwrap();
    let dup_issues = Issue::query().filter(Issue::project_id.eq(dup_proj.id)).get().await?;
    assert_eq!(dup_issues.len(), 2);
    assert_ne!(dup_issues[0].key, dup_issues[1].key);

    // 4. Cross-org ImportJob access returns 404
    let job_a = ImportJob::query()
        .filter(ImportJob::organization_id.eq(org_a.id))
        .order_by(ImportJob::id.desc())
        .first()
        .await?
        .unwrap();
    app.get(format!("/admin/importer/{}", job_a.id))
        .acting_as(&owner_b)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_3a_importer_malformed_json_must_not_500(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let org_a = create_organization_with_defaults(&owner_a, "Malformed JSON Org", None).await?;
    enable_sync_jira_for_test(&owner_a, org_a.id).await?;

    let malformed_json_resp = app
        .post("/admin/importer")
        .acting_as(&owner_a)
        .json(json!({ "source_type": "jira_json", "payload": "{broken json" }))
        .await;
    assert_ne!(
        malformed_json_resp.status(),
        500,
        "BUG: malformed JSON payload caused HTTP 500 Internal Server Error on /admin/importer"
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_3a_importer_malformed_csv_must_not_500(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let org_a = create_organization_with_defaults(&owner_a, "Malformed CSV Org", None).await?;
    enable_sync_jira_for_test(&owner_a, org_a.id).await?;

    let malformed_csv_resp = app
        .post("/admin/importer")
        .acting_as(&owner_a)
        .json(json!({ "source_type": "jira_csv", "payload": "Summary,Key\n\"unclosed,K-1" }))
        .await;
    assert_ne!(
        malformed_csv_resp.status(),
        500,
        "BUG: malformed CSV payload caused HTTP 500 Internal Server Error on /admin/importer"
    );

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_3b_api_v1_auth_403_404_and_openapi_schema(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let member_a = User::factory().create().await?;
    let owner_b = User::factory().create().await?;
    let suspended_user = User::factory().create().await?;

    let org_a = create_organization_with_defaults(&owner_a, "API Org A", None).await?;
    let _org_b = create_organization_with_defaults(&owner_b, "API Org B", None).await?;
    create!(OrganizationMember {
        organization_id: org_a.id,
        user_id: member_a.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let mut susp_mut = suspended_user.clone();
    update!(susp_mut {
        suspended_at: Some(laravel::now()),
    })
    .await?;

    let tok_a = "jc_challenger_owner_a_token";
    let tok_m = "jc_challenger_member_a_token";
    let tok_b = "jc_challenger_owner_b_token";
    let tok_expired = "jc_challenger_expired_token";
    let tok_suspended = "jc_challenger_suspended_token";

    make_token(owner_a.id, tok_a, None).await?;
    make_token(member_a.id, tok_m, None).await?;
    make_token(owner_b.id, tok_b, None).await?;
    let past = laravel::now()
        .timestamp()
        .checked_sub(laravel::time::Span::new().hours(1))
        .unwrap();
    make_token(owner_a.id, tok_expired, Some(past)).await?;
    make_token(suspended_user.id, tok_suspended, None).await?;

    // 1. 401 enforcement: missing, bogus, expired, suspended
    for path in [
        "/api/v1/me",
        "/api/v1/projects",
        "/api/v1/issues/search",
        "/api/v1/webhooks",
    ] {
        app.get(path).await.assert_unauthorized();
        app.get(path)
            .header("Authorization", "Bearer bogus-token")
            .await
            .assert_unauthorized();
        app.get(path)
            .header("Authorization", format!("Bearer {tok_expired}"))
            .await
            .assert_unauthorized();
        app.get(path)
            .header("Authorization", format!("Bearer {tok_suspended}"))
            .await
            .assert_unauthorized();
    }

    // Create Org A project, issue, board, webhook
    let proj_a: Value = app
        .post("/api/v1/projects")
        .header("Authorization", format!("Bearer {tok_a}"))
        .json(json!({ "key": "APIA", "name": "API A", "template": "scrum" }))
        .await
        .assert_status(201)
        .json();
    let pid_a = proj_a["id"].as_u64().unwrap();
    let board_a = Board::first_where(Board::project_id.eq(pid_a)).await?.unwrap();

    let issue_a: Value = app
        .post("/api/v1/issues")
        .header("Authorization", format!("Bearer {tok_a}"))
        .json(json!({ "project_id": pid_a, "summary": "API A Issue" }))
        .await
        .assert_status(201)
        .json();
    let key_a = issue_a["key"].as_str().unwrap().to_owned();
    let iid_a = issue_a["id"].as_u64().unwrap();

    let wh_a: Value = app
        .post("/api/v1/webhooks")
        .header("Authorization", format!("Bearer {tok_a}"))
        .json(json!({ "name": "WH A", "url": "https://example.test/wh", "secret": "s" }))
        .await
        .assert_status(201)
        .json();
    let wh_id_a = wh_a["id"].as_u64().unwrap();

    // 2. 403 enforcement for Org A member lacking project/org permissions
    app.patch(format!("/api/v1/projects/{pid_a}"))
        .header("Authorization", format!("Bearer {tok_m}"))
        .json(json!({ "name": "Nope" }))
        .await
        .assert_forbidden();
    app.delete(format!("/api/v1/projects/{pid_a}"))
        .header("Authorization", format!("Bearer {tok_m}"))
        .await
        .assert_forbidden();
    app.post("/api/v1/issues")
        .header("Authorization", format!("Bearer {tok_m}"))
        .json(json!({ "project_id": pid_a, "summary": "Blocked" }))
        .await
        .assert_forbidden();
    // An edit must not disclose an issue that the member cannot view.
    assert!(
        !member_a
            .can(app::models::IssuePolicy::view, &Issue::find_or_fail(iid_a).await?)
            .await?
    );
    app.patch(format!("/api/v1/issues/{key_a}"))
        .header("Authorization", format!("Bearer {tok_m}"))
        .json(json!({ "summary": "Blocked Edit" }))
        .await
        .assert_not_found();
    assert_eq!(Issue::find_or_fail(iid_a).await?.summary, "API A Issue");
    app.delete(format!("/api/v1/issues/{key_a}"))
        .header("Authorization", format!("Bearer {tok_m}"))
        .await
        .assert_forbidden();
    app.get("/api/v1/webhooks")
        .header("Authorization", format!("Bearer {tok_m}"))
        .await
        .assert_forbidden();
    app.post("/api/v1/webhooks")
        .header("Authorization", format!("Bearer {tok_m}"))
        .json(json!({ "name": "Blocked", "url": "https://example.test/wh", "secret": "s" }))
        .await
        .assert_forbidden();

    // 3. 404 enforcement for cross-org Owner B
    let auth_b = format!("Bearer {tok_b}");
    app.get(format!("/api/v1/projects/{pid_a}"))
        .header("Authorization", &auth_b)
        .await
        .assert_not_found();
    app.patch(format!("/api/v1/projects/{pid_a}"))
        .header("Authorization", &auth_b)
        .json(json!({ "name": "X" }))
        .await
        .assert_not_found();
    app.delete(format!("/api/v1/projects/{pid_a}"))
        .header("Authorization", &auth_b)
        .await
        .assert_not_found();
    app.post("/api/v1/issues")
        .header("Authorization", &auth_b)
        .json(json!({ "project_id": pid_a, "summary": "Cross org" }))
        .await
        .assert_not_found();
    app.get(format!("/api/v1/issues/{key_a}"))
        .header("Authorization", &auth_b)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/issues/{iid_a}"))
        .header("Authorization", &auth_b)
        .await
        .assert_not_found();
    app.patch(format!("/api/v1/issues/{key_a}"))
        .header("Authorization", &auth_b)
        .json(json!({ "summary": "Hijack" }))
        .await
        .assert_not_found();
    app.delete(format!("/api/v1/issues/{key_a}"))
        .header("Authorization", &auth_b)
        .await
        .assert_not_found();
    app.post(format!("/api/v1/issues/{key_a}/transitions"))
        .header("Authorization", &auth_b)
        .json(json!({ "status_name": "In Progress" }))
        .await
        .assert_not_found();
    app.get(format!("/api/v1/issues/{key_a}/comments"))
        .header("Authorization", &auth_b)
        .await
        .assert_not_found();
    app.post(format!("/api/v1/issues/{key_a}/comments"))
        .header("Authorization", &auth_b)
        .json(json!({ "body": "Cross org" }))
        .await
        .assert_not_found();
    app.get(format!("/api/v1/issues/{key_a}/worklogs"))
        .header("Authorization", &auth_b)
        .await
        .assert_not_found();
    app.post(format!("/api/v1/issues/{key_a}/worklogs"))
        .header("Authorization", &auth_b)
        .json(json!({ "time_spent_minutes": 10 }))
        .await
        .assert_not_found();
    app.get(format!("/api/v1/projects/{pid_a}/sprints"))
        .header("Authorization", &auth_b)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/boards/{}", board_a.id))
        .header("Authorization", &auth_b)
        .await
        .assert_not_found();
    app.delete(format!("/api/v1/webhooks/{wh_id_a}"))
        .header("Authorization", &auth_b)
        .await
        .assert_not_found();

    // Nonexistent issue key -> 404
    app.get("/api/v1/issues/DOESNOTEXIST-999")
        .header("Authorization", format!("Bearer {tok_a}"))
        .await
        .assert_not_found();

    // 4. OpenAPI 3.1.0 schema validation
    let spec: Value = app.get("/api/v1/openapi.json").await.assert_ok().json();
    assert_eq!(spec["openapi"], "3.1.0");
    assert!(spec["info"]["title"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(spec["info"]["version"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(spec["components"]["securitySchemes"]["bearerAuth"]["type"], "http");
    assert_eq!(spec["components"]["securitySchemes"]["bearerAuth"]["scheme"], "bearer");

    let schemas = spec["components"]["schemas"].as_object().unwrap();
    for required_schema in ["Error", "Project", "Issue", "Webhook"] {
        assert!(
            schemas.contains_key(required_schema),
            "missing schema {required_schema}"
        );
    }

    let paths = spec["paths"].as_object().unwrap();
    let expected_ops: &[(&str, &[&str])] = &[
        ("/me", &["get"]),
        ("/projects", &["get", "post"]),
        ("/projects/{project}", &["get", "patch", "delete"]),
        ("/issues/search", &["get"]),
        ("/issues", &["post"]),
        ("/issues/{key}", &["get", "patch", "delete"]),
        ("/issues/{key}/transitions", &["post"]),
        ("/issues/{key}/comments", &["get", "post"]),
        ("/issues/{key}/worklogs", &["get", "post"]),
        ("/projects/{project}/sprints", &["get", "post"]),
        ("/boards/{board}", &["get"]),
        ("/filters", &["get", "post"]),
        ("/dashboards", &["get", "post"]),
        ("/webhooks", &["get", "post"]),
        ("/webhooks/{webhook}", &["delete"]),
        ("/automation/webhooks/{token}", &["post"]),
    ];

    for (path, methods) in expected_ops {
        let item = paths
            .get(*path)
            .unwrap_or_else(|| panic!("OpenAPI missing path {path}"))
            .as_object()
            .unwrap();
        let expected_params: HashSet<&str> = path
            .split('/')
            .filter_map(|seg| seg.strip_prefix('{')?.strip_suffix('}'))
            .collect();

        for method in *methods {
            let op = item
                .get(*method)
                .unwrap_or_else(|| panic!("OpenAPI missing {method} on {path}"))
                .as_object()
                .unwrap();
            assert!(op.get("responses").and_then(Value::as_object).is_some());
            if !expected_params.is_empty() {
                let declared: HashSet<&str> = op
                    .get("parameters")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter(|p| p.get("in").and_then(Value::as_str) == Some("path"))
                            .filter_map(|p| p.get("name").and_then(Value::as_str))
                            .collect()
                    })
                    .unwrap_or_default();
                for param in &expected_params {
                    assert!(
                        declared.contains(param),
                        "OpenAPI {method} {path} missing path parameter '{param}'"
                    );
                }
            }
        }
    }

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_4_unconfigured_oauth_providers_are_disabled_without_stub(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();

    // Default OAuthConfig with empty credentials resolves to Disabled for all 3 providers
    let cfg = OAuthConfig {
        mode: "auto".to_owned(),
        google_client_id: None,
        google_client_secret: None,
        google_redirect_uri: None,
        github_client_id: None,
        github_client_secret: None,
        github_redirect_uri: None,
        microsoft_client_id: None,
        microsoft_client_secret: None,
        microsoft_tenant: "common".to_owned(),
        microsoft_redirect_uri: None,
    };
    assert_eq!(resolve_mode(&Provider::GOOGLE, &cfg), OAuthMode::Disabled);
    assert_eq!(resolve_mode(&Provider::GITHUB, &cfg), OAuthMode::Disabled);
    assert_eq!(resolve_mode(&Provider::MICROSOFT, &cfg), OAuthMode::Disabled);

    // Unconfigured providers return 404 on redirect and stub endpoints do not exist
    for provider in ["google", "github", "microsoft"] {
        app.get(format!("/auth/{provider}/redirect")).await.assert_not_found();
        app.get(format!("/auth/{provider}/stub?state=test"))
            .await
            .assert_not_found();
    }

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_5_ssrf_rejection_on_admin_and_api_webhooks(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let _org = create_organization_with_defaults(&owner, "SSRF Guard Org", None).await?;

    let tok = "jc_ssrf_test_token_123456";
    make_token(owner.id, tok, None).await?;

    for bad_url in [
        "http://127.0.0.1:8080/hook",
        "http://169.254.169.254/latest/meta-data/",
        "http://10.0.0.1/internal",
        "http://[::1]:8000/hook",
        "http://localhost/hook",
        "http://postgres:5432/",
        "http://redis:6379/",
    ] {
        app.post("/admin/webhooks")
            .acting_as(&owner)
            .json(json!({
                "name": "SSRF Probe",
                "url": bad_url,
                "secret": "sec",
                "events": ["issue.created"]
            }))
            .await
            .assert_status(422);
    }

    // Valid external webhook succeeds, then PATCHing it to an SSRF URL is rejected (422)
    let created: Value = app
        .post("/admin/webhooks")
        .acting_as(&owner)
        .json(json!({
            "name": "Valid Hook",
            "url": "https://hooks.example.com/events",
            "secret": "sec",
            "events": ["issue.created"]
        }))
        .await
        .assert_status(201)
        .json();
    let hook_id = created["id"].as_u64().unwrap();

    app.patch(format!("/admin/webhooks/{hook_id}"))
        .acting_as(&owner)
        .json(json!({ "url": "http://169.254.169.254/latest/meta-data/" }))
        .await
        .assert_status(422);

    // /api/v1/webhooks also rejects SSRF URLs
    app.post("/api/v1/webhooks")
        .header("Authorization", format!("Bearer {tok}"))
        .json(json!({
            "name": "API SSRF",
            "url": "http://127.0.0.1/hook",
            "secret": "sec"
        }))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn probe_6_smart_transition_non_escalation(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Smart Esc Org", None).await?;
    let _other_org = create_organization_with_defaults(&outsider, "Outsider Org", None).await?;

    for u in [&viewer, &dev] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    // Custom PermissionScheme: BrowseProjects for AnyLoggedIn, TransitionIssues ONLY for Developers role
    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Smart Transition Strict",
        description: None,
        is_default: false,
    })
    .await?;
    create!(PermissionSchemeGrant {
        permission_scheme_id: scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::AnyLoggedIn,
        grantee_id: None,
    })
    .await?;
    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(PermissionSchemeGrant {
        permission_scheme_id: scheme.id,
        permission: ProjectPermission::TransitionIssues,
        grantee_type: GranteeType::ProjectRole,
        grantee_id: Some(devs_role.id),
    })
    .await?;

    let project = create!(Project {
        organization_id: org.id,
        key: "ESC",
        name: "Escalation Guard",
        template: app::models::ProjectTemplate::Kanban,
        lead_id: None,
        permission_scheme_id: scheme.id,
        issue_counter: 0,
    })
    .await?;

    create!(app::models::ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: app::models::SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::name.eq("Task"))
        .await?
        .unwrap();
    let issue = make_issue(&project, &owner, task_type.id, None, "Smart Auth Check").await?;
    let initial_status_id = issue.status_id;

    app.post("/admin/integrations")
        .acting_as(&owner)
        .json(json!({
            "provider": "github",
            "name": "Esc GitHub",
            "webhook_secret": "esc-sec",
            "smart_transitions_enabled": true,
            "is_active": true
        }))
        .await
        .assert_status(201);
    let gh = DevIntegration::first_where(
        DevIntegration::organization_id.eq(org.id) & DevIntegration::provider.eq(DevProvider::Github),
    )
    .await?
    .unwrap();

    // 1. Commit authored by `viewer` (lacks TransitionIssues) -> link created, ZERO smart transitions (no escalation!)
    let viewer_push = serde_json::to_vec(&json!({
        "ref": "refs/heads/main",
        "repository": { "full_name": "esc/repo", "html_url": "https://github.com/esc/repo" },
        "commits": [{
            "id": "deadbeef1111",
            "message": format!("Fixes {} #done", issue.key),
            "url": "https://github.com/esc/repo/commit/deadbeef1111",
            "author": { "name": "Viewer", "email": viewer.email }
        }]
    }))
    .unwrap();
    let viewer_res: Value = app
        .post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "push")
        .header("X-Hub-Signature-256", sign_github("esc-sec", &viewer_push))
        .header("Content-Type", "application/json")
        .body(viewer_push)
        .await
        .assert_ok()
        .json();
    assert_eq!(viewer_res["smart_transitions"], 0);
    assert_eq!(Issue::find_or_fail(issue.id).await?.status_id, initial_status_id);

    // 2. Commit authored by `outsider` (user in another org) -> ZERO smart transitions
    let outsider_push = serde_json::to_vec(&json!({
        "ref": "refs/heads/main",
        "repository": { "full_name": "esc/repo", "html_url": "https://github.com/esc/repo" },
        "commits": [{
            "id": "deadbeef2222",
            "message": format!("Closes {} #done", issue.key),
            "url": "https://github.com/esc/repo/commit/deadbeef2222",
            "author": { "name": "Outsider", "email": outsider.email }
        }]
    }))
    .unwrap();
    let outsider_res: Value = app
        .post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "push")
        .header("X-Hub-Signature-256", sign_github("esc-sec", &outsider_push))
        .header("Content-Type", "application/json")
        .body(outsider_push)
        .await
        .assert_ok()
        .json();
    assert_eq!(outsider_res["smart_transitions"], 0);
    assert_eq!(Issue::find_or_fail(issue.id).await?.status_id, initial_status_id);

    // 3. Commit authored by `dev` (has TransitionIssues) -> smart transition succeeds!
    let dev_push = serde_json::to_vec(&json!({
        "ref": "refs/heads/main",
        "repository": { "full_name": "esc/repo", "html_url": "https://github.com/esc/repo" },
        "commits": [{
            "id": "deadbeef3333",
            "message": format!("Fixes {} #done", issue.key),
            "url": "https://github.com/esc/repo/commit/deadbeef3333",
            "author": { "name": "Dev", "email": dev.email }
        }]
    }))
    .unwrap();
    let dev_res: Value = app
        .post(format!("/webhooks/github/{}", gh.id))
        .header("X-GitHub-Event", "push")
        .header("X-Hub-Signature-256", sign_github("esc-sec", &dev_push))
        .header("Content-Type", "application/json")
        .body(dev_push)
        .await
        .assert_ok()
        .json();
    assert_eq!(dev_res["smart_transitions"], 1);
    assert_ne!(Issue::find_or_fail(issue.id).await?.status_id, initial_status_id);

    Ok(())
}
