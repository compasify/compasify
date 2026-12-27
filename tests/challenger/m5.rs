use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::from_template::{CreateProjectFromTemplateParams, create_project_from_template};
use app::models::{
    AutomationRule, Board, BoardColumn, CustomField, CustomFieldContext, CustomFieldType, DefaultAssignee, Issue,
    IssueType, OrgRole, OrganizationMember, OrganizationProjectTemplate, Priority, Project, ProjectAccessLevel, Status,
    User, WorkflowSchemeEntry, WorkflowStatus, WorkflowTransition,
};
use app::services::custom_fields::CustomFieldService;
use app::support::project_blueprints;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use std::collections::HashSet;

#[laravel::test]
async fn all_13_blueprints_consistent_and_compatible_with_m2_m3_m4(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Challenger M5 Org", None).await?;

    let blueprints = project_blueprints::all_builtin_blueprints();
    assert_eq!(blueprints.len(), 46);

    let statuses = Status::query().filter(Status::organization_id.eq(org.id)).get().await?;
    let _ = statuses;

    for (idx, bp) in blueprints.iter().enumerate() {
        let key = format!("CM{}", idx + 1);
        let project = create_project_from_template(CreateProjectFromTemplateParams {
            organization: &org,
            creator: &owner,
            key: &key,
            name: &bp.display_name,
            description: Some(&bp.display_description),
            blueprint_key: &bp.key,
            template_override: None,
            access_level: ProjectAccessLevel::Open,
            lead_id: Some(owner.id),
            default_assignee: DefaultAssignee::Unassigned,
            avatar_color: None,
            permission_scheme_id: None,
            category_id: None,
            notification_scheme_id: None,
            seed_sample_data: true,
        })
        .await?;

        // Check workflow statuses vs board columns: no orphaned statuses and no dangling column status_ids
        let scheme_id = project.workflow_scheme_id.expect("workflow_scheme_id");
        let entry = WorkflowSchemeEntry::first_where(WorkflowSchemeEntry::workflow_scheme_id.eq(scheme_id))
            .await?
            .expect("workflow scheme entry");
        let wf_statuses = WorkflowStatus::query()
            .filter(WorkflowStatus::workflow_id.eq(entry.workflow_id))
            .get()
            .await?;
        let wf_status_ids: HashSet<u64> = wf_statuses.iter().map(|ws| ws.status_id).collect();
        assert!(
            wf_statuses.iter().any(|ws| ws.is_initial),
            "Blueprint {} has no initial workflow status",
            bp.key
        );

        let board = Board::first_where(Board::project_id.eq(project.id))
            .await?
            .expect("board");
        let cols = BoardColumn::query()
            .filter(BoardColumn::board_id.eq(board.id))
            .get()
            .await?;
        let mut col_status_ids = HashSet::new();
        for col in &cols {
            let ids: Vec<u64> = col
                .status_ids
                .as_array()
                .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
                .unwrap_or_default();
            assert!(!ids.is_empty(), "Column {} in {} has no statuses", col.name, bp.key);
            for sid in ids {
                assert!(
                    wf_status_ids.contains(&sid),
                    "Column {} in {} references status_id {} not in workflow",
                    col.name,
                    bp.key,
                    sid
                );
                col_status_ids.insert(sid);
            }
        }
        assert_eq!(
            wf_status_ids, col_status_ids,
            "Orphaned or unmapped status between workflow and board columns in {}",
            bp.key
        );

        // M2/M3 endpoints render cleanly
        let board_page = app
            .get(format!("/projects/{}/board", project.id))
            .acting_as(&owner)
            .await;
        // Projects made only for documents or designs open those instead of a board.
        match bp.key.as_str() {
            "documents" => board_page.assert_redirect_to(format!("/projects/{}/docs", project.id)),
            "designs" => board_page.assert_redirect_to(format!("/projects/{}/designs", project.id)),
            _ => board_page.assert_ok(),
        };
        app.get(format!("/projects/{}/issues", project.id))
            .acting_as(&owner)
            .await
            .assert_ok();
        if bp.base_template == app::models::ProjectTemplate::Scrum {
            app.get(format!("/projects/{}/backlog", project.id))
                .acting_as(&owner)
                .await
                .assert_ok();
        }
        for rtype in ["burndown", "velocity", "cfd", "control", "created-vs-resolved"] {
            app.get(format!("/projects/{}/reports/{rtype}", project.id))
                .acting_as(&owner)
                .await
                .assert_ok();
        }

        // Create a new issue via HTTP on each blueprint project and verify initial status is on the board
        let first_type_slug = &bp.issue_types.iter().find(|t| !t.is_subtask).unwrap().slug;
        let issue_type =
            IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq(first_type_slug))
                .await?
                .expect("issue type exists");
        app.post(format!("/projects/{}/issues", project.id))
            .acting_as(&owner)
            .json(json!({
                "issue_type_id": issue_type.id,
                "summary": format!("Probe issue for {}", bp.key),
            }))
            .await
            .assert_status(201);

        let created_issue = Issue::query()
            .filter(Issue::project_id.eq(project.id))
            .order_by(Issue::id.desc())
            .first()
            .await?
            .expect("created probe issue");
        assert!(
            col_status_ids.contains(&created_issue.status_id),
            "Created issue initial status {} is not on board for {}",
            created_issue.status_id,
            bp.key
        );
    }

    // Also test bug_tracking Critical -> High priority automation end-to-end
    let bug_proj = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("CM3"))
        .await?
        .unwrap();
    let bug_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("bug"))
        .await?
        .unwrap();
    let low_prio = Priority::first_where(Priority::organization_id.eq(org.id) & Priority::slug.eq("low"))
        .await?
        .unwrap();
    let high_prio = Priority::first_where(Priority::organization_id.eq(org.id) & Priority::slug.eq("high"))
        .await?
        .unwrap();
    let sev_cf =
        CustomField::first_where(CustomField::organization_id.eq(org.id) & CustomField::field_key.eq("severity"))
            .await?
            .unwrap();

    app.post(format!("/projects/{}/issues", bug_proj.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": bug_type.id,
            "priority_id": low_prio.id,
            "summary": "Critical crash on login",
            "custom_fields": { format!("cf_{}", sev_cf.id): "Critical" }
        }))
        .await
        .assert_status(201);

    let crit_bug = Issue::query()
        .filter(Issue::project_id.eq(bug_proj.id) & Issue::summary.eq("Critical crash on login"))
        .first()
        .await?
        .unwrap();
    assert_eq!(
        crit_bug.priority_id, high_prio.id,
        "bug_tracking automation rule should elevate Critical bug priority to High"
    );

    Ok(())
}

#[laravel::test]
async fn setup_guards_and_empty_slug_edge_cases(app: Application) -> laravel::Result<()> {
    // Seed an existing user with setup_in_progress = true
    app.post("/setup/admin")
        .json(json!({
            "name": "Owner User",
            "email": "owner-guard@example.com",
            "password": "password123",
            "password_confirmation": "password123",
            "locale": "en",
            "theme": "light"
        }))
        .await
        .assert_redirect_to("/setup?step=2");

    let owner = User::first_where(User::email.eq("owner-guard@example.com"))
        .await?
        .unwrap();
    let org_id = owner.active_organization_id.unwrap();

    // Create a second user who is an OrgRole::Admin (non-owner) in the same org
    let non_owner_admin = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: org_id,
        user_id: non_owner_admin.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    let mut non_owner_admin = non_owner_admin;
    update!(non_owner_admin {
        active_organization_id: Some(org_id),
    })
    .await?;

    // Non-owner user visiting GET /setup while setup_in_progress = true must be redirected to /your-work
    app.get("/setup")
        .acting_as(&non_owner_admin)
        .await
        .assert_redirect_to("/your-work");

    // Guest visiting GET /setup when users exist must be redirected to /login
    app.get("/setup").await.assert_redirect_to("/login");

    // Step 2: What happens if Setup/Wizard sends slug: "" (empty string)?
    app.post("/setup/organization")
        .acting_as(&owner)
        .form([("name", "Acme Clear Slug"), ("slug", "")])
        .await
        .assert_redirect_to("/setup?step=3");

    // Finish setup
    app.post("/setup/invite")
        .acting_as(&owner)
        .json(json!({ "emails": [], "create_invite_link": false, "finish": true }))
        .await
        .assert_redirect_to("/your-work");

    // Once setup_in_progress is false, GET /setup redirects owner to /your-work
    app.get("/setup")
        .acting_as(&owner)
        .await
        .assert_redirect_to("/your-work");

    // POST /setup/admin after user exists -> 403
    app.post("/setup/admin")
        .json(json!({
            "name": "Late Admin",
            "email": "late-admin@example.com",
            "password": "password123",
            "password_confirmation": "password123"
        }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn save_project_template_preserves_customized_workflow_transitions(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Custom Workflow Fidelity Org", None).await?;

    let p1 = create_project_from_template(CreateProjectFromTemplateParams {
        organization: &org,
        creator: &owner,
        key: "WF1",
        name: "Source Workflow Project",
        description: None,
        blueprint_key: "bug_tracking",
        template_override: None,
        access_level: ProjectAccessLevel::Open,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
        seed_sample_data: false,
    })
    .await?;

    let scheme_id = p1.workflow_scheme_id.unwrap();
    let entry = WorkflowSchemeEntry::first_where(WorkflowSchemeEntry::workflow_scheme_id.eq(scheme_id))
        .await?
        .unwrap();
    let closed_status = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("closed"))
        .await?
        .unwrap();
    let mut close_tr = WorkflowTransition::first_where(
        WorkflowTransition::workflow_id.eq(entry.workflow_id) & WorkflowTransition::to_status_id.eq(closed_status.id),
    )
    .await?
    .unwrap();
    update!(close_tr {
        description: Some("Require comment and assignee before closing"),
        conditions: json!([{ "type": "only_assignee" }]),
        validators: json!([{ "type": "require_comment" }]),
        transition_fields: json!([{ "field": "resolution_id", "required": true }]),
    })
    .await?;

    let save_res = app
        .post(format!("/projects/{}/templates", p1.id))
        .acting_as(&owner)
        .json(json!({
            "name": "Customized Bug Flow",
            "description": "Includes custom transition rules",
            "category": "software"
        }))
        .await;
    save_res.assert_status(201);
    let tpl_id = save_res.json()["custom_template_id"].as_u64().unwrap();

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": "WF2",
            "name": "Cloned Workflow Project",
            "template": "kanban",
            "blueprint_key": format!("custom:{tpl_id}"),
            "access_level": "open"
        }))
        .await
        .assert_redirect();

    let p2 = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("WF2"))
        .await?
        .unwrap();

    let p2_scheme_id = p2.workflow_scheme_id.unwrap();
    let p2_entry = WorkflowSchemeEntry::first_where(WorkflowSchemeEntry::workflow_scheme_id.eq(p2_scheme_id))
        .await?
        .unwrap();
    let p2_close_tr = WorkflowTransition::first_where(
        WorkflowTransition::workflow_id.eq(p2_entry.workflow_id)
            & WorkflowTransition::to_status_id.eq(closed_status.id),
    )
    .await?
    .unwrap();
    assert_eq!(
        p2_close_tr.conditions,
        json!([{ "type": "only_assignee" }]),
        "Customized workflow transition conditions should be preserved when saving & cloning custom template"
    );
    assert_eq!(
        p2_close_tr.validators,
        json!([{ "type": "require_comment" }]),
        "Customized workflow transition validators should be preserved"
    );
    assert_eq!(
        p2_close_tr.transition_fields,
        json!([{ "field": "resolution_id", "required": true }]),
        "Customized workflow transition_fields should be preserved"
    );
    assert_eq!(
        p2_close_tr.description.as_deref(),
        Some("Require comment and assignee before closing"),
        "Customized workflow transition description should be preserved"
    );

    Ok(())
}

#[laravel::test]
async fn save_project_template_preserves_global_custom_field_automation(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Custom Template CF Org", None).await?;

    // Pre-existing global CustomField (project_ids: None) in the org
    let global_severity = create!(CustomField {
        organization_id: org.id,
        name: "Severity",
        field_key: "severity",
        field_type: CustomFieldType::SingleSelect,
        options: json!(["Critical", "Major", "Minor"]),
    })
    .await?;
    create!(CustomFieldContext {
        custom_field_id: global_severity.id,
        project_ids: None,
        issue_type_ids: None,
        default_value: None,
        is_required: false,
    })
    .await?;

    // Create Project 1 from bug_tracking (which uses the existing global `severity` field in its automation rule)
    let p1 = create_project_from_template(CreateProjectFromTemplateParams {
        organization: &org,
        creator: &owner,
        key: "SRC1",
        name: "Source Global CF Project",
        description: None,
        blueprint_key: "bug_tracking",
        template_override: None,
        access_level: ProjectAccessLevel::Open,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
        seed_sample_data: false,
    })
    .await?;

    let outbound_tree = json!({"branches": [{"relation": "parent", "actions": [
        {"type": "send_webhook", "url": "https://example.com/template-credential-fixture"}
    ]}]});
    create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(p1.id),
        name: "Outbound rule",
        actor_user_id: owner.id,
        is_enabled: false,
        trigger_type: "issue_created",
        rule_tree: outbound_tree.clone(),
    })
    .await?;

    // Save Project 1 as an Organization Template
    let save_res = app
        .post(format!("/projects/{}/templates", p1.id))
        .acting_as(&owner)
        .json(json!({
            "name": "Global CF Bug Flow",
            "description": "References global severity field in automation",
            "category": "software"
        }))
        .await;
    save_res.assert_status(201);
    let tpl_id = save_res.json()["custom_template_id"].as_u64().unwrap();
    let mut template = OrganizationProjectTemplate::find_or_fail(tpl_id).await?;
    let mut blueprint = template.blueprint_json.clone();
    assert!(!blueprint.to_string().contains("template-credential-fixture"));
    // Simulate a template persisted before outbound rules were excluded.
    blueprint["automation_presets"].as_array_mut().unwrap().push(json!({
        "name": "Legacy outbound", "description": "", "trigger_type": "issue_created",
        "trigger_config": {}, "rule_tree": outbound_tree, "is_enabled": true,
    }));
    update!(template {
        blueprint_json: blueprint
    })
    .await?;

    // Create Project 2 from custom:{tpl_id}
    let adopter = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: adopter.id,
        role: OrgRole::Admin,
        joined_at: laravel::now()
    })
    .await?;
    app.post("/projects")
        .acting_as(&adopter)
        .json(json!({
            "key": "DST2",
            "name": "Cloned Project 2",
            "template": "kanban",
            "blueprint_key": format!("custom:{tpl_id}"),
            "access_level": "open"
        }))
        .await
        .assert_redirect();

    let p2 = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DST2"))
        .await?
        .unwrap();

    // Project 2's AutomationRule must have resolved field_key -> cf_{id} (not left as unresolved field_key!)
    let p2_rules = AutomationRule::query()
        .filter(AutomationRule::project_id.eq(p2.id))
        .get()
        .await?;
    assert_eq!(p2_rules.len(), 1);
    assert!(!p2_rules[0].is_enabled);
    assert_eq!(p2_rules[0].actor_user_id, adopter.id);
    let rule_str = serde_json::to_string(&p2_rules[0].rule_tree).unwrap();
    assert!(
        !rule_str.contains("field_key"),
        "Project 2 automation rule still contains unresolved 'field_key': {rule_str}"
    );

    // Verify Project 2's custom field & automation rule actually works end-to-end
    let bug_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("bug"))
        .await?
        .unwrap();
    let p2_fields = CustomFieldService::applicable_fields(org.id, p2.id, bug_type.id).await?;
    assert!(p2_fields.iter().any(|f| f.field_key == "severity"));

    let low_prio = Priority::first_where(Priority::organization_id.eq(org.id) & Priority::slug.eq("low"))
        .await?
        .unwrap();
    let high_prio = Priority::first_where(Priority::organization_id.eq(org.id) & Priority::slug.eq("high"))
        .await?
        .unwrap();

    app.post(format!("/projects/{}/issues", p2.id))
        .acting_as(&owner)
        .json(
            json!({ "issue_type_id": bug_type.id, "priority_id": low_prio.id, "summary": "Before opt-in",
            "custom_fields": { format!("cf_{}", global_severity.id): "Critical" } }),
        )
        .await
        .assert_status(201);
    app.assert_database_has(
        "issues",
        json!({ "project_id": p2.id, "summary": "Before opt-in", "priority_id": low_prio.id }),
    )
    .await;
    app.patch(format!("/projects/{}/automation/{}", p2.id, p2_rules[0].id))
        .acting_as(&adopter)
        .json(json!({ "is_enabled": true }))
        .await
        .assert_ok();

    app.post(format!("/projects/{}/issues", p2.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": bug_type.id,
            "priority_id": low_prio.id,
            "summary": "Cloned project critical bug",
            "custom_fields": { format!("cf_{}", global_severity.id): "Critical" }
        }))
        .await
        .assert_status(201);

    let p2_bug = Issue::query()
        .filter(Issue::project_id.eq(p2.id) & Issue::summary.eq("Cloned project critical bug"))
        .first()
        .await?
        .unwrap();
    assert_eq!(
        p2_bug.priority_id, high_prio.id,
        "Cloned project automation rule referencing global custom field should trigger and set priority to High"
    );

    Ok(())
}
