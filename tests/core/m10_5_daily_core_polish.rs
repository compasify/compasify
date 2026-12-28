use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::listeners::issue_notifications::dispatch_notifications;
use app::models::{
    Attachment as AttachmentModel, Group, GroupMember, Issue, IssueChecklistItem, IssueTemplate, IssueType,
    Notification, NotificationEventType, NotificationMute, NotificationPreference, OrgRole, Organization,
    OrganizationMember, Page, Priority, Project, ProjectRole, ProjectRoleAssignment, SubjectType, SystemSetting, User,
};
use app::services::docs::{self, NewPage};
use laravel::http::client::Attachment;
use laravel::mail;
use laravel::model::{create, update};
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;

const VALID_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, // PNG signature
    0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, // IHDR
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xDE,
];

struct CoreFixture {
    owner: User,
    member: User,
    outsider: User,
    org: Organization,
    project: Project,
    task_type: IssueType,
    priority: Priority,
}

async fn setup_fixture(app: &Application, key: &str) -> laravel::Result<CoreFixture> {
    let owner = User::factory().create().await?;
    let member = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, &format!("{key} Org"), None).await?;
    let _other_org = create_organization_with_defaults(&outsider, &format!("{key} Outsider Org"), None).await?;

    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let users_group = Group::first_where(Group::organization_id.eq(org.id) & Group::slug.eq("users"))
        .await?
        .expect("users group");
    create!(GroupMember {
        group_id: users_group.id,
        user_id: member.id,
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({
            "key": key,
            "name": format!("{key} Project"),
            "template": "scrum",
            "access_level": "open"
        }))
        .await
        .assert_redirect();

    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq(key))
        .await?
        .expect("project created");

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("Developers role");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: member.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .expect("task issue type");
    let priority = Priority::query()
        .filter(Priority::organization_id.eq(org.id))
        .order_by(Priority::rank.asc())
        .first()
        .await?
        .expect("priority");

    Ok(CoreFixture {
        owner,
        member,
        outsider,
        org,
        project,
        task_type,
        priority,
    })
}

async fn make_issue(f: &CoreFixture, summary: &str, assignee_id: Option<u64>) -> laravel::Result<Issue> {
    create_issue(CreateIssueParams {
        project: f.project.clone(),
        reporter: f.owner.clone(),
        issue_type_id: f.task_type.id,
        status_id: None,
        priority_id: Some(f.priority.id),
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
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await
}

#[laravel::test]
async fn issue_templates_crud_apply_default_and_permissions(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app, "TPL").await?;

    // Non-admin member cannot create templates -> 403
    app.post(format!("/projects/{}/issue-templates", f.project.id))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "name": "Unauthorized Template" }))
        .await
        .assert_forbidden();

    // Outsider gets 404
    app.get(format!("/projects/{}/issue-templates", f.project.id))
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .await
        .assert_not_found();

    // Admin creates first default template for Task
    let tpl1 = app
        .post(format!("/projects/{}/issue-templates", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "name": "Bug Triage",
            "description": "Structured reproduction steps",
            "issue_type_id": f.task_type.id,
            "summary_prefix": "[TRIAGE] ",
            "description_text": "Steps to reproduce:\n1. Open app",
            "default_priority_id": f.priority.id,
            "default_labels": ["bug", "triage"],
            "is_default": true
        }))
        .await
        .assert_created()
        .json();
    let tpl1_id = tpl1["template"]["id"].as_u64().unwrap();
    assert_eq!(tpl1["template"]["is_default"], true);
    assert_eq!(tpl1["template"]["summary_prefix"], "[TRIAGE]");
    assert!(
        tpl1["template"]["description_html"]
            .as_str()
            .unwrap()
            .contains("Steps to reproduce")
    );

    // Creating a second default for the same issue_type clears is_default on tpl1
    let tpl2 = app
        .post(format!("/projects/{}/issue-templates", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "name": "Incident Report",
            "issue_type_id": f.task_type.id,
            "summary_prefix": "[INC] ",
            "default_labels": ["incident"],
            "is_default": true
        }))
        .await
        .assert_created()
        .json();
    let tpl2_id = tpl2["template"]["id"].as_u64().unwrap();
    assert!(!IssueTemplate::find_or_fail(tpl1_id).await?.is_default);
    assert!(IssueTemplate::find_or_fail(tpl2_id).await?.is_default);

    // Member can list and apply templates
    let list = app
        .get(format!(
            "/projects/{}/issue-templates?issue_type_id={}",
            f.project.id, f.task_type.id
        ))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let templates = list["templates"].as_array().unwrap();
    assert_eq!(templates.len(), 2);
    assert_eq!(templates[0]["id"], tpl2_id);

    let applied = app
        .get(format!("/projects/{}/issue-templates/{tpl1_id}/apply", f.project.id))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(applied["summary_prefix"], "[TRIAGE]");
    assert_eq!(applied["default_priority_id"], f.priority.id);
    assert_eq!(applied["default_labels"], json!(["bug", "triage"]));

    // create-meta includes issueTemplates
    let meta = app
        .get("/issues/create-meta")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(meta["issueTemplates"].as_array().unwrap().len() >= 2);

    // Update & Delete
    let updated = app
        .patch(format!("/projects/{}/issue-templates/{tpl1_id}", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "name": "Bug Triage v2", "default_labels": ["p1"] }))
        .await
        .assert_ok()
        .json();
    assert_eq!(updated["template"]["name"], "Bug Triage v2");
    assert_eq!(updated["template"]["default_labels"], json!(["p1"]));

    app.delete(format!("/projects/{}/issue-templates/{tpl1_id}", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("deleted", true);
    assert!(IssueTemplate::find(tpl1_id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn issue_checklists_crud_reorder_and_convert_to_subtask(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app, "CHK").await?;
    let issue = make_issue(&f, "Launch checklist parent", Some(f.member.id)).await?;

    // Outsider cannot view or create checklist items
    app.get(format!("/issues/{}/checklists", issue.id))
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .await
        .assert_not_found();

    let first = app
        .post(format!("/issues/{}/checklists", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "title": "Draft rollout guide", "assignee_id": f.member.id }))
        .await
        .assert_created()
        .json();
    let item1_id = first["item"]["id"].as_u64().unwrap();
    assert_eq!(first["completed_count"], 0);
    assert_eq!(first["total_count"], 1);
    assert_eq!(first["item"]["assignee"]["id"], f.member.id);

    let second = app
        .post(format!("/issues/{}/checklists", issue.id))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "title": "Run smoke tests" }))
        .await
        .assert_created()
        .json();
    let item2_id = second["item"]["id"].as_u64().unwrap();
    assert_eq!(second["total_count"], 2);

    // Toggle item1 completed
    let toggled = app
        .patch(format!("/issues/{}/checklists/{item1_id}", issue.id))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "is_completed": true, "title": "Draft & review rollout guide" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(toggled["item"]["is_completed"], true);
    assert_eq!(toggled["completed_count"], 1);
    assert_eq!(toggled["total_count"], 2);

    // Reorder: put item2 before item1
    let reordered = app
        .patch(format!("/issues/{}/checklists/reorder", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "item_ids": [item2_id, item1_id] }))
        .await
        .assert_ok()
        .json();
    let items = reordered["items"].as_array().unwrap();
    assert_eq!(items[0]["id"], item2_id);
    assert_eq!(items[1]["id"], item1_id);

    // Convert item2 into a real sub-task
    let converted = app
        .post(format!("/issues/{}/checklists/{item2_id}/convert", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_created()
        .json();
    let subtask_id = converted["subtask"]["id"].as_u64().unwrap();
    let subtask = Issue::find_or_fail(subtask_id).await?;
    assert_eq!(subtask.parent_id, Some(issue.id));
    assert_eq!(subtask.summary, "Run smoke tests");
    assert_eq!(converted["item"]["converted_issue_id"], subtask_id);

    // Double convert rejected with 422
    app.post(format!("/issues/{}/checklists/{item2_id}/convert", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_unprocessable();

    // Delete item1
    let deleted = app
        .delete(format!("/issues/{}/checklists/{item1_id}", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(deleted["deleted"], true);
    assert_eq!(deleted["total_count"], 1);
    assert!(IssueChecklistItem::find(item1_id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn notification_inbox_filters_mute_and_preferences(app: Application) -> laravel::Result<()> {
    let f = setup_fixture(&app, "NTF").await?;
    let assigned_issue = make_issue(&f, "Assigned issue for inbox", Some(f.member.id)).await?;
    let other_issue = make_issue(&f, "Other issue for inbox", None).await?;

    // Clear any auto-dispatched issue_created notifications before seeding exact inbox rows
    for existing in Notification::query()
        .filter(Notification::user_id.eq(f.member.id))
        .get()
        .await?
    {
        existing.delete().await?;
    }

    let n_mention = create!(Notification {
        organization_id: f.org.id,
        user_id: f.member.id,
        issue_id: Some(other_issue.id),
        actor_id: Some(f.owner.id),
        event_type: "user_mentioned",
        title: "Mentioned in NTF-2",
        body: "Please check this",
        url: format!("/browse/{}", other_issue.key),
        created_at: laravel::now(),
    })
    .await?;
    let _n_assigned = create!(Notification {
        organization_id: f.org.id,
        user_id: f.member.id,
        issue_id: Some(assigned_issue.id),
        actor_id: Some(f.owner.id),
        event_type: "issue_assigned",
        title: "Assigned NTF-1",
        body: "You are now assignee",
        url: format!("/browse/{}", assigned_issue.key),
        created_at: laravel::now(),
    })
    .await?;
    let n_read = create!(Notification {
        organization_id: f.org.id,
        user_id: f.member.id,
        issue_id: Some(other_issue.id),
        actor_id: Some(f.owner.id),
        event_type: "issue_updated",
        title: "Already read update",
        body: "Old update",
        url: format!("/browse/{}", other_issue.key),
        read_at: Some(laravel::now()),
        created_at: laravel::now(),
    })
    .await?;

    // Check tab filters (all, unread, mentions, assigned)
    let all_res = app
        .get("/notifications?tab=all")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(all_res["counts"]["all"], 3);
    assert_eq!(all_res["counts"]["unread"], 2);
    assert_eq!(all_res["counts"]["mentions"], 1);
    assert_eq!(all_res["counts"]["assigned"], 1);

    let unread_res = app
        .get("/notifications?tab=unread")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(unread_res["notifications"].as_array().unwrap().len(), 2);

    let mentions_res = app
        .get("/notifications?tab=mentions")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(mentions_res["notifications"].as_array().unwrap().len(), 1);
    assert_eq!(mentions_res["notifications"][0]["id"], n_mention.id);

    let assigned_res = app
        .get("/notifications?tab=assigned")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(assigned_res["notifications"].as_array().unwrap().len(), 1);

    // Mark unread then read-all
    app.post(format!("/notifications/{}/unread", n_read.id))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("unread_count", 3);

    app.post("/notifications/read-all")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("unread_count", 0);

    // Mute issue thread and verify dispatch skips muted user
    app.post(format!("/issues/{}/mute", assigned_issue.id))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("muted", true);
    assert!(NotificationMute::is_issue_muted(f.member.id, assigned_issue.id).await?);

    let before_count = Notification::query()
        .filter(Notification::user_id.eq(f.member.id))
        .count()
        .await?;
    dispatch_notifications(
        assigned_issue.id,
        f.owner.id,
        NotificationEventType::IssueCommented,
        "Muted comment".to_owned(),
        "Should be suppressed".to_owned(),
        &[],
        &[],
    )
    .await?;
    let after_muted_count = Notification::query()
        .filter(Notification::user_id.eq(f.member.id))
        .count()
        .await?;
    assert_eq!(before_count, after_muted_count);

    // Unmute & update preferences to digest mode (suppresses instant email, keeps in-app)
    app.delete(format!("/issues/{}/mute", assigned_issue.id))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("muted", false);

    app.patch("/notifications/preferences")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "digest_hour_utc": 25 }))
        .await
        .assert_unprocessable();

    app.patch("/notifications/preferences")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({
            "channel_in_app": true,
            "email_mode": "digest",
            "digest_hour_utc": 14
        }))
        .await
        .assert_ok()
        .assert_json_path("preferences.email_mode", "digest")
        .assert_json_path("preferences.digest_hour_utc", 14);

    let pref = NotificationPreference::for_user_in_org(f.member.id, f.org.id).await?;
    assert_eq!(pref.digest_hour_utc, 14);

    let mailer = mail::fake();
    dispatch_notifications(
        assigned_issue.id,
        f.owner.id,
        NotificationEventType::IssueCommented,
        "Unmuted comment".to_owned(),
        "In-app yes, instant email no".to_owned(),
        &[],
        &[],
    )
    .await?;
    let after_unmuted_count = Notification::query()
        .filter(Notification::user_id.eq(f.member.id))
        .count()
        .await?;
    assert_eq!(after_unmuted_count, before_count + 1);
    mailer.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn trash_soft_delete_restore_and_purge_permissions(app: Application) -> laravel::Result<()> {
    let local_disk = storage::fake("local")?;
    let f = setup_fixture(&app, "TRS").await?;

    let issue_to_trash = make_issue(&f, "Trashed issue candidate", None).await?;
    let active_issue = make_issue(&f, "Active issue holding attachment", None).await?;

    let doc = docs::create_page(
        &f.owner,
        NewPage {
            organization_id: f.org.id,
            project: Some(&f.project),
            parent_id: None,
            title: "Runbook Doc".to_owned(),
            icon_emoji: Some("📘".to_owned()),
            cover_color: None,
            access: app::models::PageAccess::Public,
            content_json: None,
            external: None,
        },
    )
    .await?;

    let att_res = app
        .post(format!("/issues/{}/attachments", active_issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"hello trash world".as_slice(), "notes.txt"),
        )
        .await
        .assert_created()
        .json();
    let att_id = att_res["id"].as_u64().unwrap();
    let att_path = AttachmentModel::find_or_fail(att_id).await?.storage_path;
    local_disk.assert_exists(&att_path).await;

    // 1. Soft-delete issue, doc, and attachment -> move to Trash
    app.delete(format!("/issues/{}", issue_to_trash.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("trashed", true);

    app.delete(format!("/docs/{}", doc.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("deleted", true);

    app.delete(format!("/attachments/{att_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("trashed", true);

    // Trashed records still exist in DB and storage file is retained until purge
    assert!(Issue::find_or_fail(issue_to_trash.id).await?.deleted_at.is_some());
    assert!(Page::find_or_fail(doc.id).await?.deleted_at.is_some());
    assert!(AttachmentModel::find_or_fail(att_id).await?.deleted_at.is_some());
    local_disk.assert_exists(&att_path).await;

    // Direct access to trashed issue & attachment returns 404
    app.get(format!("/browse/{}", issue_to_trash.key))
        .acting_as(&f.owner)
        .await
        .assert_not_found();
    app.get(format!("/attachments/{att_id}"))
        .acting_as(&f.owner)
        .await
        .assert_not_found();

    // 2. Trash listing shows all 3 items with accurate counts
    let trash_res = app
        .get(format!("/projects/{}/trash", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(trash_res["counts"]["all"], 3);
    assert_eq!(trash_res["counts"]["issues"], 1);
    assert_eq!(trash_res["counts"]["docs"], 1);
    assert_eq!(trash_res["counts"]["attachments"], 1);

    // 3. Restore all 3 items -> accessible again
    for (kind, id) in [("issue", issue_to_trash.id), ("doc", doc.id), ("attachment", att_id)] {
        app.post(format!("/projects/{}/trash/restore", f.project.id))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "kind": kind, "id": id }))
            .await
            .assert_ok()
            .assert_json_path("restored", true);
    }
    assert!(Issue::find_or_fail(issue_to_trash.id).await?.deleted_at.is_none());
    assert!(Page::find_or_fail(doc.id).await?.deleted_at.is_none());
    assert!(AttachmentModel::find_or_fail(att_id).await?.deleted_at.is_none());
    app.get(format!("/attachments/{att_id}"))
        .acting_as(&f.owner)
        .await
        .assert_ok();

    // 4. Re-trash & verify non-admin member CANNOT permanently purge (403)
    app.delete(format!("/issues/{}", issue_to_trash.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.delete(format!("/docs/{}", doc.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.delete(format!("/attachments/{att_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();

    app.delete(format!("/projects/{}/trash/purge", f.project.id))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "kind": "issue", "id": issue_to_trash.id }))
        .await
        .assert_forbidden();

    // 5. Project admin permanently purges all 3 -> rows & storage file removed
    for (kind, id) in [("attachment", att_id), ("doc", doc.id), ("issue", issue_to_trash.id)] {
        app.delete(format!("/projects/{}/trash/purge", f.project.id))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "kind": kind, "id": id }))
            .await
            .assert_ok()
            .assert_json_path("purged", true);
    }

    assert!(Issue::find(issue_to_trash.id).await?.is_none());
    assert!(Page::find(doc.id).await?.is_none());
    assert!(AttachmentModel::find(att_id).await?.is_none());
    local_disk.assert_missing(&att_path).await;

    // 6. Private doc trashed by member must NOT be visible or purgeable by non-owner project admin
    let private_doc = docs::create_page(
        &f.member,
        NewPage {
            organization_id: f.org.id,
            project: Some(&f.project),
            parent_id: None,
            title: "Member Private Notes".to_owned(),
            icon_emoji: None,
            cover_color: None,
            access: app::models::PageAccess::Private,
            content_json: None,
            external: None,
        },
    )
    .await?;
    app.delete(format!("/docs/{}", private_doc.id))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok();

    let owner_trash = app
        .get(format!("/projects/{}/trash?tab=docs", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(owner_trash["docs"].as_array().unwrap().len(), 0);

    app.delete(format!("/projects/{}/trash/purge", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "kind": "doc", "id": private_doc.id }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn storage_magic_bytes_validation_and_quota_enforcement(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let s3_disk = storage::fake("s3")?;
    let f = setup_fixture(&app, "STG").await?;
    let issue = make_issue(&f, "Storage validation issue", None).await?;

    // 1. Reject Windows PE executable disguised as .txt and .png
    app.post(format!("/issues/{}/attachments", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"MZ\x90\x00\x03\x00fake-exe".as_slice(), "readme.txt"),
        )
        .await
        .assert_unprocessable();

    // 2. Reject HTML/XSS disguised as .png on both attachment and editor image endpoints
    app.post(format!("/issues/{}/attachments", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"<html><script>alert(1)</script></html>".as_slice(), "photo.png"),
        )
        .await
        .assert_unprocessable();

    app.post("/uploads/editor-images")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach(
            "image",
            Attachment::from_data(b"not-a-real-png-header".as_slice(), "spoof.png"),
        )
        .await
        .assert_unprocessable();

    // 3. Reject spoofed .pdf with non-PDF magic bytes
    app.post(format!("/issues/{}/attachments", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(b"just plain text".as_slice(), "fake.pdf"))
        .await
        .assert_unprocessable();

    // 4. Accept valid PNG on editor-images and valid PDF on attachments
    app.post("/uploads/editor-images")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("image", Attachment::from_data(VALID_PNG, "valid.png"))
        .await
        .assert_created()
        .assert_json_path("mime_type", "image/png");

    app.post(format!("/issues/{}/attachments", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"%PDF-1.7\n%valid pdf content".as_slice(), "spec.pdf"),
        )
        .await
        .assert_created()
        .assert_json_path("mime_type", "application/pdf");

    // 5. Enforce per-file size limit via SystemSetting
    let mut sys = SystemSetting::current().await?;
    update!(sys {
        max_upload_file_bytes: 50_i64,
    })
    .await?;

    let oversized = vec![b'a'; 80];
    app.post(format!("/issues/{}/attachments", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(oversized, "big.txt"))
        .await
        .assert_unprocessable();

    // 6. Enforce per-org storage quota
    update!(sys {
        max_upload_file_bytes: 1024 * 1024,
    })
    .await?;
    let mut org = Organization::find_or_fail(f.org.id).await?;
    update!(org {
        settings: json!({ "storage_quota_bytes": 120 }),
    })
    .await?;

    // Current usage already includes the 26-byte PDF above; 70 bytes fits (96 <= 120), next 70 bytes exceeds (166 > 120)
    let chunk = vec![b'x'; 70];
    app.post(format!("/issues/{}/attachments", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(chunk.clone(), "fit.txt"))
        .await
        .assert_created();

    app.post(format!("/issues/{}/attachments", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(chunk, "overflow.txt"))
        .await
        .assert_unprocessable();

    // 7. Pluggable S3 storage driver switch via independent SystemSetting
    update!(org {
        settings: json!({ "storage_quota_bytes": 10 * 1024 * 1024 }),
    })
    .await?;
    update!(sys { storage_driver: "s3" }).await?;

    let s3_att = app
        .post(format!("/issues/{}/attachments", issue.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(VALID_PNG, "cloud.png"))
        .await
        .assert_created()
        .json();
    assert_eq!(s3_att["storage_disk"], "s3");
    let s3_att_id = s3_att["id"].as_u64().unwrap();
    let s3_record = AttachmentModel::find_or_fail(s3_att_id).await?;
    s3_disk.assert_exists(&s3_record.storage_path).await;

    app.get(format!("/attachments/{s3_att_id}"))
        .acting_as(&f.owner)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn uploaded_images_follow_the_storage_setting_and_old_ones_stay_readable(
    app: Application,
) -> laravel::Result<()> {
    let local_disk = storage::fake("local")?;
    let s3_disk = storage::fake("s3")?;
    let f = setup_fixture(&app, "IMG").await?;
    let mut owner = f.owner.clone();
    update!(owner { is_super_admin: true }).await?;
    let image = || Attachment::fake_image("picture.png", 64, 64);
    let project_url = format!("/projects/{}", f.project.id);
    let uploads = [
        ("/profile/avatar".to_owned(), "avatar"),
        (format!("{project_url}/avatar"), "avatar"),
        (format!("{project_url}/background"), "background"),
        ("/organizations/logo".to_owned(), "logo"),
        ("/admin/system-settings/branding-assets/logo-light".to_owned(), "file"),
    ];
    let pictures = [
        format!("/profile/avatar/{}", owner.id),
        format!("{project_url}/avatar"),
        format!("{project_url}/background"),
        format!("/organizations/{}/logo", f.org.id),
        "/system/branding/logo-light".to_owned(),
    ];

    for (url, field) in &uploads {
        app.post(url)
            .acting_as(&owner)
            .attach(*field, image())
            .await
            .assert_redirect()
            .assert_session_missing("errors");
    }
    // `acting_as` signs in this copy of the user, so it has to know the avatar just saved.
    owner.refresh().await?;
    local_disk
        .assert_exists(owner.avatar_path.as_deref().expect("avatar"))
        .await;

    let mut settings = SystemSetting::current().await?;
    update!(settings { storage_driver: "s3" }).await?;
    for url in &pictures {
        app.get(url).acting_as(&owner).await.assert_ok();
    }

    for (url, field) in &uploads {
        app.post(url)
            .acting_as(&owner)
            .attach(*field, image())
            .await
            .assert_redirect()
            .assert_session_missing("errors");
    }
    for url in &pictures {
        app.get(url).acting_as(&owner).await.assert_ok();
    }
    let on_local: Vec<String> = storage::disk("local")?.all_files("").try_collect().await?;
    assert!(on_local.is_empty(), "Replaced images were left behind: {on_local:?}");
    let on_s3: Vec<String> = storage::disk("s3")?.all_files("").try_collect().await?;
    assert_eq!(on_s3.len(), uploads.len(), "{on_s3:?}");

    let avatar = User::find_or_fail(owner.id).await?.avatar_path.expect("avatar");
    s3_disk
        .assert_exists(avatar.strip_prefix("s3:").expect("the disk is saved with the path"))
        .await;

    // Going back to local storage keeps the files in the bucket readable.
    update!(settings {
        storage_driver: "local"
    })
    .await?;
    for url in &pictures {
        app.get(url).acting_as(&owner).await.assert_ok();
    }
    Ok(())
}

#[laravel::test]
async fn every_scheduled_task_runs_on_one_scheduler(app: Application) -> laravel::Result<()> {
    app.command("schedule:list --json")
        .await
        .assert_successful()
        .assert_output_contains("process-recurring-tasks")
        .assert_output_contains("\"on_one_server\":true")
        .assert_output_missing("\"on_one_server\":false");
    Ok(())
}
