use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Component, DefaultAssignee, GranteeType, Issue, IssueChecklistItem, IssueSecurityLevel, IssueSecurityLevelMember,
    IssueSecurityScheme, IssueType, OrgRole, OrganizationMember, PermissionScheme, PermissionSchemeGrant, Project,
    ProjectForm, ProjectPermission, SecurityMemberType, Sprint, SprintState, Status, Team, User, WorkflowTransition,
};
use laravel::model::{create, update};
use laravel::testing::prelude::*;

#[laravel::test]
async fn user_subtasks_require_visible_same_project_parent_and_inherit_security(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Subtask security", None).await?;
    for key in ["PAR", "OTH"] {
        app.post("/projects")
            .acting_as(&owner)
            .json(json!({"key": key, "name": format!("{key} Project"), "template": "scrum"}))
            .await
            .assert_redirect();
    }
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("PAR"))
        .await?
        .unwrap();
    let mut other = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("OTH"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let subtask = IssueType::subtask_for_project(&project).await?.unwrap();
    let web_url = format!("/projects/{}/issues", project.id);
    let parent_response = app
        .post(&web_url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": task.id, "summary": "Restricted parent"}))
        .await
        .assert_created()
        .json();
    let mut parent = Issue::find_or_fail(parent_response["id"].as_u64().unwrap()).await?;
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Parent security"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Restricted"
    })
    .await?;
    let alternate = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Another level"
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    update!(parent {
        security_level_id: Some(level.id)
    })
    .await?;
    let parent_id = parent.id;
    let token_response = app
        .post("/profile/api-tokens")
        .acting_as(&owner)
        .json(json!({"name":"Subtask security", "scopes":["write:issues"]}))
        .await
        .assert_created()
        .json();
    let token = token_response["plaintext_token"].as_str().unwrap();
    let payload =
        json!({"project_id": project.id, "issue_type_id": subtask.id, "parent_id": parent_id, "summary":"New child"});
    app.post(&web_url)
        .acting_as(&owner)
        .json(payload.clone())
        .await
        .assert_not_found();
    app.post("/api/v1/issues")
        .token(token)
        .json(payload.clone())
        .await
        .assert_not_found();

    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;
    app.post(format!("/projects/{}/issues", other.id))
        .acting_as(&owner)
        .json(payload.clone())
        .await
        .assert_not_found();
    let mut conflicting = payload.clone();
    conflicting["security_level_id"] = json!(alternate.id);
    app.post(&web_url)
        .acting_as(&owner)
        .json(conflicting)
        .await
        .assert_unprocessable();
    let web_child = app
        .post(&web_url)
        .acting_as(&owner)
        .json(payload.clone())
        .await
        .assert_created()
        .json();
    let api_child = app
        .post("/api/v1/issues")
        .token(token)
        .json(payload.clone())
        .await
        .assert_created()
        .json();
    let item = create!(IssueChecklistItem {
        issue_id: parent_id,
        title: "Convert securely"
    })
    .await?;
    let converted = app
        .post(format!("/issues/{parent_id}/checklists/{}/convert", item.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_created()
        .json();
    for child in [&web_child, &api_child, &converted["subtask"]] {
        let child = Issue::find_or_fail(child["id"].as_u64().unwrap()).await?;
        assert_eq!(child.parent_id, Some(parent_id));
        assert_eq!(child.security_level_id, Some(level.id));
    }

    let convert_url = format!("/issues/{parent_id}/checklists/{}/convert", item.id);
    app.post(&convert_url)
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_unprocessable();
    let rollback_item = create!(IssueChecklistItem {
        issue_id: parent_id,
        title: "Rollback conversion"
    })
    .await?;
    let before_counter = Project::find_or_fail(project.id).await?.issue_counter;
    laravel::db::query!("ALTER TABLE issue_checklist_items ADD CONSTRAINT test_reject_conversion CHECK (converted_issue_id IS NULL) NOT VALID")
        .statement().await?;
    app.post(format!("/issues/{parent_id}/checklists/{}/convert", rollback_item.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_status(500);
    laravel::db::query!("ALTER TABLE issue_checklist_items DROP CONSTRAINT test_reject_conversion")
        .statement()
        .await?;
    assert_eq!(Project::find_or_fail(project.id).await?.issue_counter, before_counter);
    assert!(
        IssueChecklistItem::find_or_fail(rollback_item.id)
            .await?
            .converted_issue_id
            .is_none()
    );
    assert_eq!(
        Issue::query().filter(Issue::parent_id.eq(parent_id)).get().await?.len(),
        3
    );

    let child_id = web_child["id"].as_u64().unwrap();
    let patch_url = format!("/issues/{child_id}");
    let target_status = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    let before = Issue::find_or_fail(child_id).await?;
    let api_patch_url = format!("/api/v1/issues/{}", before.key);
    let transition_url = format!("{api_patch_url}/transitions");
    app.patch(&patch_url)
        .acting_as(&owner)
        .json(json!({"security_level_id": null}))
        .await
        .assert_unprocessable();
    app.patch(format!("/issues/{parent_id}"))
        .acting_as(&owner)
        .json(json!({"security_level_id": alternate.id}))
        .await
        .assert_unprocessable();
    app.post(&transition_url)
        .token(token)
        .json(json!({"to_status_id": target_status.id, "fields": {"security_level_id": null}}))
        .await
        .assert_unprocessable();

    let mut hidden_parent_id = None;
    let mut allowed_parent_id = None;
    for (project_id, security_level_id, deleted) in [
        (other.id, None, false),
        (project.id, Some(alternate.id), false),
        (project.id, None, true),
        (project.id, Some(level.id), false),
    ] {
        let target = app
            .post(format!("/projects/{project_id}/issues"))
            .acting_as(&owner)
            .json(json!({"issue_type_id": task.id, "summary": "Target parent", "security_level_id": security_level_id}))
            .await
            .assert_created()
            .json();
        let target_id = target["id"].as_u64().unwrap();
        if deleted {
            let mut target = Issue::find_or_fail(target_id).await?;
            update!(target {
                deleted_at: Some(laravel::now())
            })
            .await?;
        }
        if security_level_id == Some(level.id) {
            allowed_parent_id = Some(target_id);
            continue;
        }
        if security_level_id == Some(alternate.id) {
            hidden_parent_id = Some(target_id);
        }
        app.patch(&patch_url)
            .acting_as(&owner)
            .json(json!({"parent_id": target_id}))
            .await
            .assert_not_found();
        app.post(&transition_url)
            .token(token)
            .json(json!({"to_status_id": target_status.id, "fields": {"parent_id": target_id}}))
            .await
            .assert_not_found();
        app.patch(&api_patch_url)
            .token(token)
            .json(json!({"parent_id": target_id}))
            .await
            .assert_not_found();
    }
    create!(IssueSecurityLevelMember {
        issue_security_level_id: alternate.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;
    let different_level_parent_id = hidden_parent_id.unwrap();
    app.patch(&patch_url)
        .acting_as(&owner)
        .json(json!({"parent_id": different_level_parent_id}))
        .await
        .assert_unprocessable();
    app.patch(&patch_url)
        .acting_as(&owner)
        .json(json!({
            "start_date": "2026-12-13",
            "status_id": target_status.id,
            "custom_fields": {"parent_id": different_level_parent_id}
        }))
        .await
        .assert_unprocessable();
    app.post(&transition_url)
        .token(token)
        .json(json!({"to_status_id": target_status.id, "fields": {"parent_id": different_level_parent_id}}))
        .await
        .assert_unprocessable();
    let unchanged = Issue::find_or_fail(child_id).await?;
    assert_eq!(unchanged.parent_id, Some(parent_id));
    assert_eq!(unchanged.security_level_id, Some(level.id));
    assert_eq!(unchanged.status_id, before.status_id);
    assert_eq!(unchanged.start_date, before.start_date);
    app.post(&transition_url)
        .token(token)
        .json(json!({"to_status_id": target_status.id, "fields": {"parent_id": allowed_parent_id}}))
        .await
        .assert_ok();
    let reparented = Issue::find_or_fail(child_id).await?;
    assert_eq!(reparented.parent_id, allowed_parent_id);
    assert_eq!(reparented.security_level_id, Some(level.id));
    assert_eq!(reparented.status_id, target_status.id);

    update!(other {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    let counter = Project::find_or_fail(other.id).await?.issue_counter;
    for id in [parent_id, child_id] {
        app.post(format!("/issues/{id}/move"))
            .acting_as(&owner)
            .json(json!({"target_project_id": other.id}))
            .await
            .assert_unprocessable();
    }
    let bulk_move: serde_json::Value = app
        .post("/issues/bulk")
        .acting_as(&owner)
        .json(json!({"operation": "move", "issue_ids": [parent_id, child_id], "move": {"target_project_id": other.id}}))
        .await
        .assert_ok()
        .json();
    assert_eq!(bulk_move["failed"].as_array().unwrap().len(), 2);
    assert_eq!(Project::find_or_fail(other.id).await?.issue_counter, counter);
    let still_child = Issue::find_or_fail(child_id).await?;
    assert_eq!(
        (
            still_child.project_id,
            still_child.parent_id,
            still_child.security_level_id
        ),
        (project.id, allowed_parent_id, Some(level.id))
    );

    let mut trashed_child = Issue::find_or_fail(api_child["id"].as_u64().unwrap()).await?;
    update!(trashed_child {
        archived_at: Some(laravel::now()),
        security_level_id: None
    })
    .await?;
    app.delete(format!("/issues/{}/archive", trashed_child.id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_unprocessable();
    assert!(Issue::find_or_fail(trashed_child.id).await?.archived_at.is_some());
    update!(trashed_child { archived_at: None }).await?;
    update!(trashed_child {
        deleted_at: Some(laravel::now()),
        security_level_id: None
    })
    .await?;
    let restore_url = format!("/projects/{}/trash/restore", project.id);
    let restore_payload = json!({"kind": "issue", "id": trashed_child.id});
    app.post(&restore_url)
        .acting_as(&owner)
        .json(restore_payload.clone())
        .await
        .assert_unprocessable();
    assert!(Issue::find_or_fail(trashed_child.id).await?.is_deleted());
    update!(trashed_child {
        security_level_id: Some(level.id)
    })
    .await?;
    app.post(&restore_url)
        .acting_as(&owner)
        .json(restore_payload.clone())
        .await
        .assert_ok();
    assert!(!Issue::find_or_fail(trashed_child.id).await?.is_deleted());

    update!(trashed_child {
        deleted_at: Some(laravel::now())
    })
    .await?;
    update!(parent {
        deleted_at: Some(laravel::now())
    })
    .await?;
    app.post(&restore_url)
        .acting_as(&owner)
        .json(restore_payload)
        .await
        .assert_not_found();
    assert!(Issue::find_or_fail(trashed_child.id).await?.is_deleted());
    app.post(&web_url)
        .acting_as(&owner)
        .json(payload)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn standard_issue_links_require_visible_epics_but_allow_cross_project_links(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Epic visibility", None).await?;
    for key in ["WORK", "EPIC"] {
        app.post("/projects")
            .acting_as(&owner)
            .json(json!({"key": key, "name": format!("{key} Project"), "template": "scrum"}))
            .await
            .assert_redirect();
    }
    let work = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("WORK"))
        .await?
        .unwrap();
    let mut epic_project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("EPIC"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Epic security"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Hidden epic"
    })
    .await?;
    update!(epic_project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;
    let mut epics = Vec::new();
    for security in [None, Some(level.id), None, None] {
        let response = app
            .post(format!("/projects/{}/issues", epic_project.id))
            .acting_as(&owner)
            .json(json!({"issue_type_id": epic_type.id, "summary": "Epic", "security_level_id": security}))
            .await
            .assert_created()
            .json();
        epics.push(response["id"].as_u64().unwrap());
    }
    let [visible, hidden, deleted, next_visible]: [u64; 4] = epics.try_into().unwrap();
    let mut deleted_epic = Issue::find_or_fail(deleted).await?;
    update!(deleted_epic {
        deleted_at: Some(laravel::now())
    })
    .await?;
    let create_url = format!("/projects/{}/issues", work.id);
    let payload = |parent| json!({"project_id": work.id, "issue_type_id": task.id, "summary": "Standard task", "parent_id": parent});
    let token_response = app
        .post("/profile/api-tokens")
        .acting_as(&owner)
        .json(json!({"name": "Epic links", "scopes": ["write:issues"]}))
        .await
        .assert_created()
        .json();
    let token = token_response["plaintext_token"].as_str().unwrap();
    let response = app
        .post(&create_url)
        .acting_as(&owner)
        .json(payload(visible))
        .await
        .assert_created()
        .json();
    let issue = Issue::find_or_fail(response["id"].as_u64().unwrap()).await?;
    assert_eq!((issue.parent_id, issue.epic_id), (Some(visible), Some(visible)));
    let web_url = format!("/issues/{}", issue.id);
    let api_url = format!("/api/v1/issues/{}", issue.key);
    let status = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    for target in [hidden, deleted] {
        app.post(&create_url)
            .acting_as(&owner)
            .json(payload(target))
            .await
            .assert_not_found();
        app.post("/api/v1/issues")
            .token(token)
            .json(payload(target))
            .await
            .assert_not_found();
        app.patch(&web_url)
            .acting_as(&owner)
            .json(json!({"parent_id": target}))
            .await
            .assert_not_found();
        app.patch(&api_url)
            .token(token)
            .json(json!({"epic_id": target}))
            .await
            .assert_not_found();
        app.post(format!("{api_url}/transitions"))
            .token(token)
            .json(json!({"to_status_id": status.id, "fields": {"parent_id": target}}))
            .await
            .assert_not_found();
    }
    app.post(format!("/issues/{visible}/move"))
        .acting_as(&owner)
        .json(json!({"target_project_id": work.id, "issue_type_id": task.id}))
        .await
        .assert_unprocessable();
    let subtask_type = IssueType::subtask_for_project(&epic_project).await?.unwrap();
    app.post(format!("{web_url}/move"))
        .acting_as(&owner)
        .json(json!({"target_project_id": epic_project.id, "issue_type_id": subtask_type.id}))
        .await
        .assert_unprocessable();
    let unchanged = Issue::find_or_fail(issue.id).await?;
    assert_eq!(
        (unchanged.parent_id, unchanged.epic_id, unchanged.status_id),
        (Some(visible), Some(visible), issue.status_id)
    );
    let subtask_type = IssueType::subtask_for_project(&work).await?.unwrap();
    let child = app
        .post(&create_url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": subtask_type.id, "summary": "Inherits parent Epic", "parent_id": issue.id}))
        .await
        .assert_created()
        .json();
    let child_id = child["id"].as_u64().unwrap();
    assert_eq!(Issue::find_or_fail(child_id).await?.epic_id, Some(visible));

    app.post(format!("{api_url}/transitions"))
        .token(token)
        .json(json!({"to_status_id": status.id, "fields": {"parent_id": next_visible}}))
        .await
        .assert_ok();
    let linked = Issue::find_or_fail(issue.id).await?;
    assert_eq!(
        (linked.parent_id, linked.epic_id),
        (Some(next_visible), Some(next_visible))
    );
    let child = Issue::find_or_fail(child_id).await?;
    assert_eq!((child.parent_id, child.epic_id), (Some(issue.id), Some(next_visible)));
    app.patch(&web_url)
        .acting_as(&owner)
        .json(json!({"parent_id": visible}))
        .await
        .assert_ok();
    let linked = Issue::find_or_fail(issue.id).await?;
    assert_eq!((linked.parent_id, linked.epic_id), (Some(visible), Some(visible)));
    let child = Issue::find_or_fail(child_id).await?;
    assert_eq!((child.parent_id, child.epic_id), (Some(issue.id), Some(visible)));

    let epic_url = format!("/issues/{visible}");
    app.patch(&epic_url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": task.id}))
        .await
        .assert_unprocessable()
        .assert_invalid(&["issue_type_id"]);
    assert_eq!(Issue::find_or_fail(visible).await?.issue_type_id, epic_type.id);

    app.patch(&web_url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": epic_type.id}))
        .await
        .assert_unprocessable()
        .assert_invalid(&["issue_type_id"]);
    let linked = Issue::find_or_fail(issue.id).await?;
    assert_eq!(linked.issue_type_id, task.id);
    assert_eq!((linked.parent_id, linked.epic_id), (Some(visible), Some(visible)));

    app.patch(&web_url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": epic_type.id, "epic_id": null}))
        .await
        .assert_ok();
    let promoted = Issue::find_or_fail(issue.id).await?;
    assert_eq!(promoted.issue_type_id, epic_type.id);
    assert_eq!((promoted.parent_id, promoted.epic_id), (None, None));
    let child = Issue::find_or_fail(child_id).await?;
    assert_eq!((child.parent_id, child.epic_id), (Some(issue.id), None));

    app.patch(&epic_url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": task.id}))
        .await
        .assert_ok();
    assert_eq!(Issue::find_or_fail(visible).await?.issue_type_id, task.id);
    Ok(())
}

#[laravel::test]
async fn recovered_subtasks_use_the_parents_current_epic(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Recover subtask hierarchy", None).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key": "REC", "name": "Recover subtask hierarchy", "template": "scrum"}))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("REC"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let epic = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let subtask = IssueType::subtask_for_project(&project).await?.unwrap();
    let create_url = format!("/projects/{}/issues", project.id);

    let mut epics = Vec::new();
    for summary in ["Original epic", "New epic"] {
        let response = app
            .post(&create_url)
            .acting_as(&owner)
            .json(json!({"issue_type_id": epic.id, "summary": summary}))
            .await
            .assert_created()
            .json();
        epics.push(response["id"].as_u64().unwrap());
    }
    let original_epic = epics[0];
    let next_epic = epics[1];
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Recover subtask Epic security"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Restricted Epic"
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id)
    })
    .await?;

    for archive in [false, true] {
        let parent = app
            .post(&create_url)
            .acting_as(&owner)
            .json(json!({"issue_type_id": task.id, "summary": "Parent task", "epic_id": original_epic}))
            .await
            .assert_created()
            .json();
        let parent_id = parent["id"].as_u64().unwrap();
        let parent_url = format!("/issues/{parent_id}");
        let child = app
            .post(&create_url)
            .acting_as(&owner)
            .json(json!({"issue_type_id": subtask.id, "summary": "Child sub-task", "parent_id": parent_id}))
            .await
            .assert_created()
            .json();
        let child_id = child["id"].as_u64().unwrap();
        assert_eq!(Issue::find_or_fail(child_id).await?.epic_id, Some(original_epic));
        let archive_url = format!("/issues/{child_id}/archive");
        if archive {
            app.post(&archive_url)
                .acting_as(&owner)
                .header("accept", "application/json")
                .await
                .assert_ok();
        } else {
            app.delete(format!("/issues/{child_id}"))
                .acting_as(&owner)
                .header("accept", "application/json")
                .await
                .assert_ok();
        }

        let new_epic = (!archive).then_some(next_epic);
        app.patch(&parent_url)
            .acting_as(&owner)
            .json(json!({"epic_id": new_epic}))
            .await
            .assert_ok();
        assert_eq!(Issue::find_or_fail(child_id).await?.epic_id, Some(original_epic));
        if archive {
            app.delete(&archive_url)
                .acting_as(&owner)
                .header("accept", "application/json")
                .await
                .assert_ok();
        } else {
            let restore_url = format!("/projects/{}/trash/restore", project.id);
            let payload = json!({"kind": "issue", "id": child_id});
            let mut target_epic = Issue::find_or_fail(next_epic).await?;
            update!(target_epic {
                security_level_id: Some(level.id)
            })
            .await?;
            app.post(&restore_url)
                .acting_as(&owner)
                .json(payload.clone())
                .await
                .assert_not_found();
            let unchanged = Issue::find_or_fail(child_id).await?;
            assert!(unchanged.is_deleted());
            assert_eq!(unchanged.epic_id, Some(original_epic));

            update!(target_epic {
                security_level_id: None
            })
            .await?;
            app.post(&restore_url).acting_as(&owner).json(payload).await.assert_ok();
        }
        let restored = Issue::find_or_fail(child_id).await?;
        assert!(!restored.is_deleted() && restored.archived_at.is_none());
        assert_eq!((restored.parent_id, restored.epic_id), (Some(parent_id), new_epic));
    }
    Ok(())
}

#[laravel::test]
async fn issue_cannot_be_created_or_moved_into_a_closed_sprint(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Issue sprint membership", None).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key": "SPR", "name": "Sprint Membership", "template": "scrum"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("SPR"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let sprint = create!(Sprint {
        project_id: project.id,
        name: "Closed Sprint",
        state: SprintState::Closed,
        position: 1,
    })
    .await?;
    let url = format!("/projects/{}/issues", project.id);
    let failure = app
        .post(&url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": task.id, "summary": "Cannot create", "sprint_id": sprint.id}))
        .await
        .assert_unprocessable()
        .json();
    assert_eq!(
        failure["errors"]["sprint_id"][0],
        "Cannot create issues in a closed sprint."
    );
    assert_eq!(
        Project::find_or_fail(project.id).await?.issue_counter,
        project.issue_counter
    );
    assert!(!Issue::query().filter(Issue::project_id.eq(project.id)).exists().await?);

    let body = app
        .post(&url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": task.id, "summary": "Backlog issue"}))
        .await
        .assert_created()
        .json();
    let issue_id = body["id"].as_u64().unwrap();
    app.patch(format!("/issues/{issue_id}"))
        .acting_as(&owner)
        .json(json!({"sprint_id": sprint.id, "summary": "Cannot move"}))
        .await
        .assert_unprocessable();
    let saved = Issue::find_or_fail(issue_id).await?;
    assert_eq!(saved.sprint_id, None);
    assert_eq!(saved.summary, "Backlog issue");

    let other = app
        .post(&url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": task.id, "summary": "Second issue"}))
        .await
        .assert_created()
        .json();
    let other_id = other["id"].as_u64().unwrap();
    app.patch(format!("/issues/{issue_id}/rank"))
        .acting_as(&owner)
        .json(json!({"prev_issue_id": other_id}))
        .await
        .assert_ok();
    let reordered = Issue::find_or_fail(issue_id).await?;
    assert!(reordered.rank > Issue::find_or_fail(other_id).await?.rank);
    let appended = app
        .post(&url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": task.id, "summary": "Appended issue"}))
        .await
        .assert_created()
        .json();
    let appended_issue = Issue::find_or_fail(appended["id"].as_u64().unwrap()).await?;
    assert!(appended_issue.rank > reordered.rank);
    Ok(())
}

#[laravel::test]
async fn issue_creation_requires_permissions_for_user_selected_assignment_and_sprint(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let creator = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Issue creation permissions", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: creator.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Create only"
    })
    .await?;
    for permission in [ProjectPermission::BrowseProjects, ProjectPermission::CreateIssues] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission,
            grantee_type: GranteeType::AnyLoggedIn,
        })
        .await?;
    }
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": "NEW", "name": "Create Issue", "template": "scrum", "default_assignee": "project_lead",
            "permission_scheme_id": scheme.id, "lead_id": owner.id,
        }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("NEW"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let sprint = create!(Sprint {
        project_id: project.id,
        name: "Open Sprint",
        state: SprintState::Future,
        position: 1,
    })
    .await?;
    let web_url = format!("/projects/{}/issues", project.id);
    let token_response = app
        .post("/profile/api-tokens")
        .acting_as(&creator)
        .json(json!({"name": "Issue creation", "project_ids": [project.id], "scopes": ["write:issues"]}))
        .await
        .assert_created()
        .json();
    let token = token_response["plaintext_token"].as_str().unwrap();
    for (field, value) in [("assignee_id", owner.id), ("sprint_id", sprint.id)] {
        let payload = json!({
            "project_id": project.id, "issue_type_id": task.id, "summary": "Denied",
            (field): value,
        });
        app.post(&web_url)
            .acting_as(&creator)
            .json(payload.clone())
            .await
            .assert_forbidden();
        app.post("/api/v1/issues")
            .token(token)
            .json(payload)
            .await
            .assert_forbidden();
    }
    assert_eq!(
        Project::find_or_fail(project.id).await?.issue_counter,
        project.issue_counter
    );
    let created = app
        .post(&web_url)
        .acting_as(&creator)
        .json(json!({"issue_type_id": task.id, "summary": "Uses project default"}))
        .await
        .assert_created()
        .json();
    let defaulted = Issue::find_or_fail(created["id"].as_u64().unwrap()).await?;
    assert_eq!(defaulted.assignee_id, Some(owner.id));

    let form = create!(ProjectForm {
        organization_id: org.id,
        project_id: project.id,
        created_by: owner.id,
        issue_type_id: task.id,
        title: "Issue Intake",
        slug: "issue-intake",
        public_token: "test-issue-intake",
        internal_enabled: true,
        is_active: true,
        fields_config: json!([
            {"id": "summary", "source": "standard", "field_key": "summary", "label": "Summary", "required": true, "order": 0},
            {"id": "assignee", "source": "standard", "field_key": "assignee_id", "label": "Assignee", "default_value": owner.id, "order": 1},
        ]),
    })
    .await?;
    let form_url = format!("/projects/{}/forms/{}/submit", project.id, form.id);
    app.post(&form_url)
        .acting_as(&creator)
        .json(json!({"summary": "Overrides form default", "assignee_id": creator.id}))
        .await
        .assert_forbidden();
    for payload in [
        json!({"summary": "Uses omitted form default"}),
        json!({"summary": "Keeps prefilled form default", "assignee_id": owner.id.to_string()}),
    ] {
        let submitted = app
            .post(&form_url)
            .acting_as(&creator)
            .json(payload)
            .await
            .assert_created()
            .json();
        let submitted_issue = Issue::find_or_fail(submitted["issue"]["id"].as_u64().unwrap()).await?;
        assert_eq!(submitted_issue.assignee_id, Some(owner.id));
    }

    let parent = app
        .post(&web_url)
        .acting_as(&owner)
        .json(json!({"issue_type_id": task.id, "summary": "Sprint parent", "sprint_id": sprint.id}))
        .await
        .assert_created()
        .json();
    let parent_id = parent["id"].as_u64().unwrap();
    let subtasks_url = format!("/api/v1/issues/{parent_id}/subtasks");
    let child = app
        .post(&subtasks_url)
        .token(token)
        .json(json!({"summary": "Inherits parent sprint"}))
        .await
        .assert_created()
        .json();
    assert_eq!(child["sprint_id"], sprint.id);
    assert_eq!(child["parent_id"], parent_id);
    app.post(&subtasks_url)
        .token(token)
        .json(json!({"summary": "Explicit child assignee", "assignee_id": creator.id}))
        .await
        .assert_forbidden();

    for permission in [ProjectPermission::EditIssues, ProjectPermission::TransitionIssues] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission,
            grantee_type: GranteeType::AnyLoggedIn,
        })
        .await?;
    }
    let in_progress = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    let mut transition = WorkflowTransition::first_where(WorkflowTransition::to_status_id.eq(in_progress.id))
        .await?
        .unwrap();
    let team = create!(Team {
        organization_id: org.id,
        name: "Delivery",
        handle: "delivery"
    })
    .await?;
    let patch_url = format!("/issues/{}", defaulted.id);
    for fields in [
        json!({"assignee_id": creator.id.to_string()}),
        json!({"team_id": team.id}),
    ] {
        app.patch(&patch_url)
            .acting_as(&creator)
            .json(json!({"status_id": in_progress.id, "custom_fields": fields.clone()}))
            .await
            .assert_forbidden();
        let bulk = app
            .post("/issues/bulk")
            .acting_as(&creator)
            .json(json!({"operation": "transition", "issue_ids": [defaulted.id],
                "transition": {"to_status_id": in_progress.id, "fields": fields}}))
            .await
            .assert_ok()
            .json();
        assert_eq!(bulk["succeeded_ids"], json!([]));
        assert_eq!(
            bulk["failed"][0]["error"],
            "You do not have permission to assign this issue."
        );
    }
    app.post(format!("/api/v1/issues/{}/transitions", defaulted.id))
        .token(token)
        .json(json!({"to_status_id": in_progress.id, "assignee_id": creator.id}))
        .await
        .assert_forbidden();
    let unchanged = Issue::find_or_fail(defaulted.id).await?;
    assert_eq!(unchanged.status_id, defaulted.status_id);
    assert_eq!(unchanged.assignee_id, Some(owner.id));
    assert_eq!(unchanged.team_id, None);
    update!(transition {
        post_functions: json!([{"type": "assign_to_current_user"}])
    })
    .await?;
    app.patch(&patch_url)
        .acting_as(&creator)
        .json(json!({"status_id": in_progress.id}))
        .await
        .assert_ok();
    assert_eq!(Issue::find_or_fail(defaulted.id).await?.assignee_id, Some(creator.id));

    for permission in [ProjectPermission::AssignIssues, ProjectPermission::ManageSprints] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission,
            grantee_type: GranteeType::AnyLoggedIn,
        })
        .await?;
    }
    let bulk = app
        .post("/issues/bulk")
        .acting_as(&creator)
        .json(json!({"operation": "transition", "issue_ids": [parent_id],
            "transition": {"to_status_id": in_progress.id, "fields": {"team_id": team.id}}}))
        .await
        .assert_ok()
        .json();
    assert_eq!(bulk["succeeded_ids"], json!([parent_id]));
    assert_eq!(Issue::find_or_fail(parent_id).await?.team_id, Some(team.id));
    let submitted = app
        .post(&form_url)
        .acting_as(&creator)
        .json(json!({"summary": "Authorized override of form default", "assignee_id": creator.id}))
        .await
        .assert_created()
        .json();
    let submitted_issue = Issue::find_or_fail(submitted["issue"]["id"].as_u64().unwrap()).await?;
    assert_eq!(submitted_issue.assignee_id, Some(creator.id));
    let created = app
        .post(&web_url)
        .acting_as(&creator)
        .json(json!({
            "issue_type_id": task.id, "summary": "Uses explicit fields",
            "assignee_id": creator.id, "sprint_id": sprint.id,
        }))
        .await
        .assert_created()
        .json();
    let issue_id = created["id"].as_u64().unwrap();
    let before = Issue::find_or_fail(issue_id).await?;
    assert_eq!(before.assignee_id, Some(creator.id));
    assert_eq!(before.sprint_id, Some(sprint.id));
    let created_via_api = app
        .post("/api/v1/issues")
        .token(token)
        .json(json!({
            "project_id": project.id, "issue_type_id": task.id, "summary": "API explicit fields",
            "assignee_id": creator.id, "sprint_id": sprint.id,
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(created_via_api["assignee_id"], creator.id);
    assert_eq!(created_via_api["sprint_id"], sprint.id);

    let api_url = format!("/api/v1/issues/{issue_id}");
    app.patch(&api_url)
        .token(token)
        .json(json!({"summary": "Rejected patch", "status_id": in_progress.id, "priority_id": 0}))
        .await
        .assert_unprocessable();
    let after = Issue::find_or_fail(issue_id).await?;
    assert_eq!(after.status_id, before.status_id);
    assert_eq!(after.summary, before.summary);
    app.patch(&api_url)
        .token(token)
        .json(json!({"summary": "Valid patch", "status_id": in_progress.id}))
        .await
        .assert_ok();
    let changed = Issue::find_or_fail(issue_id).await?;
    assert_eq!(changed.status_id, in_progress.id);
    assert_eq!(changed.summary, "Valid patch");
    let mut closed_sprint = sprint;
    update!(closed_sprint {
        state: SprintState::Closed
    })
    .await?;
    let child = app
        .post(&subtasks_url)
        .token(token)
        .json(json!({"summary": "Child of issue in closed sprint"}))
        .await
        .assert_created()
        .json();
    assert!(child["sprint_id"].is_null());
    Ok(())
}

#[laravel::test]
async fn issue_creation_uses_current_project_security_and_assignment_defaults(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Current issue defaults", None).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({"key": "CUR", "name": "Current Defaults", "template": "scrum"}))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("CUR"))
        .await?
        .unwrap();
    let stale_project = project.clone();
    assert_eq!(stale_project.issue_security_scheme_id, None);
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Confidential"
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Restricted by default",
        is_default: true,
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id),
        default_assignee: DefaultAssignee::ProjectLead,
        lead_id: Some(owner.id),
    })
    .await?;
    let created = create_issue(CreateIssueParams {
        project: stale_project,
        reporter: owner.clone(),
        issue_type_id: task.id,
        status_id: None,
        priority_id: None,
        summary: "Created with stale project snapshot".into(),
        description_json: None,
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;
    let saved = Issue::find_or_fail(created.id).await?;
    assert_eq!(saved.security_level_id, Some(level.id));
    assert_eq!(saved.assignee_id, Some(owner.id));
    let component = create!(Component {
        project_id: project.id,
        name: "Unassigned component",
        default_assignee_type: "unassigned",
    })
    .await?;
    let created = app.post(format!("/projects/{}/issues", project.id)).acting_as(&owner)
        .json(json!({"issue_type_id": task.id, "summary": "Uses component default", "component_ids": [component.id, component.id]}))
        .await.assert_created().json();
    let saved = Issue::find_or_fail(created["id"].as_u64().unwrap()).await?;
    assert_eq!(saved.assignee_id, None);
    Ok(())
}
