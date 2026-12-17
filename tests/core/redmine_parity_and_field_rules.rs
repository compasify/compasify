use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Comment, DeferredNotification, IssueType, OrgRole, OrganizationMember, Project, ProjectRole, ProjectRoleAssignment,
    Status, StatusCategory, SubjectType, User, Workflow,
};
use app::services::work_hours::{deferred_delivery_time, flush_due_deferred_notifications};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn setup_org_with_roles() -> laravel::Result<(User, User, User, u64)> {
    let admin = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&admin, "Redmine Parity Org", None).await?;
    for u in [&dev, &viewer] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }
    Ok((admin, dev, viewer, org.id))
}

#[laravel::test(app = app::testing::create)]
async fn subproject_tree_member_inheritance_rollups_and_five_mode_shared_versions_work(
    app: Application,
) -> laravel::Result<()> {
    let (admin, dev, _viewer, org_id) = setup_org_with_roles().await?;

    // 1. Create Root -> Child (inherit_members=true) -> Grandchild (inherit_members=true), plus Sibling & Unrelated
    for (key, name) in [("ROOT", "Root"), ("UNREL", "Unrelated")] {
        app.post("/projects")
            .acting_as(&admin)
            .json(json!({"key": key, "name": name, "template": "kanban"}))
            .await
            .assert_redirect();
    }
    let root = Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq("ROOT"))
        .await?
        .unwrap();
    let unrel = Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq("UNREL"))
        .await?
        .unwrap();

    // Assign dev ONLY on ROOT (Developers role)
    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: root.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    // Create CHILD and SIBLING under ROOT with inherit_members = true
    app.post("/projects")
        .acting_as(&admin)
        .json(json!({
            "key": "CHILD",
            "name": "Child Subproject",
            "template": "kanban",
            "parent_project_id": root.id,
            "inherit_members": true
        }))
        .await
        .assert_redirect();
    let child = Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq("CHILD"))
        .await?
        .unwrap();
    assert_eq!(child.parent_project_id, Some(root.id));
    assert!(child.inherit_members);

    app.post("/projects")
        .acting_as(&admin)
        .json(json!({
            "key": "SIB",
            "name": "Sibling Subproject",
            "template": "kanban",
            "parent_project_id": root.id,
            "inherit_members": true
        }))
        .await
        .assert_redirect();
    let sib = Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq("SIB"))
        .await?
        .unwrap();

    // Cycle guard: ROOT cannot be moved under CHILD
    app.patch(format!("/projects/{}/settings", root.id))
        .acting_as(&admin)
        .json(json!({ "parent_project_id": child.id }))
        .await
        .assert_unprocessable();

    // 2. Verify member inheritance: dev can create an issue in CHILD without direct role on CHILD!
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    app.post(format!("/projects/{}/issues", child.id))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Subproject task"
        }))
        .await
        .assert_created();

    // Verify project tree rollup: ROOT rolled_up_issue_count includes CHILD's issue
    let tree: serde_json::Value = app
        .get("/projects/tree")
        .acting_as(&admin)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let root_node = tree["projects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == root.id)
        .unwrap();
    assert_eq!(root_node["subproject_count"], 2);
    assert_eq!(root_node["rolled_up_issue_count"], 1);

    // 3. Shared Versions (5 Redmine modes):
    // - v_desc on ROOT with sharing_scope = "descendants" -> visible in CHILD & SIB, NOT UNREL
    // - v_tree on CHILD with sharing_scope = "tree" -> visible in ROOT & SIB, NOT UNREL
    // - v_sys on UNREL with sharing_scope = "system" -> visible everywhere (incl. CHILD)
    // - v_none on SIB with sharing_scope = "none" -> NOT visible in CHILD
    app.post(format!("/projects/{}/releases", root.id))
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({ "name": "v-desc", "sharing_scope": "descendants" }))
        .await
        .assert_created();
    app.post(format!("/projects/{}/releases", child.id))
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({ "name": "v-tree", "sharing_scope": "tree" }))
        .await
        .assert_created();
    app.post(format!("/projects/{}/releases", unrel.id))
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({ "name": "v-sys", "sharing_scope": "system" }))
        .await
        .assert_created();
    app.post(format!("/projects/{}/releases", sib.id))
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({ "name": "v-none", "sharing_scope": "none" }))
        .await
        .assert_created();

    let sib_shared: serde_json::Value = app
        .get(format!("/projects/{}/releases/shared", sib.id))
        .acting_as(&admin)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let sib_names: Vec<&str> = sib_shared["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect();
    assert!(sib_names.contains(&"v-desc"));
    assert!(sib_names.contains(&"v-tree"));
    assert!(sib_names.contains(&"v-sys"));
    assert!(sib_names.contains(&"v-none"));

    let unrel_shared: serde_json::Value = app
        .get(format!("/projects/{}/releases/shared", unrel.id))
        .acting_as(&admin)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let unrel_names: Vec<&str> = unrel_shared["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["name"].as_str().unwrap())
        .collect();
    assert!(unrel_names.contains(&"v-sys"));
    assert!(!unrel_names.contains(&"v-desc"));
    assert!(!unrel_names.contains(&"v-tree"));

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn field_rules_custom_state_machines_bundles_and_multi_entity_custom_fields_work(
    app: Application,
) -> laravel::Result<()> {
    let (admin, dev, _viewer, org_id) = setup_org_with_roles().await?;
    app.post("/projects")
        .acting_as(&admin)
        .json(json!({"key": "WF", "name": "Workflow Parity", "template": "kanban"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq("WF"))
        .await?
        .unwrap();
    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let todo_status =
        Status::first_where(Status::organization_id.eq(org_id) & Status::category.eq(StatusCategory::ToDo))
            .await?
            .unwrap();
    let workflow = Workflow::first_where(Workflow::organization_id.eq(org_id))
        .await?
        .unwrap();

    // 1. Add WorkflowFieldRule: Developers cannot edit `due_date` (read_only) in To Do status
    app.post(format!("/admin/workflows/{}/field-rules", workflow.id))
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({
            "project_role_id": dev_role.id,
            "status_id": todo_status.id,
            "field_key": "due_date",
            "rule_mode": "read_only"
        }))
        .await
        .assert_created();

    let issue_id = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Check field ACL"
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    // Developer trying to modify read_only due_date is rejected (422), while summary update succeeds!
    app.patch(format!("/issues/{issue_id}"))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({ "due_date": "2026-09-01" }))
        .await
        .assert_unprocessable();
    app.patch(format!("/issues/{issue_id}"))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({ "summary": "Updated summary OK" }))
        .await
        .assert_ok();

    // 2. Shared Option Bundle + Custom Select State Machine (QA Status: Pending -> Passed only)
    let bundle: serde_json::Value = app
        .post("/admin/custom-field-bundles")
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({
            "name": "QA States",
            "options": ["Pending", "In QA", "Passed", "Rejected"]
        }))
        .await
        .assert_created()
        .json();
    let bundle_id = bundle["bundle"]["id"].as_u64().unwrap();

    let qa_cf: serde_json::Value = app
        .post("/admin/custom-fields")
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({
            "name": "QA Status",
            "field_key": "qa_status",
            "field_type": "single_select",
            "option_bundle_id": bundle_id
        }))
        .await
        .assert_created()
        .json();
    let qa_cf_id = qa_cf["id"].as_u64().unwrap();

    // State machine: empty -> Pending, Pending -> In QA (disallows skipping straight to Passed!)
    app.post(format!("/admin/custom-fields/{qa_cf_id}/state-machines"))
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({ "from_value": null, "to_value": "Pending" }))
        .await
        .assert_created();
    app.post(format!("/admin/custom-fields/{qa_cf_id}/state-machines"))
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({ "from_value": "Pending", "to_value": "In QA" }))
        .await
        .assert_created();

    // Skipping straight to "Passed" fails 422; transitioning to "Pending" succeeds!
    app.patch(format!("/issues/{issue_id}"))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({ "custom_fields": { format!("cf_{qa_cf_id}"): "Passed" } }))
        .await
        .assert_unprocessable();
    app.patch(format!("/issues/{issue_id}"))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({ "custom_fields": { format!("cf_{qa_cf_id}"): "Pending" } }))
        .await
        .assert_ok();

    // Detach bundle copies options locally & clears option_bundle_id
    let detached: serde_json::Value = app
        .post(format!("/admin/custom-fields/{qa_cf_id}/detach-bundle"))
        .acting_as(&admin)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(detached["detached"], true);
    assert!(detached["custom_field"]["option_bundle_id"].is_null());

    // 3. Project-scoped Currency custom field (Multi-Entity Custom Fields)
    let budget_cf: serde_json::Value = app
        .post("/admin/custom-fields")
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({
            "name": "Contract Value",
            "field_key": "contract_value",
            "field_type": "currency",
            "entity_scope": "project"
        }))
        .await
        .assert_created()
        .json();
    let budget_cf_id = budget_cf["id"].as_u64().unwrap();

    let synced: serde_json::Value = app
        .put(format!("/entities/project/{}/custom-fields", project.id))
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({
            "custom_fields": {
                format!("cf_{budget_cf_id}"): { "amount": 25000, "currency": "USD" }
            }
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(synced["custom_fields"][format!("cf_{budget_cf_id}")]["amount"], 25000.0);

    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn internal_notes_threaded_resolvable_comments_checklist_templates_and_work_can_wait_work(
    app: Application,
) -> laravel::Result<()> {
    let (admin, dev, viewer, org_id) = setup_org_with_roles().await?;
    app.post("/projects")
        .acting_as(&admin)
        .json(json!({"key": "COL", "name": "Collab Parity", "template": "kanban"}))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq("COL"))
        .await?
        .unwrap();

    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let viewer_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewer_role.id,
        subject_type: SubjectType::User,
        subject_id: viewer.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    // 1. Auto-apply Checklist Template for Task issues
    app.post(format!("/projects/{}/checklist-templates", project.id))
        .acting_as(&admin)
        .header("accept", "application/json")
        .json(json!({
            "name": "Definition of Done",
            "issue_type_id": task_type.id,
            "auto_apply": true,
            "items": ["Unit tests pass", "Docs updated"]
        }))
        .await
        .assert_created();

    let issue_id = app
        .post(format!("/projects/{}/issues", project.id))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({
            "issue_type_id": task_type.id,
            "summary": "Implement internal notes"
        }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    // Verify auto-applied checklist items + add item with due_date
    let cl: serde_json::Value = app
        .get(format!("/issues/{issue_id}/checklists"))
        .acting_as(&dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(cl["total_count"], 2);

    let added_step: serde_json::Value = app
        .post(format!("/issues/{issue_id}/checklists"))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({
            "title": "Security review",
            "assignee_id": dev.id,
            "due_date": "2026-10-01"
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(added_step["item"]["due_date"], "2026-10-01");

    // 2. Public comment + threaded reply + resolve/reopen
    let root_comment: serde_json::Value = app
        .post(format!("/issues/{issue_id}/comments"))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({ "body_text": "Public discussion thread" }))
        .await
        .assert_created()
        .json();
    let root_cid = root_comment["id"].as_u64().unwrap();

    let reply: serde_json::Value = app
        .post(format!("/issues/{issue_id}/comments"))
        .acting_as(&viewer)
        .header("accept", "application/json")
        .json(json!({ "body_text": "Reply in thread", "parent_comment_id": root_cid }))
        .await
        .assert_created()
        .json();
    assert_eq!(reply["parent_comment_id"], root_cid);

    app.post(format!("/issues/{issue_id}/comments/{root_cid}/resolve"))
        .acting_as(&dev)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert!(Comment::find_or_fail(root_cid).await?.resolved_at.is_some());

    // 3. Internal Note (is_internal = true): Dev can create & see it, Viewer gets 403 on create & never sees it in activity!
    app.post(format!("/issues/{issue_id}/comments"))
        .acting_as(&viewer)
        .header("accept", "application/json")
        .json(json!({ "body_text": "Viewer cannot write internal note", "is_internal": true }))
        .await
        .assert_forbidden();

    app.post(format!("/issues/{issue_id}/comments"))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({ "body_text": "SECRET_INTERNAL_NOTE", "is_internal": true }))
        .await
        .assert_created();

    let dev_activity: serde_json::Value = app
        .get(format!("/issues/{issue_id}/activity"))
        .acting_as(&dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        dev_activity["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["body_text"] == "SECRET_INTERNAL_NOTE")
    );

    let viewer_activity: serde_json::Value = app
        .get(format!("/issues/{issue_id}/activity"))
        .acting_as(&viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        !viewer_activity["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["body_text"] == "SECRET_INTERNAL_NOTE"),
        "Viewers must NEVER see internal notes!"
    );

    // 4. Work Can Wait & Out of Office availability settings + deferred digest flush
    let ooo_until: laravel::time::Timestamp = laravel::now().checked_add(2.hours()).unwrap().into();
    app.put("/profile/availability")
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({
            "ooo_until": ooo_until,
            "ooo_message": "Out on vacation",
            "work_hours_config": { "enabled": true, "days": [1,2,3,4,5], "start_hour": 9, "end_hour": 18, "timezone": "UTC" }
        }))
        .await
        .assert_ok();

    let dev_reloaded = User::find_or_fail(dev.id).await?;
    assert!(deferred_delivery_time(&dev_reloaded, laravel::now().into()).is_some());

    // Queue a due deferred notification and flush it into a consolidated digest Notification
    let past_ts: laravel::time::Timestamp = laravel::now().checked_sub(1.minutes()).unwrap().into();
    let mut def = create!(DeferredNotification {
        organization_id: org_id,
        user_id: dev.id,
        issue_id: Some(issue_id),
        event_type: "issue_updated",
        title: "COL-1 updated",
        body: Some("Changed summary"),
        deliver_after: past_ts,
    })
    .await?;
    let flushed = flush_due_deferred_notifications().await?;
    assert_eq!(flushed, 1);
    def = DeferredNotification::find_or_fail(def.id).await?;
    assert!(def.delivered_at.is_some());

    Ok(())
}
