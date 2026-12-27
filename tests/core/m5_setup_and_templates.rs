use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::from_template::{CreateProjectFromTemplateParams, create_project_from_template};
use app::models::{
    AutomationRule, Board, BoardColumn, CustomField, CustomFieldContext, CustomFieldType, DefaultAssignee, Group,
    Issue, IssueStatusHistory, OrgRole, Organization, OrganizationInvitation, OrganizationMember,
    OrganizationProjectTemplate, Project, ProjectAccessLevel, ProjectRole, ProjectRoleAssignment, Sprint, SprintEvent,
    SprintEventType, Status, StatusCategory, SubjectType, User, WorkflowSchemeEntry, WorkflowTransition,
};
use app::services::custom_fields::CustomFieldService;
use app::services::permissions::PermissionService;
use app::services::workflow_engine::{TransitionInput, WorkflowEngine};
use app::support::project_blueprints;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

#[laravel::test]
async fn quick_search_finds_older_issues_and_treats_wildcards_as_text(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "Quick Search Org", Some("quick-search-org")).await?;
    let project = create_project_from_template(CreateProjectFromTemplateParams {
        organization: &org,
        creator: &owner,
        key: "OLD",
        name: "Older Issues",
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
        seed_sample_data: true,
    })
    .await?;
    let issue = Issue::query()
        .filter(Issue::project_id.eq(project.id))
        .order_by(Issue::issue_number.asc())
        .first()
        .await?
        .unwrap();
    let issue_id = issue.id as i64;
    db::query!(
        "UPDATE issues SET summary = 'Progress is 100% complete', updated_at = now() - interval '1 month'
         WHERE id = {issue_id}"
    )
    .update()
    .await?;
    db::query!(
        "INSERT INTO issues (organization_id, project_id, issue_type_id, status_id, priority_id, reporter_id,
                             key, issue_number, summary, created_at, updated_at)
         SELECT organization_id, project_id, issue_type_id, status_id, priority_id, reporter_id,
                concat('OLD-', n), n, 'Progress is 1000 complete', now(), now()
         FROM issues CROSS JOIN generate_series(1000, 1080) AS n WHERE id = {issue_id}"
    )
    .insert()
    .await?;

    let result = app
        .get("/search/quick?q=100%25")
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    let issues = result["issues"].as_array().unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0]["id"], issue.id);
    let exact = app
        .get(format!("/search/quick?q={}", issue.key.to_lowercase()))
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(exact["issues"][0]["id"], issue.id);
    Ok(())
}

#[laravel::test]
async fn setup_wizard_full_4_step_flow_and_concurrent_admin_guard(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    // Step 1: Empty DB -> GET /setup renders step 1 with every built-in blueprint
    let setup_res = app.get("/setup").await;
    setup_res.assert_ok();
    let setup_page = setup_res.assert_inertia();
    assert_eq!(setup_page.page().component, "Setup/Wizard");
    setup_page
        .equals("step", 1)
        .equals("needsSetup", true)
        .has_count("blueprints", 46);

    // Concurrent POST /setup/admin race guard: only one request can create the site admin
    let req_a = app.post("/setup/admin").json(json!({
        "name": "Site Admin A",
        "email": "admin-a@example.com",
        "password": "password123",
        "password_confirmation": "password123",
        "locale": "en",
        "theme": "dark"
    }));
    let req_b = app.post("/setup/admin").json(json!({
        "name": "Site Admin B",
        "email": "admin-b@example.com",
        "password": "password123",
        "password_confirmation": "password123",
        "locale": "vi",
        "theme": "light"
    }));

    let (res_a, res_b) = tokio::join!(req_a, req_b);
    let statuses = [res_a.status().as_u16(), res_b.status().as_u16()];
    assert!(
        statuses.contains(&302) && statuses.contains(&403),
        "Expected one 302 and one 403 from concurrent /setup/admin, got {statuses:?}"
    );
    assert_eq!(User::query().count().await?, 1);

    let admin = User::query().first().await?.expect("site admin created");
    assert!(admin.email_verified_at.is_some());
    let org_id = admin.active_organization_id.expect("active org set");

    // Subsequent POST /setup/admin is also rejected with 403
    app.post("/setup/admin")
        .json(json!({
            "name": "Attacker",
            "email": "attacker@example.com",
            "password": "password123",
            "password_confirmation": "password123"
        }))
        .await
        .assert_forbidden();

    // Step 2: Organization customization + multipart logo upload
    app.post("/setup/organization")
        .acting_as(&admin)
        .form([("name", "Acme Engineering"), ("slug", "acme-eng")])
        .attach("logo", Attachment::fake_image("logo.png", 64, 64))
        .await
        .assert_redirect_to("/setup?step=3");

    let org = Organization::find_or_fail(org_id).await?;
    assert_eq!(org.name, "Acme Engineering");
    assert_eq!(org.slug, "acme-eng");
    assert!(org.icon_path.is_some());

    // Logo served to org member, 404 to non-member
    app.get(format!("/organizations/{}/logo", org.id))
        .acting_as(&admin)
        .await
        .assert_ok();

    let outsider = User::factory().create().await?;
    app.get(format!("/organizations/{}/logo", org.id))
        .acting_as(&outsider)
        .await
        .assert_not_found();

    // Organizations/Settings exposes iconUrl and shared prop exposes icon_url
    let settings_res = app.get("/organizations/settings").acting_as(&admin).await;
    settings_res.assert_ok();
    let expected_logo_url = format!("/organizations/{}/logo", org.id);
    settings_res
        .assert_inertia()
        .equals("iconUrl", expected_logo_url.as_str())
        .equals("auth.activeOrganization.icon_url", expected_logo_url.as_str());

    // Standalone POST /organizations/logo replaces logo
    app.post("/organizations/logo")
        .acting_as(&admin)
        .attach("logo", Attachment::fake_image("logo2.png", 32, 32))
        .await
        .assert_redirect();

    // Step 3: Create first project from blueprint with sample data
    app.post("/setup/project")
        .acting_as(&admin)
        .json(json!({
            "skip": false,
            "name": "Core Platform",
            "key": "CORE",
            "blueprint_key": "software_scrum",
            "access_level": "open",
            "seed_sample_data": true
        }))
        .await
        .assert_redirect_to("/setup?step=4");

    let project = Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq("CORE"))
        .await?
        .expect("setup project created");
    assert_eq!(project.blueprint_key.as_deref(), Some("software_scrum"));

    // Step 4a: Generate invite link & send email with finish: false -> stays on step 4
    let invite_step = app
        .post("/setup/invite")
        .acting_as(&admin)
        .json(json!({
            "emails": ["teammate@example.com"],
            "create_invite_link": true,
            "finish": false
        }))
        .await;
    invite_step.assert_redirect_to("/setup?step=4");
    assert_eq!(
        OrganizationInvitation::query()
            .filter(OrganizationInvitation::organization_id.eq(org_id))
            .count()
            .await?,
        2
    );
    assert_eq!(mail.queued::<app::mail::OrganizationInviteMail>().len(), 1);

    let org_mid = Organization::find_or_fail(org_id).await?;
    assert_eq!(org_mid.settings["setup_in_progress"], true);

    // Step 4b: Finish -> sets setup_in_progress = false and redirects to project board
    app.post("/setup/invite")
        .acting_as(&admin)
        .json(json!({
            "emails": [],
            "create_invite_link": false,
            "finish": true
        }))
        .await
        .assert_redirect_to(format!("/projects/{}/board", project.id));

    let org_done = Organization::find_or_fail(org_id).await?;
    assert_eq!(org_done.settings["setup_in_progress"], false);
    assert_eq!(org_done.settings["setup_completed"], true);

    // Once completed, GET /setup redirects to /your-work and POST /setup/* returns 403
    app.get("/setup")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/your-work");
    app.post("/setup/project")
        .acting_as(&admin)
        .json(json!({ "skip": true }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn setup_organization_supports_multipart_without_file_and_json(app: Application) -> laravel::Result<()> {
    app.post("/setup/admin")
        .json(json!({
            "name": "Owner",
            "email": "owner-multipart@example.com",
            "password": "password123",
            "password_confirmation": "password123"
        }))
        .await
        .assert_redirect_to("/setup?step=2");

    let admin = User::first_where(User::email.eq("owner-multipart@example.com"))
        .await?
        .unwrap();

    // Form-urlencoded without file (and multipart without file)
    app.post("/setup/organization")
        .acting_as(&admin)
        .form([("name", "No Logo Org"), ("slug", "no-logo-org")])
        .await
        .assert_redirect_to("/setup?step=3");

    // JSON without logo
    app.post("/setup/organization")
        .acting_as(&admin)
        .json(json!({ "name": "JSON Updated Org", "slug": "json-updated-org" }))
        .await
        .assert_redirect_to("/setup?step=3");

    let org = Organization::find_or_fail(admin.active_organization_id.unwrap()).await?;
    assert_eq!(org.name, "JSON Updated Org");
    assert_eq!(org.slug, "json-updated-org");
    assert!(org.icon_path.is_none());

    Ok(())
}

#[laravel::test]
async fn all_13_blueprints_materialize_workflows_boards_fields_automation_and_sample_data(
    _app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Blueprint Gallery Org", None).await?;

    let blueprints = project_blueprints::all_builtin_blueprints();
    assert_eq!(blueprints.len(), 46);

    for (idx, bp) in blueprints.iter().enumerate() {
        let key = format!("BP{}", idx + 1);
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

        assert_eq!(project.blueprint_key.as_deref(), Some(bp.key.as_str()));
        assert_eq!(project.template, bp.base_template);
        assert_eq!(project.enabled_views, json!(bp.enabled_views));

        let board = Board::first_where(Board::project_id.eq(project.id))
            .await?
            .expect("board created");
        let cols = BoardColumn::query()
            .filter(BoardColumn::board_id.eq(board.id))
            .order_by(BoardColumn::position.asc())
            .get()
            .await?;
        assert_eq!(cols.len(), bp.board.columns.len(), "column count for {}", bp.key);

        // Verify workflow scheme & post-functions
        let scheme_id = project.workflow_scheme_id.expect("workflow scheme assigned");
        let entry = WorkflowSchemeEntry::first_where(WorkflowSchemeEntry::workflow_scheme_id.eq(scheme_id))
            .await?
            .expect("workflow scheme entry");
        let transitions = WorkflowTransition::query()
            .filter(WorkflowTransition::workflow_id.eq(entry.workflow_id))
            .get()
            .await?;
        let statuses = Status::query().filter(Status::organization_id.eq(org.id)).get().await?;

        for tr in &transitions {
            let to_st = statuses.iter().find(|s| s.id == tr.to_status_id).unwrap();
            let pf_types: Vec<&str> = tr
                .post_functions
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.get("type").and_then(Value::as_str))
                        .collect()
                })
                .unwrap_or_default();

            if to_st.category == StatusCategory::Done {
                assert!(
                    pf_types.contains(&"set_resolved_at"),
                    "Done transition missing set_resolved_at for {}",
                    bp.key
                );
            } else if tr.from_status_id.is_none()
                || tr
                    .from_status_id
                    .and_then(|fid| statuses.iter().find(|s| s.id == fid))
                    .is_some_and(|s| s.category == StatusCategory::Done)
            {
                assert!(
                    pf_types.contains(&"clear_resolution"),
                    "Non-Done transition missing clear_resolution for {}",
                    bp.key
                );
            }
        }

        // Verify symbolic automation ID resolution
        let rules = AutomationRule::query()
            .filter(AutomationRule::project_id.eq(project.id))
            .get()
            .await?;
        assert_eq!(rules.len(), bp.automation_presets.len(), "rules count for {}", bp.key);
        for rule in &rules {
            let serialized = serde_json::to_string(&json!({
                "trigger_config": rule.trigger_config,
                "rule_tree": rule.rule_tree,
            }))
            .unwrap();
            assert!(
                !serialized.contains("to_status_slug") && !serialized.contains("field_key"),
                "Symbolic placeholders remained in rule '{}' for {}",
                rule.name,
                bp.key
            );
            if rule.trigger_type == "issue_transitioned" {
                assert!(
                    rule.trigger_config
                        .get("to_status_id")
                        .and_then(Value::as_u64)
                        .is_some(),
                    "Missing resolved to_status_id for {}",
                    bp.key
                );
            }
        }

        // Verify sample issues, hierarchy, status history, and sprint events
        let issues = Issue::query().filter(Issue::project_id.eq(project.id)).get().await?;
        assert_eq!(
            issues.len(),
            bp.sample_data.issues.len(),
            "sample issues for {}",
            bp.key
        );

        if !bp.sample_data.sprints.is_empty() {
            let sprints = Sprint::query().filter(Sprint::project_id.eq(project.id)).get().await?;
            assert_eq!(sprints.len(), bp.sample_data.sprints.len());
            let sprint_issues_count = issues.iter().filter(|i| i.sprint_id.is_some()).count();
            let sprint_ids: Vec<u64> = sprints.iter().map(|s| s.id).collect();
            let added_events = SprintEvent::query()
                .filter(SprintEvent::sprint_id.is_in(&sprint_ids) & SprintEvent::event_type.eq(SprintEventType::Added))
                .count()
                .await?;
            assert_eq!(added_events as usize, sprint_issues_count);
        }

        for iss in &issues {
            assert!(
                IssueStatusHistory::query()
                    .filter(IssueStatusHistory::issue_id.eq(iss.id))
                    .exists()
                    .await?
            );
        }

        // Verify transition sets & clears resolved_at on a non-blank blueprint
        if bp.key == "bug_tracking" {
            let bug = issues.first().expect("bug sample issue");
            let closed_status = statuses.iter().find(|s| s.slug == "closed").unwrap();
            let triage_status = statuses.iter().find(|s| s.slug == "triage").unwrap();

            let closed = WorkflowEngine::execute_transition(
                bug.clone(),
                &owner,
                TransitionInput {
                    to_status_id: Some(closed_status.id),
                    ..Default::default()
                },
                0,
            )
            .await
            .expect("transition to closed");
            assert!(closed.resolved_at.is_some());

            let reopened = WorkflowEngine::execute_transition(
                closed,
                &owner,
                TransitionInput {
                    to_status_id: Some(triage_status.id),
                    ..Default::default()
                },
                0,
            )
            .await
            .expect("reopen to triage");
            assert!(reopened.resolved_at.is_none());
        }
    }

    Ok(())
}

#[laravel::test]
async fn custom_field_global_context_is_never_narrowed_and_access_levels_are_enforced(
    _app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Context Safety Org", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    let users_group = Group::first_where(Group::organization_id.eq(org.id) & Group::slug.eq("users"))
        .await?
        .unwrap();
    create!(app::models::GroupMember {
        group_id: users_group.id,
        user_id: member.id,
        created_at: laravel::now(),
    })
    .await?;

    // Create an existing project and an explicit global custom field matching "severity"
    let existing_project = create_project_from_template(CreateProjectFromTemplateParams {
        organization: &org,
        creator: &owner,
        key: "EXST",
        name: "Existing Project",
        description: None,
        blueprint_key: "blank",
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

    let global_severity = create!(CustomField {
        organization_id: org.id,
        name: "Severity",
        field_key: "severity",
        field_type: CustomFieldType::SingleSelect,
        options: json!(["Critical", "Major", "Minor"]),
    })
    .await?;
    let global_ctx = create!(CustomFieldContext {
        custom_field_id: global_severity.id,
        project_ids: None,
        issue_type_ids: None,
        default_value: None,
        is_required: false,
    })
    .await?;

    // Create a Bug Tracking project (which references field_key: "severity")
    let bug_project = create_project_from_template(CreateProjectFromTemplateParams {
        organization: &org,
        creator: &owner,
        key: "BUGP",
        name: "Bug Project",
        description: None,
        blueprint_key: "bug_tracking",
        template_override: None,
        access_level: ProjectAccessLevel::Limited,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
        seed_sample_data: false,
    })
    .await?;

    // Global context MUST remain untouched (project_ids is still None)
    let refreshed_ctx = CustomFieldContext::find_or_fail(global_ctx.id).await?;
    assert!(refreshed_ctx.project_ids.is_none());
    let existing_fields = CustomFieldService::applicable_fields(org.id, existing_project.id, 1).await?;
    assert!(existing_fields.iter().any(|f| f.field_key == "severity"));

    // Check Private access_level hides project from non-admin org member
    let private_project = create_project_from_template(CreateProjectFromTemplateParams {
        organization: &org,
        creator: &owner,
        key: "PRIV",
        name: "Private Project",
        description: None,
        blueprint_key: "work_task_tracking",
        template_override: None,
        access_level: ProjectAccessLevel::Private,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
        seed_sample_data: false,
    })
    .await?;

    let browsable = PermissionService::browsable_projects(&member, org.id).await?;
    let browsable_keys: Vec<&str> = browsable.iter().map(|p| p.key.as_str()).collect();
    assert!(browsable_keys.contains(&"EXST")); // Open -> Developers
    assert!(browsable_keys.contains(&"BUGP")); // Limited -> Viewers
    assert!(!browsable_keys.contains(&"PRIV")); // Private -> hidden from org Users group

    // Verify role assignment counts on Limited vs Private
    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();
    assert!(
        ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(bug_project.id)
                    & ProjectRoleAssignment::project_role_id.eq(viewers_role.id)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
                    & ProjectRoleAssignment::subject_id.eq(users_group.id)
            )
            .exists()
            .await?
    );
    assert!(
        !ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(private_project.id)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
            )
            .exists()
            .await?
    );

    Ok(())
}

#[laravel::test]
async fn save_project_as_custom_template_and_cross_org_isolation(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let org_a = create_organization_with_defaults(&owner_a, "Org Alpha", None).await?;
    let owner_b = User::factory().create().await?;
    let org_b = create_organization_with_defaults(&owner_b, "Org Beta", None).await?;

    // Create a rich project in Org A from bug_tracking blueprint
    let source = create_project_from_template(CreateProjectFromTemplateParams {
        organization: &org_a,
        creator: &owner_a,
        key: "SRCA",
        name: "Source Bug Project",
        description: None,
        blueprint_key: "bug_tracking",
        template_override: None,
        access_level: ProjectAccessLevel::Open,
        lead_id: Some(owner_a.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
        seed_sample_data: false,
    })
    .await?;

    // Save as org template
    let res = app
        .post(format!("/projects/{}/templates", source.id))
        .acting_as(&owner_a)
        .json(json!({
            "name": "Alpha QA Standard",
            "description": "Reusable bug triage setup",
            "category": "software"
        }))
        .await;
    res.assert_status(201);
    let saved_dto: Value = res.json();
    let tpl_id = saved_dto["custom_template_id"].as_u64().expect("custom template id");
    assert_eq!(saved_dto["is_custom"], true);

    // Check stored blueprint stripped numeric IDs and reverse-mapped cf_{id} -> field_key
    let tpl = OrganizationProjectTemplate::find_or_fail(tpl_id).await?;
    let bp_str = serde_json::to_string(&tpl.blueprint_json).unwrap();
    assert!(!bp_str.contains("to_status_id"));
    assert!(bp_str.contains("field_key"));

    // List custom templates for Org A
    let list_res = app.get("/organizations/project-templates").acting_as(&owner_a).await;
    list_res.assert_ok();
    let list = list_res.json();
    assert_eq!(list.as_array().map(Vec::len), Some(1));
    assert_eq!(list[0]["key"], format!("custom:{tpl_id}"));

    // Create a new project in Org A using custom:{tpl_id}
    app.post("/projects")
        .acting_as(&owner_a)
        .json(json!({
            "key": "CLON",
            "name": "Cloned QA Project",
            "template": "kanban",
            "blueprint_key": format!("custom:{tpl_id}"),
            "access_level": "open"
        }))
        .await
        .assert_redirect();

    let cloned = Project::first_where(Project::organization_id.eq(org_a.id) & Project::key.eq("CLON"))
        .await?
        .expect("cloned project");
    assert_eq!(
        cloned.blueprint_key.as_deref(),
        Some(format!("custom:{tpl_id}").as_str())
    );

    let cloned_board = Board::first_where(Board::project_id.eq(cloned.id)).await?.unwrap();
    let cloned_cols = BoardColumn::query()
        .filter(BoardColumn::board_id.eq(cloned_board.id))
        .get()
        .await?;
    assert_eq!(cloned_cols.len(), 5);
    assert!(cloned_cols.iter().any(|c| c.name == "Fixing" && c.max_wip == Some(5)));

    // Cross-org isolation: Org B owner gets 404 when trying to use/delete Org A's template or save from Org A's project
    let cross_res = create_project_from_template(CreateProjectFromTemplateParams {
        organization: &org_b,
        creator: &owner_b,
        key: "XORG",
        name: "Cross Org",
        description: None,
        blueprint_key: &format!("custom:{tpl_id}"),
        template_override: None,
        access_level: ProjectAccessLevel::Open,
        lead_id: Some(owner_b.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
        seed_sample_data: false,
    })
    .await;
    assert!(cross_res.is_err());

    app.post(format!("/projects/{}/templates", source.id))
        .acting_as(&owner_b)
        .json(json!({ "name": "Stolen" }))
        .await
        .assert_not_found();

    app.delete(format!("/organizations/project-templates/{tpl_id}"))
        .acting_as(&owner_b)
        .await
        .assert_not_found();

    // Owner A deletes template
    app.delete(format!("/organizations/project-templates/{tpl_id}"))
        .acting_as(&owner_a)
        .await
        .assert_redirect();
    assert!(OrganizationProjectTemplate::find(tpl_id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn density_and_onboarding_checklist_persist_and_share_inertia_props(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let _org = create_organization_with_defaults(&owner, "Preferences Org", None).await?;

    // Density toggle
    let res = app
        .patch("/profile/density")
        .acting_as(&owner)
        .json(json!({ "density": "compact" }))
        .await;
    res.assert_redirect();
    res.assert_cookie("density", "compact");

    let refreshed = User::find_or_fail(owner.id).await?;
    assert_eq!(refreshed.ui_density, "compact");

    // Onboarding checklist toggle & dismiss
    let toggle_res = app
        .patch("/onboarding/checklist")
        .acting_as(&refreshed)
        .json(json!({ "toggle_step": "create_project" }))
        .await;
    toggle_res.assert_ok();
    let after_toggle = User::find_or_fail(owner.id).await?;
    assert_eq!(
        after_toggle.onboarding_state["completed_steps"],
        json!(["create_project"]),
        "toggle_res body={}",
        toggle_res.text()
    );

    let res = app.get("/your-work").acting_as(&after_toggle).await;
    res.assert_ok();
    res.assert_inertia()
        .equals("uiDensity", "compact")
        .equals("canAccessAdmin", true)
        .equals("needsSetup", false)
        .equals("onboarding.dismissed", false)
        .equals("onboarding.totalCount", 5)
        .equals("onboarding.completedCount", 2);

    app.patch("/onboarding/checklist")
        .acting_as(&after_toggle)
        .json(json!({ "dismissed": true }))
        .await
        .assert_ok();

    let after_dismiss = User::find_or_fail(owner.id).await?;
    let res_after = app.get("/your-work").acting_as(&after_dismiss).await;
    res_after.assert_ok();
    res_after.assert_inertia().equals("onboarding.dismissed", true);

    Ok(())
}

#[laravel::test]
async fn setup_organization_slug_strips_diacritics_and_non_latin_characters(app: Application) -> laravel::Result<()> {
    // Step 1 with Vietnamese name creates default org with ASCII slug
    app.post("/setup/admin")
        .json(json!({
            "name": "Đức Nguyễn",
            "email": "duc@example.com",
            "password": "password123",
            "password_confirmation": "password123",
            "locale": "vi",
            "theme": "light"
        }))
        .await
        .assert_redirect_to("/setup?step=2");

    let admin = User::query().first().await?.expect("admin created");
    let org_id = admin.active_organization_id.expect("active org set");
    let org = Organization::find_or_fail(org_id).await?;
    assert_eq!(org.slug, "ducs-workspace");
    assert!(org.slug.is_ascii());

    // Step 2 submitting accented slug and SVG logo normalizes slug to ASCII and stores SVG
    let valid_svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/></svg>"#;
    app.post("/setup/organization")
        .acting_as(&admin)
        .form([("name", "Công ty Cổ phần Đổi mới"), ("slug", "công-ty-đổi-mới")])
        .attach(
            "logo",
            Attachment::from_data(valid_svg.to_vec(), "compasify-mark.svg").mime("image/svg+xml"),
        )
        .await
        .assert_redirect_to("/setup?step=3");

    let updated = Organization::find_or_fail(org_id).await?;
    assert_eq!(updated.name, "Công ty Cổ phần Đổi mới");
    assert_eq!(updated.slug, "cong-ty-doi-moi");
    assert!(
        updated.icon_path.as_deref().is_some_and(|p| p.ends_with(".svg")),
        "expected .svg logo path, got {:?}",
        updated.icon_path
    );

    // Unsafe SVG containing <script> is rejected
    let unsafe_svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
    app.post("/organizations/logo")
        .acting_as(&admin)
        .attach(
            "logo",
            Attachment::from_data(unsafe_svg.to_vec(), "evil.svg").mime("image/svg+xml"),
        )
        .await
        .assert_invalid(&["logo"]);

    // Creating an org with non-ASCII / diacritics auto-generates ASCII slug
    let intl_org = create_organization_with_defaults(&admin, "Café München — Việt Nam", None).await?;
    assert_eq!(intl_org.slug, "cafe-munchen-viet-nam");

    Ok(())
}
