use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    BoardQuickFilter, CustomField, CustomFieldEntityScope, CustomFieldType, Group, IssueType, OrgRole,
    OrganizationMember, Project, ProjectAccessRequest, ProjectAccessRequestStatus, ProjectRole, ProjectRoleAssignment,
    SubjectType, User,
};
use app::services::custom_fields::CustomFieldService;
use laravel::model::create;
use laravel::testing::prelude::*;

async fn create_fixture(app: &Application, key: &str) -> laravel::Result<(User, User, u64, Project)> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, &format!("{key} Org"), None).await?;

    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": key,
            "name": format!("{key} Project"),
            "template": "scrum",
            "access_level": "private"
        }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq(key))
        .await?
        .expect("project created");

    Ok((owner, member, org.id, project))
}

#[laravel::test]
async fn project_settings_loads_all_extended_props(app: Application) -> laravel::Result<()> {
    let (owner, _member, _org_id, project) = create_fixture(&app, "PSET").await?;

    let page = app
        .get(format!("/projects/{}/settings", project.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia();

    page.component("Projects/Settings");
    let props = &page.page().props;
    assert!(props["notificationSchemes"].is_array());
    assert!(props["notificationSchemes"][0]["rules"].is_array());
    assert!(props["emailAuditLogs"].is_array());
    assert!(props["accessRequests"].is_array());
    assert!(props["customFields"].is_array());
    assert!(props["customFilters"].is_array());
    assert!(props["governanceBundles"].is_array());
    assert!(props["automationRules"].is_array());
    assert!(props["workflows"].is_array());
    assert!(props["installedApps"].is_array());
    assert!(props["devIntegrations"].is_array());
    Ok(())
}

#[laravel::test]
async fn project_feature_flags_and_work_type_settings_persist(app: Application) -> laravel::Result<()> {
    let (owner, _member, org_id, project) = create_fixture(&app, "PFLG").await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("task"))
        .await?
        .expect("task issue type");

    app.patch(format!("/projects/{}/settings", project.id))
        .acting_as(&owner)
        .json(json!({
            "feature_flags": {
                "sprints": false,
                "estimation": true,
                "estimation_unit": "tshirt",
                "standups": true
            },
            "work_type_settings": {
                task_type.id.to_string(): {
                    "description_fields": ["summary", "description"],
                    "context_fields": ["status", "assignee", "priority"],
                    "hidden_fields": ["reporter"],
                    "restricted_role_ids": []
                }
            }
        }))
        .await
        .assert_redirect();

    let reloaded = Project::find_or_fail(project.id).await?;
    assert_eq!(reloaded.feature_flags["sprints"], json!(false));
    assert_eq!(reloaded.feature_flags["estimation_unit"], json!("tshirt"));
    assert_eq!(reloaded.feature_flags["standups"], json!(true));
    assert_eq!(
        reloaded.work_type_settings[task_type.id.to_string()]["context_fields"],
        json!(["status", "assignee", "priority"])
    );
    Ok(())
}

#[laravel::test]
async fn project_access_request_and_inline_role_update_flow(app: Application) -> laravel::Result<()> {
    let (owner, member, org_id, project) = create_fixture(&app, "PACC").await?;

    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("developers role");
    let viewer_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq("Viewers"))
            .await?
            .expect("viewers role");

    let req_res = app
        .post(format!("/projects/{}/access-requests", project.id))
        .acting_as(&member)
        .header("accept", "application/json")
        .json(json!({
            "requested_role_id": viewer_role.id,
            "message": "Need access to triage bugs"
        }))
        .await;
    req_res.assert_created();

    let access_req = ProjectAccessRequest::first_where(
        ProjectAccessRequest::project_id.eq(project.id) & ProjectAccessRequest::user_id.eq(member.id),
    )
    .await?
    .expect("access request saved");
    assert_eq!(access_req.status, ProjectAccessRequestStatus::Pending);

    app.post(format!(
        "/projects/{}/access-requests/{}/approve",
        project.id, access_req.id
    ))
    .acting_as(&owner)
    .header("accept", "application/json")
    .json(json!({ "project_role_id": dev_role.id }))
    .await
    .assert_ok();

    let approved = ProjectAccessRequest::find_or_fail(access_req.id).await?;
    assert_eq!(approved.status, ProjectAccessRequestStatus::Approved);

    let assignment = ProjectRoleAssignment::first_where(
        ProjectRoleAssignment::project_id.eq(project.id)
            & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
            & ProjectRoleAssignment::subject_id.eq(member.id),
    )
    .await?
    .expect("role assignment created");
    assert_eq!(assignment.project_role_id, dev_role.id);

    // Inline role update to Viewers
    app.patch(format!("/projects/{}/roles/{}", project.id, assignment.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "project_role_id": viewer_role.id }))
        .await
        .assert_ok();

    let updated = ProjectRoleAssignment::find_or_fail(assignment.id).await?;
    assert_eq!(updated.project_role_id, viewer_role.id);
    Ok(())
}

#[laravel::test]
async fn several_members_are_added_with_one_role_or_not_at_all(app: Application) -> laravel::Result<()> {
    let (owner, member, org_id, project) = create_fixture(&app, "PMEM").await?;
    let outsider = User::factory().create().await?;
    let group = Group::first_where(Group::organization_id.eq(org_id) & Group::slug.eq("users"))
        .await?
        .expect("users group");
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq("Developers"))
        .await?
        .expect("developers role");
    let url = format!("/projects/{}/members", project.id);
    let holders = || {
        ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(project.id) & ProjectRoleAssignment::project_role_id.eq(role.id),
            )
            .count()
    };
    let before = holders().await?;
    let everyone = json!({ "project_role_id": role.id, "user_ids": [owner.id, member.id], "group_ids": [group.id] });

    app.post(&url)
        .acting_as(&member)
        .json(everyone.clone())
        .await
        .assert_forbidden();
    for (users, groups) in [
        (vec![member.id, outsider.id], vec![]),
        (vec![member.id], vec![u32::MAX]),
        (vec![], vec![]),
    ] {
        app.post(&url)
            .acting_as(&owner)
            .json(json!({ "project_role_id": role.id, "user_ids": users, "group_ids": groups }))
            .await
            .assert_unprocessable();
    }
    assert_eq!(holders().await?, before);

    app.post(&url)
        .acting_as(&owner)
        .json(everyone.clone())
        .await
        .assert_created();
    assert_eq!(holders().await?, before + 3);

    let again = app
        .post(&url)
        .acting_as(&owner)
        .json(everyone)
        .await
        .assert_created()
        .json();
    assert_eq!(again["added"], 0);
    assert_eq!(holders().await?, before + 3);
    Ok(())
}

#[laravel::test]
async fn project_custom_filters_crud_and_cql_validation(app: Application) -> laravel::Result<()> {
    let (owner, _member, _org_id, project) = create_fixture(&app, "PCFL").await?;

    // Reject invalid CQL
    app.post(format!("/projects/{}/custom-filters", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "name": "Broken",
            "cql": "status ==== invalid ((("
        }))
        .await
        .assert_unprocessable();

    // Create valid CQL custom filter
    let create_res = app
        .post(format!("/projects/{}/custom-filters", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "name": "Urgent bugs",
            "description": "High priority open work",
            "cql": "priority = High"
        }))
        .await;
    create_res.assert_created();
    let created: serde_json::Value = create_res.json();
    let filter_id = created["id"].as_u64().expect("filter id");

    // Update filter
    app.patch(format!("/projects/{}/custom-filters/{filter_id}", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "name": "Critical work",
            "description": "Updated description",
            "cql": "priority in (High, Highest)"
        }))
        .await
        .assert_ok();

    let updated = BoardQuickFilter::find_or_fail(filter_id).await?;
    assert_eq!(updated.name, "Critical work");
    assert_eq!(updated.description.as_deref(), Some("Updated description"));
    assert_eq!(updated.cql.as_deref(), Some("priority in (High, Highest)"));

    // Delete filter
    app.delete(format!("/projects/{}/custom-filters/{filter_id}", project.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok();

    assert!(BoardQuickFilter::find(filter_id).await?.is_none());
    Ok(())
}

#[laravel::test]
async fn project_field_toggle_scopes_per_project_without_affecting_siblings(app: Application) -> laravel::Result<()> {
    let (owner, _member, org_id, project_a) = create_fixture(&app, "PFA").await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": "PFB",
            "name": "PFB Project",
            "template": "kanban",
            "access_level": "open"
        }))
        .await
        .assert_redirect();
    let project_b = Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq("PFB"))
        .await?
        .expect("project b");

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("task"))
        .await?
        .expect("task type");

    let field = create!(CustomField {
        organization_id: org_id,
        name: "Customer Impact",
        field_key: "customer_impact",
        field_type: CustomFieldType::ShortText,
        description: Some("Impact notes"),
        options: json!([]),
        formula_config: json!({}),
        is_computed: false,
        entity_scope: CustomFieldEntityScope::Issue,
    })
    .await?;

    // Initially global -> visible on both A and B
    let fields_a = CustomFieldService::applicable_fields(org_id, project_a.id, task_type.id).await?;
    let fields_b = CustomFieldService::applicable_fields(org_id, project_b.id, task_type.id).await?;
    assert!(fields_a.iter().any(|f| f.id == field.id));
    assert!(fields_b.iter().any(|f| f.id == field.id));

    // Disable on Project A only
    app.patch(format!("/projects/{}/fields/{}", project_a.id, field.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "enabled": false }))
        .await
        .assert_ok();

    let fields_a_after = CustomFieldService::applicable_fields(org_id, project_a.id, task_type.id).await?;
    let fields_b_after = CustomFieldService::applicable_fields(org_id, project_b.id, task_type.id).await?;
    assert!(!fields_a_after.iter().any(|f| f.id == field.id));
    assert!(fields_b_after.iter().any(|f| f.id == field.id));

    // Re-enable on Project A
    app.patch(format!("/projects/{}/fields/{}", project_a.id, field.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "enabled": true }))
        .await
        .assert_ok();

    let fields_a_final = CustomFieldService::applicable_fields(org_id, project_a.id, task_type.id).await?;
    assert!(fields_a_final.iter().any(|f| f.id == field.id));
    Ok(())
}
