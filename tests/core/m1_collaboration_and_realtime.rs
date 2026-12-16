use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::events::{IssueCommented, IssueCreated, UserNotificationCreated};
use app::mail::IssueNotificationMail;
use app::models::{
    Attachment as AttachmentModel, Comment, CommentReaction, DefaultAssignee, GranteeType, Issue, IssueLink,
    IssueLinkType, IssueType, IssueVote, IssueWatcher, Notification, OrgRole, OrganizationMember, PermissionScheme,
    PermissionSchemeGrant, Project, ProjectPermission, ProjectRole, ProjectRoleAssignment, ProjectTemplate,
    SubjectType, Team, TeamMember, TeamRole, User, Worklog,
};
use app::services::tiptap;
use laravel::broadcast;
use laravel::http::client::Attachment;
use laravel::mail;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn tiptap_text_and_mention_extraction_works(_app: Application) -> laravel::Result<()> {
    let doc = json!({
        "type": "doc",
        "content": [
            {
                "type": "heading",
                "attrs": { "level": 2 },
                "content": [{ "type": "text", "text": "Spec Overview" }]
            },
            {
                "type": "paragraph",
                "content": [
                    { "type": "text", "text": "Please review " },
                    { "type": "mention", "attrs": { "id": "user:42", "label": "Linh Nguyen", "type": "user" } },
                    { "type": "text", "text": " and " },
                    { "type": "mention", "attrs": { "id": "team:7", "label": "team-backend", "type": "team", "handle": "team-backend" } },
                    { "type": "text", "text": " plus @team-design" }
                ]
            }
        ]
    });

    let plain = tiptap::extract_text(&doc);
    assert!(plain.contains("Spec Overview"));
    assert!(plain.contains("@Linh Nguyen"));
    assert!(plain.contains("@team-backend"));

    let mentions = tiptap::extract_mentions(&doc);
    assert_eq!(mentions.user_ids, vec![42]);
    assert_eq!(mentions.team_ids, vec![7]);
    assert!(mentions.team_handles.contains(&"team-design".to_owned()));

    Ok(())
}

fn app_with_reverb() -> Application {
    app::testing::configure()
        .with_envs([
            ("BROADCAST_CONNECTION", "reverb"),
            ("REVERB_APP_ID", "test-app"),
            ("REVERB_APP_KEY", "test-key"),
            ("REVERB_APP_SECRET", "test-secret"),
        ])
        .create()
}

#[laravel::test(app = app_with_reverb)]
async fn optimistic_concurrency_409_and_websocket_channel_auth_work(app: Application) -> laravel::Result<()> {
    let _broadcasts = broadcast::fake();
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Realtime Org", Some("realtime-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    // Strict scheme where dev does NOT have browse_projects initially
    let restricted = create!(PermissionScheme {
        organization_id: org.id,
        name: "Restricted",
        is_default: false,
    })
    .await?;
    let project = create!(Project {
        organization_id: org.id,
        key: "RT",
        name: "Realtime",
        template: ProjectTemplate::Scrum,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: restricted.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Concurrent description test".into(),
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

    // Channel auth: owner allowed on presence & private issue channel and own user channel
    app.post("/broadcasting/auth")
        .acting_as(&owner)
        .form([
            ("socket_id", "1234.5678"),
            ("channel_name", &format!("presence-issues.{}", issue.id)),
        ])
        .await
        .assert_ok();

    app.post("/broadcasting/auth")
        .acting_as(&owner)
        .form([
            ("socket_id", "1234.5678"),
            ("channel_name", &format!("private-issues.{}", issue.id)),
        ])
        .await
        .assert_ok();

    app.post("/broadcasting/auth")
        .acting_as(&owner)
        .form([
            ("socket_id", "1234.5678"),
            ("channel_name", &format!("private-users.{}", owner.id)),
        ])
        .await
        .assert_ok();

    // Dev without BrowseProjects & wrong private user channel -> 403
    app.post("/broadcasting/auth")
        .acting_as(&dev)
        .form([
            ("socket_id", "1234.5678"),
            ("channel_name", &format!("presence-issues.{}", issue.id)),
        ])
        .await
        .assert_forbidden();

    app.post("/broadcasting/auth")
        .acting_as(&dev)
        .form([
            ("socket_id", "1234.5678"),
            ("channel_name", &format!("private-users.{}", owner.id)),
        ])
        .await
        .assert_forbidden();

    // Cross-org outsider -> denied
    app.post("/broadcasting/auth")
        .acting_as(&outsider)
        .form([
            ("socket_id", "1234.5678"),
            ("channel_name", &format!("private-issues.{}", issue.id)),
        ])
        .await
        .assert_forbidden();

    // Grant dev BrowseProjects + EditIssues via Developers role
    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(PermissionSchemeGrant {
        permission_scheme_id: restricted.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::ProjectRole,
        grantee_id: Some(dev_role.id),
    })
    .await?;
    create!(PermissionSchemeGrant {
        permission_scheme_id: restricted.id,
        permission: ProjectPermission::EditIssues,
        grantee_type: GranteeType::ProjectRole,
        grantee_id: Some(dev_role.id),
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    // Now dev can subscribe to presence channel
    app.post("/broadcasting/auth")
        .acting_as(&dev)
        .form([
            ("socket_id", "1234.9999"),
            ("channel_name", &format!("presence-issues.{}", issue.id)),
        ])
        .await
        .assert_ok();

    // Concurrent description edits: owner saves v1 -> becomes v2
    let first_save = app
        .patch(format!("/issues/{}/description", issue.id))
        .acting_as(&owner)
        .json(json!({
            "expected_description_version": 1,
            "description_json": tiptap::plain_text_to_doc("Owner edit v2"),
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(first_save["description_version"], 2);

    // Dev attempts save with stale expected_description_version = 1 -> HTTP 409 Conflict JSON
    let conflict_res = app
        .patch(format!("/issues/{}/description", issue.id))
        .acting_as(&dev)
        .json(json!({
            "expected_description_version": 1,
            "description_json": tiptap::plain_text_to_doc("Stale dev edit"),
        }))
        .await
        .assert_status(409)
        .json();

    assert_eq!(conflict_res["conflict"], true);
    assert_eq!(conflict_res["current_description_version"], 2);
    assert_eq!(conflict_res["updated_by"], owner.name);

    // Dev retries with current_description_version = 2 -> succeeds as v3
    let retry_save = app
        .patch(format!("/issues/{}/description", issue.id))
        .acting_as(&dev)
        .json(json!({
            "expected_description_version": 2,
            "description_json": tiptap::plain_text_to_doc("Merged dev edit v3"),
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(retry_save["description_version"], 3);

    Ok(())
}

#[laravel::test]
async fn comments_reactions_permissions_watchers_voters_links_worklogs_and_attachments_work(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let mail = mail::fake();
    let broadcasts = broadcast::fake();

    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Collab Org", Some("collab-org")).await?;
    for u in [&dev, &viewer] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    let backend_team = create!(Team {
        organization_id: org.id,
        name: "Backend",
        handle: "team-backend",
        avatar_color: "#0C66E4",
    })
    .await?;
    create!(TeamMember {
        team_id: backend_team.id,
        user_id: dev.id,
        role: TeamRole::Lead,
        created_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "COL", "name": "Collab Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("COL"))
        .await?
        .unwrap();

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();

    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers_role.id,
        subject_type: SubjectType::User,
        subject_id: viewer.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    let issue_a = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Primary issue".into(),
        description_json: None,
        assignee_id: Some(owner.id),
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: Some(480),
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    let issue_b = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Target issue".into(),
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

    // 1. Comment with @team-backend mention -> creates notification for dev, sends email, broadcasts UserNotificationCreated!
    let comment_res = app
        .post(format!("/issues/{}/comments", issue_a.id))
        .acting_as(&owner)
        .json(json!({
            "body_json": {
                "type": "doc",
                "content": [{
                    "type": "paragraph",
                    "content": [
                        { "type": "text", "text": "Checking with " },
                        { "type": "mention", "attrs": { "id": format!("team:{}", backend_team.id), "label": "team-backend", "type": "team", "handle": "team-backend" } }
                    ]
                }]
            }
        }))
        .await
        .assert_created()
        .json();
    let owner_comment_id = comment_res["id"].as_u64().unwrap();

    broadcasts.assert_broadcasted::<IssueCreated>();
    broadcasts.assert_broadcasted::<IssueCommented>();
    broadcasts
        .assert_broadcasted_where::<UserNotificationCreated>(|b| b.channels == [format!("private-users.{}", dev.id)]);
    mail.assert_sent_where::<IssueNotificationMail>(|m| m.has_to(&dev.email));

    let dev_notifs = Notification::query()
        .filter(Notification::user_id.eq(dev.id) & Notification::read_at.is_null())
        .get()
        .await?;
    assert!(!dev_notifs.is_empty());

    // Mark notification read via API
    app.post(format!("/notifications/{}/read", dev_notifs[0].id))
        .acting_as(&dev)
        .json(json!({}))
        .await
        .assert_ok();

    // 2. Own vs All comment permissions: viewer has EditOwnComments/DeleteOwnComments, NOT EditAllComments/DeleteAllComments
    app.patch(format!("/issues/{}/comments/{}", issue_a.id, owner_comment_id))
        .acting_as(&viewer)
        .json(json!({ "body_text": "Tampered" }))
        .await
        .assert_forbidden();

    app.delete(format!("/issues/{}/comments/{}", issue_a.id, owner_comment_id))
        .acting_as(&viewer)
        .await
        .assert_forbidden();

    // Viewer can create, edit, and delete their own comment, and toggle emoji reaction
    let viewer_comment = app
        .post(format!("/issues/{}/comments", issue_a.id))
        .acting_as(&viewer)
        .json(json!({ "body_text": "Viewer feedback" }))
        .await
        .assert_created()
        .json();
    let viewer_comment_id = viewer_comment["id"].as_u64().unwrap();

    app.patch(format!("/issues/{}/comments/{}", issue_a.id, viewer_comment_id))
        .acting_as(&viewer)
        .json(json!({ "body_text": "Viewer feedback edited" }))
        .await
        .assert_ok();

    let updated_comment = Comment::find_or_fail(viewer_comment_id).await?;
    assert_eq!(updated_comment.body_text, "Viewer feedback edited");
    assert!(updated_comment.edited_at.is_some());

    // Toggle reaction on and off
    app.post(format!("/comments/{owner_comment_id}/reactions"))
        .acting_as(&viewer)
        .json(json!({ "emoji": "👍" }))
        .await
        .assert_ok();
    assert_eq!(
        CommentReaction::query()
            .filter(CommentReaction::comment_id.eq(owner_comment_id))
            .count()
            .await?,
        1
    );
    app.post(format!("/comments/{owner_comment_id}/reactions"))
        .acting_as(&viewer)
        .json(json!({ "emoji": "👍" }))
        .await
        .assert_ok();
    assert_eq!(
        CommentReaction::query()
            .filter(CommentReaction::comment_id.eq(owner_comment_id))
            .count()
            .await?,
        0
    );

    // Owner (admin) can delete viewer's comment
    app.delete(format!("/issues/{}/comments/{}", issue_a.id, viewer_comment_id))
        .acting_as(&owner)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // 3. Watchers & Voters
    app.post(format!("/issues/{}/watchers", issue_a.id))
        .acting_as(&viewer)
        .json(json!({}))
        .await
        .assert_ok();
    assert!(IssueWatcher::watcher_ids(issue_a.id).await?.contains(&viewer.id));

    // Viewer cannot add another user as watcher (403)
    app.post(format!("/issues/{}/watchers", issue_a.id))
        .acting_as(&viewer)
        .json(json!({ "user_id": dev.id }))
        .await
        .assert_forbidden();

    app.post(format!("/issues/{}/votes", issue_a.id))
        .acting_as(&viewer)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert!(IssueVote::voter_ids(issue_a.id).await?.contains(&viewer.id));

    // 4. Issue Links
    let link_res = app
        .post(format!("/issues/{}/links", issue_a.id))
        .acting_as(&dev)
        .json(json!({
            "target_key": issue_b.key,
            "link_type": "blocks",
        }))
        .await
        .assert_created()
        .json();
    let link_id = link_res["id"].as_u64().unwrap();
    assert_eq!(
        IssueLink::query()
            .filter(IssueLink::source_issue_id.eq(issue_a.id) & IssueLink::link_type.eq(IssueLinkType::Blocks))
            .count()
            .await?,
        1
    );
    app.delete(format!("/issues/{}/links/{link_id}", issue_a.id))
        .acting_as(&dev)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // 5. Worklogs + time math ("1h 30m" = 90m -> remaining 480 - 90 = 390m)
    let wl_res = app
        .post(format!("/issues/{}/worklogs", issue_a.id))
        .acting_as(&dev)
        .json(json!({
            "time_spent": "1h 30m",
            "description": "Implemented real-time sync",
        }))
        .await
        .assert_created()
        .json();
    assert_eq!(wl_res["time_spent_minutes"], 90);
    assert_eq!(wl_res["remaining_estimate_minutes"], 390);
    let wl_id = wl_res["worklog"]["id"].as_u64().unwrap();

    // Viewer cannot log work (403)
    app.post(format!("/issues/{}/worklogs", issue_a.id))
        .acting_as(&viewer)
        .json(json!({ "time_spent": "30m" }))
        .await
        .assert_forbidden();

    app.delete(format!("/issues/{}/worklogs/{wl_id}", issue_a.id))
        .acting_as(&dev)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert!(Worklog::find(wl_id).await?.is_none());
    let reloaded = Issue::find_or_fail(issue_a.id).await?;
    assert_eq!(reloaded.time_spent_minutes, 0);
    assert_eq!(reloaded.remaining_estimate_minutes, Some(480));

    // 6. Attachments & Auth-checked Editor Uploads
    let att_res = app
        .post(format!("/issues/{}/attachments", issue_a.id))
        .acting_as(&dev)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"hello compasify".as_slice(), "notes.txt"),
        )
        .await
        .assert_created()
        .json();
    let att_id = att_res["id"].as_u64().unwrap();
    assert!(AttachmentModel::find(att_id).await?.is_some());

    app.get(format!("/attachments/{att_id}"))
        .acting_as(&viewer)
        .await
        .assert_ok();
    app.get(format!("/attachments/{att_id}"))
        .acting_as(&outsider)
        .await
        .assert_not_found();

    let img_res = app
        .post("/uploads/editor-images")
        .acting_as(&dev)
        .attach("image", Attachment::fake_image("pixel.png", 10, 10))
        .await
        .assert_created()
        .json();
    let img_url = img_res["url"].as_str().unwrap();

    app.get(img_url).acting_as(&viewer).await.assert_ok();
    app.get(img_url).acting_as(&outsider).await.assert_not_found();

    Ok(())
}
