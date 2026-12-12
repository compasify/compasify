use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    Board, BoardQuickFilter, DefaultAssignee, Group, GroupMember, Issue, IssueType, OrgRole, OrganizationMember,
    Project, ProjectAccessLevel, ProjectRole, ProjectRoleAssignment, ProjectShortcut, ProjectTeam, ProjectTemplate,
    Sprint, SprintState, Status, SubjectType, Team, User,
};
use app::services::permissions::PermissionService;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;

async fn create_org_project(
    org: &app::models::Organization,
    owner: &User,
    key: &str,
    name: &str,
    template: ProjectTemplate,
) -> laravel::Result<Project> {
    create_project(CreateProjectParams {
        organization: org,
        creator: owner,
        key,
        name,
        description: None,
        template,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await
}

async fn make_issue(
    project: &Project,
    reporter: &User,
    issue_type_id: u64,
    status_id: Option<u64>,
    assignee_id: Option<u64>,
    summary: &str,
) -> laravel::Result<Issue> {
    create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: reporter.clone(),
        issue_type_id,
        status_id,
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

#[laravel::test]
async fn cross_org_tenant_isolation_and_privilege_escalation_blocked(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let member_a = User::factory().create().await?;
    let owner_b = User::factory().create().await?;

    let org_a = create_organization_with_defaults(&owner_a, "Org Alpha", Some("org-alpha")).await?;
    let org_b = create_organization_with_defaults(&owner_b, "Org Beta", Some("org-beta")).await?;

    create!(OrganizationMember {
        organization_id: org_a.id,
        user_id: member_a.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let project_a1 = create_org_project(&org_a, &owner_a, "ALPA", "Alpha One", ProjectTemplate::Scrum).await?;
    let project_a2 = create_org_project(&org_a, &owner_a, "ALPB", "Alpha Two", ProjectTemplate::Kanban).await?;
    let project_b1 = create_org_project(&org_b, &owner_b, "BETA", "Beta One", ProjectTemplate::Kanban).await?;

    // Give member_a Developers role on project_a1 (can browse, cannot administer)
    let devs_role_a =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_a.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project_a1.id,
        project_role_id: devs_role_a.id,
        subject_type: SubjectType::User,
        subject_id: member_a.id,
    })
    .await?;

    // Teams in Org A and Org B
    let team_a = create!(Team {
        organization_id: org_a.id,
        name: "Alpha Team",
        handle: "alpha-team",
        description: None,
        avatar_color: "#0C66E4",
    })
    .await?;
    let team_b = create!(Team {
        organization_id: org_b.id,
        name: "Beta Team",
        handle: "beta-team",
        description: None,
        avatar_color: "#E11D48",
    })
    .await?;

    // 1. Linking/unlinking a Team from Org B on Org A's project
    app.post(format!("/projects/{}/teams", project_a1.id))
        .acting_as(&owner_a)
        .json(json!({ "team_id": team_b.id }))
        .await
        .assert_unprocessable();

    app.delete(format!("/projects/{}/teams/{}", project_a1.id, team_b.id))
        .acting_as(&owner_a)
        .await
        .assert_not_found();

    // Link team_a properly, then verify cross-org owner_b cannot view/link/unlink on project_a1
    app.post(format!("/projects/{}/teams", project_a1.id))
        .acting_as(&owner_a)
        .json(json!({ "team_id": team_a.id }))
        .await
        .assert_created();

    app.get(format!("/projects/{}/teams", project_a1.id))
        .acting_as(&owner_b)
        .await
        .assert_not_found();
    app.post(format!("/projects/{}/teams", project_a1.id))
        .acting_as(&owner_b)
        .json(json!({ "team_id": team_a.id }))
        .await
        .assert_not_found();
    app.delete(format!("/projects/{}/teams/{}", project_a1.id, team_a.id))
        .acting_as(&owner_b)
        .await
        .assert_not_found();

    // 2. Non-admin member_a cannot mutate views, share/access, delete project, create shortcuts, or link teams
    let shortcut_a1 = create!(ProjectShortcut {
        organization_id: org_a.id,
        project_id: project_a1.id,
        name: "A1 Docs",
        url: "https://example.com/a1",
        description: None,
        icon: "link",
        position: 0,
        created_by: Some(owner_a.id),
    })
    .await?;

    app.patch(format!("/projects/{}/views", project_a1.id))
        .acting_as(&member_a)
        .json(json!({ "enabled_views": ["board"] }))
        .await
        .assert_status(403);

    app.patch(format!("/projects/{}/share/access", project_a1.id))
        .acting_as(&member_a)
        .json(json!({ "access_level": "private" }))
        .await
        .assert_status(403);

    app.delete(format!("/projects/{}", project_a1.id))
        .acting_as(&member_a)
        .json(json!({ "confirm_key": "ALPA" }))
        .await
        .assert_status(403);

    app.post(format!("/projects/{}/shortcuts", project_a1.id))
        .acting_as(&member_a)
        .json(json!({ "name": "Unauth", "url": "https://example.com" }))
        .await
        .assert_status(403);

    app.post(format!("/projects/{}/teams", project_a1.id))
        .acting_as(&member_a)
        .json(json!({ "team_id": team_a.id }))
        .await
        .assert_status(403);

    app.delete(format!("/projects/{}/teams/{}", project_a1.id, team_a.id))
        .acting_as(&member_a)
        .await
        .assert_status(403);

    app.get(format!("/projects/{}/automation/audit-log", project_a1.id))
        .acting_as(&member_a)
        .await
        .assert_status(403);

    app.patch(format!("/projects/{}/settings", project_a1.id))
        .acting_as(&member_a)
        .json(json!({ "background": "ocean" }))
        .await
        .assert_status(403);

    // Ensure project_a1, project_a2, project_b1, shortcut_a1 and project_team link still exist untouched
    assert!(Project::find(project_a1.id).await?.is_some());
    assert!(Project::find(project_a2.id).await?.is_some());
    assert!(Project::find(project_b1.id).await?.is_some());
    assert!(ProjectShortcut::find(shortcut_a1.id).await?.is_some());
    assert!(
        ProjectTeam::query()
            .filter(ProjectTeam::project_id.eq(project_a1.id) & ProjectTeam::team_id.eq(team_a.id))
            .exists()
            .await?
    );

    Ok(())
}

#[laravel::test]
async fn shortcut_update_and_delete_route_binding_and_isolation(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let member_a = User::factory().create().await?;
    let owner_b = User::factory().create().await?;

    let org_a = create_organization_with_defaults(&owner_a, "Shortcut Org A", Some("sc-org-a")).await?;
    let org_b = create_organization_with_defaults(&owner_b, "Shortcut Org B", Some("sc-org-b")).await?;

    create!(OrganizationMember {
        organization_id: org_a.id,
        user_id: member_a.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let project_a1 = create_org_project(&org_a, &owner_a, "SCA", "Shortcut A1", ProjectTemplate::Scrum).await?;
    let project_a2 = create_org_project(&org_a, &owner_a, "SCB", "Shortcut A2", ProjectTemplate::Kanban).await?;
    let project_b1 = create_org_project(&org_b, &owner_b, "SCC", "Shortcut B1", ProjectTemplate::Kanban).await?;

    let devs_role_a =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_a.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project_a1.id,
        project_role_id: devs_role_a.id,
        subject_type: SubjectType::User,
        subject_id: member_a.id,
    })
    .await?;

    let shortcut_a1 = create!(ProjectShortcut {
        organization_id: org_a.id,
        project_id: project_a1.id,
        name: "A1 Docs",
        url: "https://example.com/a1",
        description: None,
        icon: "link",
        position: 0,
        created_by: Some(owner_a.id),
    })
    .await?;

    let shortcut_a2 = create!(ProjectShortcut {
        organization_id: org_a.id,
        project_id: project_a2.id,
        name: "A2 Docs",
        url: "https://example.com/a2",
        description: None,
        icon: "link",
        position: 0,
        created_by: Some(owner_a.id),
    })
    .await?;

    let shortcut_b1 = create!(ProjectShortcut {
        organization_id: org_b.id,
        project_id: project_b1.id,
        name: "B1 Docs",
        url: "https://example.com/b1",
        description: None,
        icon: "link",
        position: 0,
        created_by: Some(owner_b.id),
    })
    .await?;

    // Cross-project & cross-org shortcut patch/delete via Project A1 URL must return 404
    for foreign_shortcut_id in [shortcut_a2.id, shortcut_b1.id] {
        app.patch(format!("/projects/{}/shortcuts/{}", project_a1.id, foreign_shortcut_id))
            .acting_as(&owner_a)
            .json(json!({ "name": "Hijacked" }))
            .await
            .assert_not_found();

        app.delete(format!("/projects/{}/shortcuts/{}", project_a1.id, foreign_shortcut_id))
            .acting_as(&owner_a)
            .await
            .assert_not_found();
    }

    // Non-admin cannot patch/delete Project A1 shortcut (403)
    app.patch(format!("/projects/{}/shortcuts/{}", project_a1.id, shortcut_a1.id))
        .acting_as(&member_a)
        .json(json!({ "name": "Unauth Edit" }))
        .await
        .assert_status(403);

    app.delete(format!("/projects/{}/shortcuts/{}", project_a1.id, shortcut_a1.id))
        .acting_as(&member_a)
        .await
        .assert_status(403);

    // Owner cannot patch shortcut with XSS URL (422)
    app.patch(format!("/projects/{}/shortcuts/{}", project_a1.id, shortcut_a1.id))
        .acting_as(&owner_a)
        .json(json!({ "url": "javascript:alert(1)" }))
        .await
        .assert_unprocessable();
    assert_eq!(
        ProjectShortcut::find_or_fail(shortcut_a1.id).await?.url,
        "https://example.com/a1"
    );

    // Owner can patch and delete own shortcut
    app.patch(format!("/projects/{}/shortcuts/{}", project_a1.id, shortcut_a1.id))
        .acting_as(&owner_a)
        .json(json!({ "name": "Updated A1", "url": "/projects/1/board" }))
        .await
        .assert_ok();
    app.delete(format!("/projects/{}/shortcuts/{}", project_a1.id, shortcut_a1.id))
        .acting_as(&owner_a)
        .header("Accept", "application/json")
        .await
        .assert_ok();
    assert!(ProjectShortcut::find(shortcut_a1.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn input_validation_and_security_boundaries_enforced(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Sec Org", Some("sec-org")).await?;
    let project = create_org_project(&org, &owner, "SEC", "Security Probe", ProjectTemplate::Scrum).await?;

    // 1. PATCH /projects/{id}/views: reject R2 deferred keys across enabled_views, labels, hidden_views, tab_order
    let deferred_keys = ["plan", "forms", "timeline", "calendar", "goals", "capacity", "inbox"];
    for key in deferred_keys {
        app.patch(format!("/projects/{}/views", project.id))
            .acting_as(&owner)
            .json(json!({ "enabled_views": ["board", key] }))
            .await
            .assert_unprocessable();

        app.patch(format!("/projects/{}/views", project.id))
            .acting_as(&owner)
            .json(json!({ "view_config": { "labels": { (key): "Custom" } } }))
            .await
            .assert_unprocessable();

        app.patch(format!("/projects/{}/views", project.id))
            .acting_as(&owner)
            .json(json!({ "view_config": { "hidden_views": [key] } }))
            .await
            .assert_unprocessable();

        app.patch(format!("/projects/{}/views", project.id))
            .acting_as(&owner)
            .json(json!({ "view_config": { "tab_order": ["board", key] } }))
            .await
            .assert_unprocessable();
    }

    // Empty enabled_views rejected (422)
    app.patch(format!("/projects/{}/views", project.id))
        .acting_as(&owner)
        .json(json!({ "enabled_views": [] }))
        .await
        .assert_unprocessable();

    // Duplicate enabled_views deduplicated cleanly; >40-char UTF-8 label sanitized cleanly to <=40 chars
    let long_utf8_label = "Bảng công việc dự án siêu dài vượt quá bốn mươi ký tự tiếng Việt";
    assert!(long_utf8_label.chars().count() > 40);

    let views_res = app
        .patch(format!("/projects/{}/views", project.id))
        .acting_as(&owner)
        .json(json!({
            "enabled_views": ["board", "board", "issues", "summary"],
            "view_config": {
                "labels": {
                    "board": format!("  {long_utf8_label}  "),
                }
            }
        }))
        .await
        .assert_ok()
        .json();

    assert_eq!(views_res["enabled_views"], json!(["board", "issues", "summary"]));
    let saved_label = views_res["view_config"]["labels"]["board"].as_str().unwrap();
    assert_eq!(saved_label.chars().count(), 40);

    // 2. POST /projects/{id}/shortcuts: reject XSS/protocol-relative/empty URLs
    let malicious_urls = [
        "javascript:alert(1)",
        "JAVASCRIPT:alert(1)",
        "data:text/html,<script>alert(1)</script>",
        "vbscript:msgbox(1)",
        "//evil.example/phish",
        "   ",
        "",
        "ftp://example.com/file",
    ];
    for bad_url in malicious_urls {
        app.post(format!("/projects/{}/shortcuts", project.id))
            .acting_as(&owner)
            .json(json!({ "name": "Bad Link", "url": bad_url }))
            .await
            .assert_unprocessable();
    }

    // Valid shortcut created via POST
    let valid_sc = app
        .post(format!("/projects/{}/shortcuts", project.id))
        .acting_as(&owner)
        .json(json!({ "name": "Safe Link", "url": "https://example.com/docs" }))
        .await
        .assert_created()
        .json();
    assert_eq!(valid_sc["url"], "https://example.com/docs");

    // 3. PATCH /projects/{id}/settings: reject CSS injection / invalid backgrounds, accept valid preset/hex
    for bad_bg in [
        "url(javascript:alert(1))",
        "expression(alert(1))",
        "ocean; background: url(https://evil.test)",
        "#12345",
        "#GGGGGG",
        "not-a-preset",
    ] {
        app.patch(format!("/projects/{}/settings", project.id))
            .acting_as(&owner)
            .json(json!({ "background": bad_bg }))
            .await
            .assert_unprocessable();
    }

    app.patch(format!("/projects/{}/settings", project.id))
        .acting_as(&owner)
        .json(json!({ "background": "ocean" }))
        .await
        .assert_redirect();
    assert_eq!(
        Project::find_or_fail(project.id).await?.background.as_deref(),
        Some("ocean")
    );

    app.patch(format!("/projects/{}/settings", project.id))
        .acting_as(&owner)
        .json(json!({ "background": "#0C66E4" }))
        .await
        .assert_redirect();
    assert_eq!(
        Project::find_or_fail(project.id).await?.background.as_deref(),
        Some("#0C66E4")
    );

    // 4. DELETE /projects/{id}: empty confirm_key, mismatched key, query-param ?confirm_key=, JSON body { confirm_key }
    app.delete(format!("/projects/{}", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_unprocessable();

    app.delete(format!("/projects/{}", project.id))
        .acting_as(&owner)
        .json(json!({ "confirm_key": "   " }))
        .await
        .assert_unprocessable();

    app.delete(format!("/projects/{}", project.id))
        .acting_as(&owner)
        .json(json!({ "confirm_key": "WRONG" }))
        .await
        .assert_unprocessable();

    assert!(Project::find(project.id).await?.is_some());

    // Delete project A via query param ?confirm_key=sec (case-insensitive)
    let del_query_res = app
        .delete(format!("/projects/{}?confirm_key=sec", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(del_query_res["deleted"], true);
    assert!(Project::find(project.id).await?.is_none());

    // Delete project B via JSON body { confirm_key }
    let project_b = create_org_project(&org, &owner, "SECB", "Security Probe B", ProjectTemplate::Kanban).await?;
    let del_body_res = app
        .delete(format!("/projects/{}", project_b.id))
        .acting_as(&owner)
        .json(json!({ "confirm_key": "SECB" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(del_body_res["deleted"], true);
    assert!(Project::find(project_b.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn complete_sprint_archived_and_jql_boundary_cases(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let dev_b = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Sprint Boundary Org", Some("sb-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev_b.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let project = create_org_project(&org, &owner, "SBD", "Sprint Boundary", ProjectTemplate::Scrum).await?;
    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: dev_b.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let todo_status = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("to-do"))
        .await?
        .unwrap();
    let done_status = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("done"))
        .await?
        .unwrap();

    let board = Board::first_where(Board::project_id.eq(project.id)).await?.unwrap();
    let my_qf = BoardQuickFilter::first_where(
        BoardQuickFilter::board_id.eq(board.id) & BoardQuickFilter::name.eq("Only My Issues"),
    )
    .await?
    .unwrap();

    // Sprint 1: ONLY an archived Done issue (0 active issues)
    let sprint_only_archived = create!(Sprint {
        project_id: project.id,
        name: "Sprint Only Archived",
        state: SprintState::Active,
        position: 1,
    })
    .await?;
    let mut archived_only_iss = make_issue(
        &project,
        &owner,
        task_type.id,
        Some(done_status.id),
        Some(owner.id),
        "SecretArchived Solo",
    )
    .await?;
    update!(archived_only_iss {
        sprint_id: Some(sprint_only_archived.id),
        archived_at: Some(laravel::now()),
        archived_by: Some(owner.id),
    })
    .await?;

    // Board shows 0 issues, activeSprintCounts = { total: 0, done: 0, incomplete: 0 }, even when JQL matches archived issue!
    let archived_key = archived_only_iss.key.clone();
    let page_archived_jql = app
        .get(format!(
            "/projects/{}/board?jql=key%20%3D%20{}",
            project.id, archived_key
        ))
        .acting_as(&owner)
        .await
        .assert_inertia();
    page_archived_jql.component("Projects/Board").has_count("issues", 0);
    let props_archived_jql = &page_archived_jql.page().props;
    assert!(props_archived_jql["jqlError"].is_null());
    assert_eq!(props_archived_jql["activeSprintCounts"]["total_count"], json!(0));
    assert_eq!(props_archived_jql["activeSprintCounts"]["done_count"], json!(0));
    assert_eq!(props_archived_jql["activeSprintCounts"]["incomplete_count"], json!(0));

    // Empty ?jql= and invalid ?jql= do not 500
    let page_empty_jql = app
        .get(format!("/projects/{}/board?jql=", project.id))
        .acting_as(&owner)
        .await
        .assert_inertia();
    page_empty_jql.component("Projects/Board");
    assert!(page_empty_jql.page().props["jqlError"].is_null());

    let page_invalid_jql = app
        .get(format!(
            "/projects/{}/board?jql=nonexistentField%20%3D%20foo",
            project.id
        ))
        .acting_as(&owner)
        .await
        .assert_inertia();
    page_invalid_jql.component("Projects/Board");
    let invalid_props = &page_invalid_jql.page().props;
    assert!(
        invalid_props["jqlError"].as_str().is_some_and(|s| !s.is_empty()),
        "expected non-empty jqlError, got: {:?}",
        invalid_props["jqlError"]
    );
    assert_eq!(invalid_props["activeSprintCounts"]["total_count"], json!(0));

    let sum_1 = app
        .get(format!("/sprints/{}/completion-summary", sprint_only_archived.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(sum_1["total_count"], json!(0));
    assert_eq!(sum_1["done_count"], json!(0));
    assert_eq!(sum_1["incomplete_count"], json!(0));

    let comp_1 = app
        .post(format!("/sprints/{}/complete", sprint_only_archived.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(comp_1["completed_count"], json!(0));
    assert_eq!(comp_1["rolled_over_count"], json!(0));

    // Sprint 2: 1 archived Done issue + 2 non-archived issues assigned to dev_b (1 Done, 1 To Do), filtered by owner's "Only My Issues"
    let sprint_2 = create!(Sprint {
        project_id: project.id,
        name: "Sprint Two",
        state: SprintState::Active,
        position: 2,
    })
    .await?;

    let mut arch_2 = make_issue(
        &project,
        &owner,
        task_type.id,
        Some(done_status.id),
        Some(owner.id),
        "SecretArchived Two",
    )
    .await?;
    update!(arch_2 {
        sprint_id: Some(sprint_2.id),
        archived_at: Some(laravel::now()),
        archived_by: Some(owner.id),
    })
    .await?;

    let mut active_done = make_issue(
        &project,
        &owner,
        task_type.id,
        Some(done_status.id),
        Some(dev_b.id),
        "Active Done B",
    )
    .await?;
    update!(active_done {
        sprint_id: Some(sprint_2.id),
    })
    .await?;

    let mut active_todo = make_issue(
        &project,
        &owner,
        task_type.id,
        Some(todo_status.id),
        Some(dev_b.id),
        "Active Todo B",
    )
    .await?;
    update!(active_todo {
        sprint_id: Some(sprint_2.id),
    })
    .await?;

    // Owner filters board to Only My Issues -> 0 board issues, yet activeSprintCounts == {2, 1, 1}
    let page_qf = app
        .get(format!("/projects/{}/board?qf={}", project.id, my_qf.id))
        .acting_as(&owner)
        .await
        .assert_inertia();
    page_qf.component("Projects/Board").has_count("issues", 0);
    let qf_props = &page_qf.page().props;
    assert_eq!(qf_props["activeSprintCounts"]["total_count"], json!(2));
    assert_eq!(qf_props["activeSprintCounts"]["done_count"], json!(1));
    assert_eq!(qf_props["activeSprintCounts"]["incomplete_count"], json!(1));

    // JQL matching archived issue summary does NOT leak archived issue into board!
    app.get(format!(
        "/projects/{}/board?jql=summary%20~%20%22SecretArchived%22",
        project.id
    ))
    .acting_as(&owner)
    .await
    .assert_inertia()
    .component("Projects/Board")
    .has_count("issues", 0);

    let sum_2 = app
        .get(format!("/sprints/{}/completion-summary", sprint_2.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(sum_2["total_count"], json!(2));
    assert_eq!(sum_2["done_count"], json!(1));
    assert_eq!(sum_2["incomplete_count"], json!(1));

    let comp_2 = app
        .post(format!("/sprints/{}/complete", sprint_2.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(comp_2["completed_count"], json!(1));
    assert_eq!(comp_2["rolled_over_count"], json!(1));

    Ok(())
}

#[laravel::test]
async fn share_access_toggling_is_idempotent_and_isolates_private_projects(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Share Org", Some("share-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let project = create_org_project(&org, &owner, "SHR", "Share Project", ProjectTemplate::Kanban).await?;
    let users_group = Group::first_where(Group::organization_id.eq(org.id) & Group::slug.eq("users"))
        .await?
        .unwrap();
    create!(GroupMember {
        group_id: users_group.id,
        user_id: member.id,
        created_at: laravel::now(),
    })
    .await?;

    let count_users_group_assignments = || async {
        ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(project.id)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
                    & ProjectRoleAssignment::subject_id.eq(users_group.id),
            )
            .count()
            .await
    };

    // Toggle open -> limited -> private -> open -> limited -> private -> open
    let sequence = [
        ("limited", 1_u64, true),
        ("private", 0_u64, false),
        ("open", 1_u64, true),
        ("limited", 1_u64, true),
        ("private", 0_u64, false),
        ("open", 1_u64, true),
    ];

    for (level, expected_assignments, member_can_browse) in sequence {
        app.patch(format!("/projects/{}/share/access", project.id))
            .acting_as(&owner)
            .json(json!({ "access_level": level }))
            .await
            .assert_ok();

        assert_eq!(
            count_users_group_assignments().await?,
            expected_assignments,
            "duplicate or missing users group role assignment for access_level={level}"
        );

        let browsable = PermissionService::browsable_projects(&member, org.id).await?;
        assert_eq!(
            browsable.iter().any(|p| p.id == project.id),
            member_can_browse,
            "browsable_projects visibility mismatch for access_level={level}"
        );

        let board_res = app
            .get(format!("/projects/{}/board", project.id))
            .acting_as(&member)
            .await;
        let summary_res = app
            .get(format!("/projects/{}/summary", project.id))
            .acting_as(&member)
            .await;
        let share_res = app
            .get(format!("/projects/{}/share", project.id))
            .acting_as(&member)
            .await;

        if member_can_browse {
            board_res.assert_ok();
            summary_res.assert_ok();
            share_res.assert_ok();
        } else {
            board_res.assert_status(403);
            summary_res.assert_status(403);
            share_res.assert_status(403);
        }
    }

    // Verify ProjectAccessLevel persisted as Open at the end
    assert_eq!(
        Project::find_or_fail(project.id).await?.access_level,
        ProjectAccessLevel::Open
    );
    // Double-check open -> open idempotency
    app.patch(format!("/projects/{}/share/access", project.id))
        .acting_as(&owner)
        .json(json!({ "access_level": "open" }))
        .await
        .assert_ok();
    assert_eq!(count_users_group_assignments().await?, 1);

    Ok(())
}
