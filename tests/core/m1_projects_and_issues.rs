use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    ActivityAction, DefaultAssignee, GranteeType, Issue, IssueActivity, IssueKeyRedirect, IssueType, OrgRole,
    OrganizationMember, PermissionScheme, PermissionSchemeGrant, Priority, Project, ProjectCategory, ProjectPermission,
    ProjectRole, ProjectRoleAssignment, ProjectTemplate, Status, SubjectType, Team, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn project_categories_custom_issue_types_and_archive_restore_work(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Acme M1", Some("acme-m1")).await?;

    // Create category and custom issue type
    app.post("/organizations/project-categories")
        .acting_as(&owner)
        .json(json!({ "name": "Core Infrastructure", "description": "Platform services" }))
        .await
        .assert_redirect();

    let category = ProjectCategory::first_where(
        ProjectCategory::organization_id.eq(org.id) & ProjectCategory::name.eq("Core Infrastructure"),
    )
    .await?
    .expect("category created");

    app.post("/organizations/issue-types")
        .acting_as(&owner)
        .json(json!({
            "name": "Incident",
            "hierarchy_level": 1,
            "is_subtask": false,
            "color": "#C9372C",
        }))
        .await
        .assert_redirect();

    let incident_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("incident"))
        .await?
        .expect("custom issue type created");
    assert!(!incident_type.is_system);

    // Create Kanban project with category & ProjectLead default assignee
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": "INFRA",
            "name": "Infrastructure",
            "template": "kanban",
            "default_assignee": "project_lead",
            "category_id": category.id,
        }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("INFRA"))
        .await?
        .expect("project created");
    assert_eq!(project.template, ProjectTemplate::Kanban);
    assert_eq!(project.default_assignee, DefaultAssignee::ProjectLead);
    assert_eq!(project.category_id, Some(category.id));

    // Archive project -> hidden from quick search / navProjects
    app.post(format!("/projects/{}/archive", project.id))
        .acting_as(&owner)
        .await
        .assert_redirect();

    let archived = Project::find_or_fail(project.id).await?;
    assert!(archived.is_archived());
    assert_eq!(archived.archived_by, Some(owner.id));

    let quick = app
        .get("/search/quick?q=INFRA")
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(quick["projects"].as_array().unwrap().len(), 0);

    // Restore project
    app.delete(format!("/projects/{}/archive", project.id))
        .acting_as(&owner)
        .await
        .assert_redirect();

    let restored = Project::find_or_fail(project.id).await?;
    assert!(!restored.is_archived());

    let quick_after = app
        .get("/search/quick?q=INFRA")
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(quick_after["projects"].as_array().unwrap().len(), 1);

    Ok(())
}

#[laravel::test]
async fn atomic_issue_keys_hierarchy_activity_history_and_move_redirects_work(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let teammate = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Orion Workspace", Some("orion-ws")).await?;
    create_organization_with_defaults(&outsider, "Other Workspace", Some("other-ws")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: teammate.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let team = create!(Team {
        organization_id: org.id,
        name: "Core Backend",
        handle: "team-core",
        avatar_color: "#0C66E4",
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "ORION", "name": "Orion Core", "template": "scrum" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DEST", "name": "Destination", "template": "kanban" }))
        .await
        .assert_redirect();

    let orion = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("ORION"))
        .await?
        .unwrap();
    let dest = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DEST"))
        .await?
        .unwrap();

    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let story_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("story"))
        .await?
        .unwrap();
    let subtask_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("sub-task"))
        .await?
        .unwrap();
    let high_prio = Priority::first_where(Priority::organization_id.eq(org.id) & Priority::slug.eq("high"))
        .await?
        .unwrap();
    let in_progress = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();

    // 1. Create Epic -> ORION-1
    let epic_res = app
        .post(format!("/projects/{}/issues", orion.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": epic_type.id,
            "summary": "Platform Q1 Epic",
            "priority_id": high_prio.id,
            "story_points": 13.0,
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(epic_res["key"], "ORION-1");
    let epic_id = epic_res["id"].as_u64().unwrap();

    // 2. Create Story under Epic -> ORION-2
    let story_res = app
        .post(format!("/projects/{}/issues", orion.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Build issue detail view",
            "epic_id": epic_id,
            "assignee_id": teammate.id,
            "team_id": team.id,
            "labels": ["frontend", "m1"],
            "original_estimate": "1d 2h",
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(story_res["key"], "ORION-2");
    let story_id = story_res["id"].as_u64().unwrap();
    let story = Issue::find_or_fail(story_id).await?;
    assert_eq!(story.epic_id, Some(epic_id));
    assert_eq!(story.original_estimate_minutes, Some(600));

    // Verify creation baseline issue_activities rows exist (created + status_id + priority_id + assignee_id)
    let activities = IssueActivity::query()
        .filter(IssueActivity::issue_id.eq(story.id))
        .get()
        .await?;
    assert!(
        activities
            .iter()
            .any(|a| a.action == ActivityAction::Created && a.field_name.is_none())
    );
    assert!(activities.iter().any(|a| a.field_name.as_deref() == Some("status_id")));
    assert!(
        activities
            .iter()
            .any(|a| a.field_name.as_deref() == Some("priority_id"))
    );
    assert!(
        activities
            .iter()
            .any(|a| a.field_name.as_deref() == Some("assignee_id"))
    );

    // 3. Sub-task without parent is rejected; with Story parent succeeds -> ORION-3
    app.post(format!("/projects/{}/issues", orion.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": subtask_type.id,
            "summary": "Orphan subtask",
        }))
        .await
        .assert_unprocessable();

    let sub_res = app
        .post(format!("/projects/{}/issues", orion.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": subtask_type.id,
            "summary": "Wire presence bar",
            "parent_id": story_id,
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(sub_res["key"], "ORION-3");
    let sub = Issue::find_or_fail(sub_res["id"].as_u64().unwrap()).await?;
    assert_eq!(sub.parent_id, Some(story_id));
    assert_eq!(sub.epic_id, Some(epic_id));

    // 4. Update Story fields and verify IssueActivity + /browse/ORION-2 + /issues/preview/ORION-2
    app.patch(format!("/issues/{}", story.id))
        .acting_as(&owner)
        .json(json!({
            "summary": "Build real-time issue detail view",
            "status_id": in_progress.id,
            "story_points": 8.0,
        }))
        .await
        .assert_ok();

    let updated_story = Issue::find_or_fail(story.id).await?;
    assert_eq!(updated_story.status_id, in_progress.id);
    assert_eq!(updated_story.story_points, Some(8.0));

    let preview = app
        .get("/issues/preview/ORION-2")
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(preview["key"], "ORION-2");
    assert_eq!(preview["summary"], "Build real-time issue detail view");

    // Cross-org outsider gets 404 on /browse and /issues/preview
    app.get("/browse/ORION-2").acting_as(&outsider).await.assert_not_found();
    app.get("/issues/preview/ORION-2")
        .acting_as(&outsider)
        .await
        .assert_not_found();

    // 5. Mentions search returns users and @team-... teams
    let mentions = app
        .get("/mentions/search?q=team-core")
        .acting_as(&owner)
        .await
        .assert_ok()
        .json();
    assert_eq!(mentions["teams"].as_array().unwrap().len(), 1);
    assert_eq!(mentions["teams"][0]["handle"], "team-core");

    // 6. A story with a sub-task stays put: moving it would leave the sub-task behind in ORION
    app.post(format!("/issues/{}/move", story.id))
        .acting_as(&owner)
        .json(json!({ "target_project_id": dest.id }))
        .await
        .assert_invalid(&["target_project_id"]);
    assert_eq!(Issue::find_or_fail(story.id).await?.key, "ORION-2");
    assert_eq!(Issue::find_or_fail(sub.id).await?.parent_id, Some(story_id));

    // 7. Move a story without sub-tasks ORION-4 -> DEST-1 and verify /browse/ORION-4 redirects to /browse/DEST-1
    let movable = app
        .post(format!("/projects/{}/issues", orion.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": story_type.id,
            "summary": "Move between projects",
            "epic_id": epic_id,
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(movable["key"], "ORION-4");
    let movable_id = movable["id"].as_u64().unwrap();
    let move_res = app
        .post(format!("/issues/{movable_id}/move"))
        .acting_as(&owner)
        .json(json!({ "target_project_id": dest.id }))
        .await
        .assert_ok()
        .json();
    assert_eq!(move_res["key"], "DEST-1");

    app.get("/browse/ORION-4")
        .acting_as(&owner)
        .await
        .assert_redirect_to("/browse/DEST-1");

    let redir = IssueKeyRedirect::first_where(
        IssueKeyRedirect::organization_id.eq(org.id) & IssueKeyRedirect::old_key.eq("ORION-4"),
    )
    .await?
    .expect("redirect exists");
    assert_eq!(redir.issue_id, movable_id);

    // Move back DEST-1 -> ORION-5 and verify both DEST-1 and ORION-4 resolve to ORION-5 cleanly
    let move_back = app
        .post(format!("/issues/{movable_id}/move"))
        .acting_as(&owner)
        .json(json!({ "target_project_id": orion.id }))
        .await
        .assert_ok()
        .json();
    assert_eq!(move_back["key"], "ORION-5");

    app.get("/browse/DEST-1")
        .acting_as(&owner)
        .await
        .assert_redirect_to("/browse/ORION-5");
    app.get("/browse/ORION-4")
        .acting_as(&owner)
        .await
        .assert_redirect_to("/browse/ORION-5");

    Ok(())
}

#[laravel::test]
async fn issue_preview_and_creation_enforce_permission_scheme_403(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Strict Org", Some("strict-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Viewer Only",
        is_default: false,
    })
    .await?;
    let viewer_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();
    create!(PermissionSchemeGrant {
        permission_scheme_id: scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::ProjectRole,
        grantee_id: Some(viewer_role.id),
    })
    .await?;

    let project = create!(Project {
        organization_id: org.id,
        key: "LOCK",
        name: "Locked",
        template: ProjectTemplate::Scrum,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: scheme.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewer_role.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    // Member without create_issues gets 403
    app.post(format!("/projects/{}/issues", project.id))
        .acting_as(&member)
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Unauthorized create",
        }))
        .await
        .assert_forbidden();

    // Owner creates LOCK-1, member can browse preview, cannot edit (403)
    let created = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Owner issue",
        }))
        .await
        .assert_created()
        .json();
    let issue_id = created["id"].as_u64().unwrap();

    app.get("/issues/preview/LOCK-1").acting_as(&member).await.assert_ok();
    app.patch(format!("/issues/{issue_id}"))
        .acting_as(&member)
        .json(json!({ "summary": "Should fail" }))
        .await
        .assert_forbidden();

    Ok(())
}
