use std::collections::HashSet;

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Attachment as AttachmentModel, Comment, DefaultAssignee, GranteeType, Issue, IssueType, OrgRole,
    OrganizationMember, PermissionScheme, PermissionSchemeGrant, PersonalApiToken, Project, ProjectPermission,
    ProjectRole, ProjectRoleAssignment, ProjectTemplate, SubjectType, Team, User,
};
use app::services::tiptap;
use laravel::broadcast;
use laravel::db::{self, col};
use laravel::http::client::Attachment;
use laravel::mail;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use sha2::{Digest, Sha256};

fn db_sessions_app() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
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

/// Probe 1: Comprehensive Cross-Org Isolation (404/empty) & Permission Scheme 403 Boundary Probes across M0/M1 routes.
#[laravel::test(app = app_with_reverb)]
async fn probe_cross_org_isolation_and_permission_scheme_403_boundaries(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _mail = mail::fake();
    let _broadcasts = broadcast::fake();

    // Org A: owner_a, restricted_member_a (no grants initially, then browse-only)
    let mut owner_a = User::factory().create().await?;
    let mut restricted_a = User::factory().create().await?;
    let org_a = create_organization_with_defaults(&owner_a, "Alpha Tenant", Some("alpha-tenant")).await?;
    create!(OrganizationMember {
        organization_id: org_a.id,
        user_id: restricted_a.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    update!(owner_a {
        active_organization_id: Some(org_a.id),
    })
    .await?;
    update!(restricted_a {
        active_organization_id: Some(org_a.id),
    })
    .await?;

    // Org B: outsider_b (zero membership in Org A)
    let mut outsider_b = User::factory().create().await?;
    let org_b = create_organization_with_defaults(&outsider_b, "Beta Tenant", Some("beta-tenant")).await?;
    update!(outsider_b {
        active_organization_id: Some(org_b.id),
    })
    .await?;

    // Team & secret user name in Org A for mention search probe
    let _team_a = create!(Team {
        organization_id: org_a.id,
        name: "Alpha Secret Team",
        handle: "team-alpha-secret",
        avatar_color: "#0C66E4",
    })
    .await?;

    // Strict empty permission scheme in Org A
    let strict_scheme = create!(PermissionScheme {
        organization_id: org_a.id,
        name: "Zero Grants Scheme",
        is_default: false,
    })
    .await?;
    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org_a.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();

    let project_a = create!(Project {
        organization_id: org_a.id,
        key: "ALPH",
        name: "Alpha Secret Project",
        template: ProjectTemplate::Scrum,
        lead_id: Some(owner_a.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: strict_scheme.id,
    })
    .await?;

    let project_a2 = create!(Project {
        organization_id: org_a.id,
        key: "ALPHB",
        name: "Alpha Second Project",
        template: ProjectTemplate::Kanban,
        lead_id: Some(owner_a.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: strict_scheme.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_a.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    let issue_a = create_issue(CreateIssueParams {
        project: project_a.clone(),
        reporter: owner_a.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Top Secret Alpha Issue".into(),
        description_json: None,
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: Some(120),
        start_date: None,
        due_date: None,
        labels: Vec::new(),
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    let issue_a2 = create_issue(CreateIssueParams {
        project: project_a.clone(),
        reporter: owner_a.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Link Target Issue".into(),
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

    // Owner uploads an attachment, an editor image, a comment, and triggers a notification
    let att_res = app
        .post(format!("/issues/{}/attachments", issue_a.id))
        .acting_as(&owner_a)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"confidential spec".as_slice(), "spec.txt"),
        )
        .await
        .assert_created()
        .json();
    let att_id = att_res["id"].as_u64().unwrap();

    let img_res = app
        .post("/uploads/editor-images")
        .acting_as(&owner_a)
        .attach("image", Attachment::fake_image("diagram.png", 16, 16))
        .await
        .assert_created()
        .json();
    let img_url = img_res["url"].as_str().unwrap().to_owned();

    let comment_res = app
        .post(format!("/issues/{}/comments", issue_a.id))
        .acting_as(&owner_a)
        .json(json!({ "body_text": "Owner internal note" }))
        .await
        .assert_created()
        .json();
    let comment_id = comment_res["id"].as_u64().unwrap();

    let owner_notif = create!(app::models::Notification {
        organization_id: org_a.id,
        user_id: owner_a.id,
        issue_id: Some(issue_a.id),
        actor_id: Some(owner_a.id),
        event_type: "issue_created",
        title: "Secret Notification",
        body: "Secret body",
        url: format!("/browse/{}", issue_a.key),
        created_at: laravel::now(),
    })
    .await?;

    // =========================================================================
    // A. Cross-org Outsider (outsider_b) probes -> must NEVER see Org A data
    // =========================================================================
    app.get(format!("/browse/{}", issue_a.key))
        .acting_as(&outsider_b)
        .await
        .assert_not_found();
    app.get(format!("/issues/preview/{}", issue_a.key))
        .acting_as(&outsider_b)
        .await
        .assert_not_found();
    app.get(&img_url).acting_as(&outsider_b).await.assert_not_found();
    app.get(format!("/attachments/{att_id}"))
        .acting_as(&outsider_b)
        .await
        .assert_not_found();
    app.delete(format!("/attachments/{att_id}"))
        .acting_as(&outsider_b)
        .header("accept", "application/json")
        .await
        .assert_not_found();
    assert!(AttachmentModel::find(att_id).await?.is_some());

    // Mentions search must be scoped strictly to outsider_b's active org (Org B)
    let mentions_b = app
        .get("/mentions/search?q=alpha-secret")
        .acting_as(&outsider_b)
        .await
        .assert_ok()
        .json();
    assert_eq!(mentions_b["teams"].as_array().unwrap().len(), 0);
    assert_eq!(mentions_b["users"].as_array().unwrap().len(), 0);

    let mentions_owner_email = app
        .get(format!("/mentions/search?q={}", owner_a.email))
        .acting_as(&outsider_b)
        .await
        .assert_ok()
        .json();
    assert_eq!(mentions_owner_email["users"].as_array().unwrap().len(), 0);

    // Notifications must be strictly scoped to authenticated user
    let notifs_b = app
        .get("/notifications")
        .acting_as(&outsider_b)
        .await
        .assert_ok()
        .json();
    assert_eq!(notifs_b["notifications"].as_array().unwrap().len(), 0);
    app.post(format!("/notifications/{}/read", owner_notif.id))
        .acting_as(&outsider_b)
        .json(json!({}))
        .await
        .assert_not_found();

    // Project roles & settings & issue mutations -> 404 for outsider
    app.post(format!("/projects/{}/roles", project_a.id))
        .acting_as(&outsider_b)
        .json(json!({
            "project_role_id": viewers_role.id,
            "subject_type": "user",
            "subject_id": outsider_b.id,
        }))
        .await
        .assert_not_found();
    app.delete(format!("/projects/{}/roles", project_a.id))
        .acting_as(&outsider_b)
        .json(json!({
            "project_role_id": viewers_role.id,
            "subject_type": "user",
            "subject_id": owner_a.id,
        }))
        .await
        .assert_not_found();
    app.get(format!("/projects/{}/settings", project_a.id))
        .acting_as(&outsider_b)
        .await
        .assert_not_found();
    app.post(format!("/projects/{}/issues", project_a.id))
        .acting_as(&outsider_b)
        .json(json!({ "issue_type_id": task_type.id, "summary": "Cross-org inject" }))
        .await
        .assert_not_found();
    app.patch(format!("/issues/{}/description", issue_a.id))
        .acting_as(&outsider_b)
        .json(json!({ "expected_description_version": 1, "description_json": tiptap::plain_text_to_doc("pwn") }))
        .await
        .assert_not_found();

    // WebSocket channel auth -> 403 for outsider on issue presence, issue private, and owner_a private user channel
    for channel in [
        format!("presence-issues.{}", issue_a.id),
        format!("private-issues.{}", issue_a.id),
        format!("private-users.{}", owner_a.id),
        format!("presence-projects.{}.board", project_a.id),
        format!("private-projects.{}.board", project_a.id),
    ] {
        app.post("/broadcasting/auth")
            .acting_as(&outsider_b)
            .form([("socket_id", "1234.5678"), ("channel_name", channel.as_str())])
            .await
            .assert_forbidden();
    }

    // =========================================================================
    // B. Same-Org Restricted Member (NO grants) -> 403 Forbidden across all routes
    // =========================================================================
    app.get(format!("/browse/{}", issue_a.key))
        .acting_as(&restricted_a)
        .await
        .assert_forbidden();
    app.get(format!("/issues/preview/{}", issue_a.key))
        .acting_as(&restricted_a)
        .await
        .assert_forbidden();
    app.get(format!("/attachments/{att_id}"))
        .acting_as(&restricted_a)
        .await
        .assert_forbidden();
    app.get(format!("/projects/{}/issues", project_a.id))
        .acting_as(&restricted_a)
        .await
        .assert_forbidden();
    app.get(format!("/projects/{}/settings", project_a.id))
        .acting_as(&restricted_a)
        .await
        .assert_forbidden();
    app.post("/broadcasting/auth")
        .acting_as(&restricted_a)
        .form([
            ("socket_id", "2222.1111"),
            ("channel_name", &format!("presence-issues.{}", issue_a.id)),
        ])
        .await
        .assert_forbidden();
    app.post("/broadcasting/auth")
        .acting_as(&restricted_a)
        .form([
            ("socket_id", "2222.1111"),
            ("channel_name", &format!("private-issues.{}", issue_a.id)),
        ])
        .await
        .assert_forbidden();
    app.post("/broadcasting/auth")
        .acting_as(&restricted_a)
        .form([
            ("socket_id", "2222.1111"),
            ("channel_name", &format!("private-users.{}", owner_a.id)),
        ])
        .await
        .assert_forbidden();

    // =========================================================================
    // C. Same-Org Member with BrowseProjects ONLY -> read OK, every write 403
    // =========================================================================
    create!(PermissionSchemeGrant {
        permission_scheme_id: strict_scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::ProjectRole,
        grantee_id: Some(viewers_role.id),
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project_a.id,
        project_role_id: viewers_role.id,
        subject_type: SubjectType::User,
        subject_id: restricted_a.id,
    })
    .await?;

    // Reads & presence subscribe now succeed
    app.get(format!("/browse/{}", issue_a.key))
        .acting_as(&restricted_a)
        .await
        .assert_ok();
    app.get(format!("/issues/preview/{}", issue_a.key))
        .acting_as(&restricted_a)
        .await
        .assert_ok();
    app.get(format!("/attachments/{att_id}"))
        .acting_as(&restricted_a)
        .await
        .assert_ok();
    app.post("/broadcasting/auth")
        .acting_as(&restricted_a)
        .form([
            ("socket_id", "2222.2222"),
            ("channel_name", &format!("presence-issues.{}", issue_a.id)),
        ])
        .await
        .assert_ok();

    // Every mutating capability without explicit grant must return 403 Forbidden
    app.post(format!("/projects/{}/issues", project_a.id))
        .acting_as(&restricted_a)
        .json(json!({ "issue_type_id": task_type.id, "summary": "Forbidden" }))
        .await
        .assert_forbidden();
    app.patch(format!("/issues/{}", issue_a.id))
        .acting_as(&restricted_a)
        .json(json!({ "summary": "Forbidden" }))
        .await
        .assert_forbidden();
    app.patch(format!("/issues/{}/description", issue_a.id))
        .acting_as(&restricted_a)
        .json(json!({
            "expected_description_version": 1,
            "description_json": tiptap::plain_text_to_doc("Forbidden"),
        }))
        .await
        .assert_forbidden();
    app.delete(format!("/issues/{}", issue_a.id))
        .acting_as(&restricted_a)
        .await
        .assert_forbidden();
    app.post(format!("/issues/{}/move", issue_a.id))
        .acting_as(&restricted_a)
        .json(json!({ "target_project_id": project_a2.id }))
        .await
        .assert_forbidden();
    app.post(format!("/issues/{}/comments", issue_a.id))
        .acting_as(&restricted_a)
        .json(json!({ "body_text": "Forbidden comment" }))
        .await
        .assert_forbidden();
    app.post(format!("/comments/{comment_id}/reactions"))
        .acting_as(&restricted_a)
        .json(json!({ "emoji": "👍" }))
        .await
        .assert_forbidden();
    app.post(format!("/issues/{}/watchers", issue_a.id))
        .acting_as(&restricted_a)
        .json(json!({ "user_id": owner_a.id }))
        .await
        .assert_forbidden();
    app.post(format!("/issues/{}/links", issue_a.id))
        .acting_as(&restricted_a)
        .json(json!({ "target_key": issue_a2.key, "link_type": "blocks" }))
        .await
        .assert_forbidden();
    app.post(format!("/issues/{}/worklogs", issue_a.id))
        .acting_as(&restricted_a)
        .json(json!({ "time_spent": "15m" }))
        .await
        .assert_forbidden();
    app.post(format!("/issues/{}/attachments", issue_a.id))
        .acting_as(&restricted_a)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(b"bad".as_slice(), "bad.txt"))
        .await
        .assert_forbidden();
    app.delete(format!("/attachments/{att_id}"))
        .acting_as(&restricted_a)
        .header("accept", "application/json")
        .await
        .assert_forbidden();
    app.post(format!("/projects/{}/roles", project_a.id))
        .acting_as(&restricted_a)
        .json(json!({
            "project_role_id": viewers_role.id,
            "subject_type": "user",
            "subject_id": restricted_a.id,
        }))
        .await
        .assert_forbidden();
    app.delete(format!("/projects/{}/roles", project_a.id))
        .acting_as(&restricted_a)
        .json(json!({
            "project_role_id": viewers_role.id,
            "subject_type": "user",
            "subject_id": restricted_a.id,
        }))
        .await
        .assert_forbidden();
    app.patch(format!("/projects/{}/settings", project_a.id))
        .acting_as(&restricted_a)
        .json(json!({ "name": "Hijacked" }))
        .await
        .assert_forbidden();
    app.post(format!("/projects/{}/archive", project_a.id))
        .acting_as(&restricted_a)
        .await
        .assert_forbidden();

    assert!(Comment::find(comment_id).await?.is_some());

    Ok(())
}

/// Probe 2: Cross-org issue key collision in `/browse/{key}` and `/issues/preview/{key}`.
/// Regression test: When Org A and Org B both have project key `DUP` (`DUP-1`), a user who belongs
/// to Org B (and Org C as active org) but NOT Org A must still resolve Org B's `DUP-1` rather
/// than getting 404 because a global `Issue::first_where(Issue::key.eq("DUP-1"))` matched Org A's row.
#[laravel::test]
async fn probe_cross_org_key_collision_resolves_users_own_org_issue(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let mut multi_user = User::factory().create().await?;

    let org_a = create_organization_with_defaults(&owner_a, "Collision Org A", Some("col-org-a")).await?;
    let org_b = create_organization_with_defaults(&multi_user, "Collision Org B", Some("col-org-b")).await?;
    let org_c = create_organization_with_defaults(&multi_user, "Collision Org C", Some("col-org-c")).await?;

    // Set multi_user's active org to Org C (which does NOT have DUP-1)
    update!(multi_user {
        active_organization_id: Some(org_c.id),
    })
    .await?;

    // Org A creates DUP-1 FIRST
    app.post("/projects")
        .acting_as(&owner_a)
        .json(json!({ "key": "DUP", "name": "Dup A", "template": "scrum" }))
        .await
        .assert_redirect();
    let proj_a = Project::first_where(Project::organization_id.eq(org_a.id) & Project::key.eq("DUP"))
        .await?
        .unwrap();
    let type_a = IssueType::first_where(IssueType::organization_id.eq(org_a.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let res_a = app
        .post(format!("/projects/{}/issues", proj_a.id))
        .acting_as(&owner_a)
        .json(json!({ "issue_type_id": type_a.id, "summary": "Org A DUP-1" }))
        .await
        .assert_created()
        .json();
    assert_eq!(res_a["key"], "DUP-1");

    // Org B creates DUP-1 SECOND (using multi_user while switching or directly)
    let proj_b = app::actions::projects::create::create_project(app::actions::projects::create::CreateProjectParams {
        organization: &org_b,
        creator: &multi_user,
        key: "DUP",
        name: "Dup B",
        description: None,
        template: ProjectTemplate::Scrum,
        lead_id: Some(multi_user.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;
    let type_b = IssueType::first_where(IssueType::organization_id.eq(org_b.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue_b = create_issue(CreateIssueParams {
        project: proj_b.clone(),
        reporter: multi_user.clone(),
        issue_type_id: type_b.id,
        status_id: None,
        priority_id: None,
        summary: "Org B DUP-1".into(),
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
    assert_eq!(issue_b.key, "DUP-1");

    // multi_user (active org = Org C, member of Org B, NOT member of Org A) views /browse/DUP-1 & /issues/preview/DUP-1
    app.get("/browse/DUP-1").acting_as(&multi_user).await.assert_ok();

    let preview = app
        .get("/issues/preview/DUP-1")
        .acting_as(&multi_user)
        .await
        .assert_ok()
        .json();
    assert_eq!(preview["id"], issue_b.id);
    assert_eq!(preview["summary"], "Org B DUP-1");

    Ok(())
}

/// Probe 3: Parallel POST /projects/{id}/issues burst for atomic key uniqueness,
/// parallel PATCH /issues/{id}/description burst for single winner + 409 losers,
/// and A -> B -> A move redirect chain correctness.
#[laravel::test]
async fn probe_concurrency_bursts_and_move_redirect_chains(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let dev = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Burst Org", Some("burst-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "BRST", "name": "Burst Project", "template": "scrum" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DEST", "name": "Dest Project", "template": "kanban" }))
        .await
        .assert_redirect();

    let proj_a = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("BRST"))
        .await?
        .unwrap();
    let proj_b = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DEST"))
        .await?
        .unwrap();

    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: proj_a.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();

    // 1. Parallel POST /projects/{id}/issues burst (12 concurrent creations)
    let issue_url = format!("/projects/{}/issues", proj_a.id);
    let make_create = |idx: usize| {
        app.post(&issue_url).acting_as(&owner).json(json!({
            "issue_type_id": task_type.id,
            "summary": format!("Concurrent burst issue #{idx}"),
        }))
    };

    let (r0, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11) = tokio::join!(
        make_create(0),
        make_create(1),
        make_create(2),
        make_create(3),
        make_create(4),
        make_create(5),
        make_create(6),
        make_create(7),
        make_create(8),
        make_create(9),
        make_create(10),
        make_create(11),
    );
    let responses = [r0, r1, r2, r3, r4, r5, r6, r7, r8, r9, r10, r11];
    let mut keys = HashSet::new();
    let mut ids = Vec::new();
    for res in responses {
        let body = res.assert_created().json();
        let key = body["key"].as_str().expect("key string").to_owned();
        assert!(keys.insert(key), "duplicate issue key under concurrent burst");
        ids.push(body["id"].as_u64().unwrap());
    }
    assert_eq!(keys.len(), 12);
    for n in 1..=12 {
        assert!(keys.contains(&format!("BRST-{n}")), "missing BRST-{n}");
    }
    let proj_reloaded = Project::find_or_fail(proj_a.id).await?;
    assert_eq!(proj_reloaded.issue_counter, 12);

    // 2. Parallel PATCH /issues/{id}/description burst (10 concurrent editors racing on v1 -> v2)
    let target_issue_id = ids[0];
    let desc_url = format!("/issues/{target_issue_id}/description");
    let make_desc = |actor: &User, tag: usize| {
        app.patch(&desc_url).acting_as(actor).json(json!({
            "expected_description_version": 1,
            "description_json": tiptap::plain_text_to_doc(&format!("Winner payload #{tag}")),
        }))
    };

    let (d0, d1, d2, d3, d4, d5, d6, d7, d8, d9) = tokio::join!(
        make_desc(&owner, 0),
        make_desc(&dev, 1),
        make_desc(&owner, 2),
        make_desc(&dev, 3),
        make_desc(&owner, 4),
        make_desc(&dev, 5),
        make_desc(&owner, 6),
        make_desc(&dev, 7),
        make_desc(&owner, 8),
        make_desc(&dev, 9),
    );

    let desc_responses = [d0, d1, d2, d3, d4, d5, d6, d7, d8, d9];
    let mut winners = Vec::new();
    let mut losers = Vec::new();
    for (idx, res) in desc_responses.into_iter().enumerate() {
        let status = res.status();
        let body = res.json();
        if status == 200 {
            assert_eq!(body["conflict"], false);
            assert_eq!(body["description_version"], 2);
            winners.push((idx, body));
        } else {
            assert_eq!(status, 409, "expected 200 or 409, got {status}: {body}");
            assert_eq!(body["conflict"], true);
            assert_eq!(body["current_description_version"], 2);
            losers.push((idx, body));
        }
    }
    assert_eq!(winners.len(), 1, "exactly 1 winner must succeed");
    assert_eq!(losers.len(), 9, "exactly 9 losers must get 409 Conflict");

    let final_issue = Issue::find_or_fail(target_issue_id).await?;
    assert_eq!(final_issue.description_version, 2);
    assert_eq!(
        final_issue.description_text.as_deref(),
        Some(format!("Winner payload #{}", winners[0].0).as_str())
    );

    // 3. A -> B -> A -> B -> A move redirect chain correctness
    let move_target = Issue::find_or_fail(ids[1]).await?;
    let initial_key = move_target.key.clone(); // e.g. BRST-N

    let m1 = app
        .post(format!("/issues/{}/move", move_target.id))
        .acting_as(&owner)
        .json(json!({ "target_project_id": proj_b.id }))
        .await
        .assert_ok()
        .json();
    let key_b1 = m1["key"].as_str().unwrap().to_owned();
    assert_eq!(key_b1, "DEST-1");

    let m2 = app
        .post(format!("/issues/{}/move", move_target.id))
        .acting_as(&owner)
        .json(json!({ "target_project_id": proj_a.id }))
        .await
        .assert_ok()
        .json();
    let key_a2 = m2["key"].as_str().unwrap().to_owned();
    assert_eq!(key_a2, "BRST-13");

    let m3 = app
        .post(format!("/issues/{}/move", move_target.id))
        .acting_as(&owner)
        .json(json!({ "target_project_id": proj_b.id }))
        .await
        .assert_ok()
        .json();
    let key_b2 = m3["key"].as_str().unwrap().to_owned();
    assert_eq!(key_b2, "DEST-2");

    let m4 = app
        .post(format!("/issues/{}/move", move_target.id))
        .acting_as(&owner)
        .json(json!({ "target_project_id": proj_a.id }))
        .await
        .assert_ok()
        .json();
    let key_a3 = m4["key"].as_str().unwrap().to_owned();
    assert_eq!(key_a3, "BRST-14");

    for old_k in [&initial_key, &key_b1, &key_a2, &key_b2] {
        app.get(format!("/browse/{old_k}"))
            .acting_as(&owner)
            .await
            .assert_redirect_to(format!("/browse/{key_a3}"));

        let p = app
            .get(format!("/issues/preview/{old_k}"))
            .acting_as(&owner)
            .await
            .assert_ok()
            .json();
        assert_eq!(p["key"], key_a3);
    }
    app.get(format!("/browse/{key_a3}")).acting_as(&owner).await.assert_ok();

    Ok(())
}

/// Probe 4: Suspended user with active session cookie must be rejected on subsequent requests,
/// plus expired API token, revoked session cookie (cross-user IDOR check), path traversal in
/// editor-image & attachment filenames, and OAuth stub state-CSRF mismatch probes.
#[laravel::test(app = db_sessions_app)]
async fn probe_suspended_session_expired_token_revoked_cookie_traversal_and_oauth_csrf(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let _mail = mail::fake();

    // 1. Suspended user: login + API token + ALREADY-ACTIVE session cookie
    let mut victim = create!(User::factory() {
        email: "suspend.session@example.com",
        password: "password123",
    })
    .await?;
    let org = create_organization_with_defaults(&victim, "Suspend Org", Some("suspend-org")).await?;
    update!(victim {
        active_organization_id: Some(org.id),
    })
    .await?;

    // Log in BEFORE suspension and capture active session cookie
    let active_login = app
        .post("/login")
        .form([("email", "suspend.session@example.com"), ("password", "password123")])
        .await;
    active_login.assert_redirect_to("/your-work");
    app.get("/your-work").with_cookies_from(&active_login).await.assert_ok();

    // Create an expired API token & an active API token
    let expired_plaintext = "jc_expired_token_12345678901234567890123456";
    create!(PersonalApiToken {
        user_id: victim.id,
        name: "Expired Token",
        token_prefix: "jc_expired_t",
        token_hash: hex::encode(Sha256::digest(expired_plaintext.as_bytes())),
        scopes: laravel::db::Json(vec!["read".to_owned()]),
        expires_at: Some(laravel::now().minus(1.hours()).timestamp()),
    })
    .await?;

    app.get("/api/v1/me")
        .token(expired_plaintext)
        .await
        .assert_unauthorized();

    let tok_res = app
        .post("/profile/api-tokens")
        .acting_as(&victim)
        .json(json!({ "name": "Live Token" }))
        .await
        .assert_created()
        .json();
    let live_token = tok_res["plaintext_token"].as_str().unwrap().to_owned();
    app.get("/api/v1/me").token(&live_token).await.assert_ok();

    // Suspend the user!
    update!(victim {
        suspended_at: Some(laravel::now().timestamp()),
    })
    .await?;

    // Suspended user: API token rejected (401), fresh login rejected (invalid)
    app.get("/api/v1/me").token(&live_token).await.assert_unauthorized();
    app.post("/login")
        .form([("email", "suspend.session@example.com"), ("password", "password123")])
        .await
        .assert_invalid(&["email"]);

    // Suspended user: EXISTING active session cookie MUST ALSO be rejected (not 200 OK!)
    let suspended_session_res = app.get("/your-work").with_cookies_from(&active_login).await;
    assert_ne!(
        suspended_session_res.status(),
        200,
        "Suspended user must NOT retain access via existing active session cookie"
    );

    Ok(())
}

/// Probe 5: Revoked session cookie (cross-user IDOR), path traversal in editor-image/attachment
/// filenames, and OAuth stub state-CSRF / provider mismatch / token replay.
#[laravel::test(app = db_sessions_app)]
async fn probe_session_idor_path_traversal_and_oauth_stub_csrf(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;

    let mut user_a = create!(User::factory() {
        email: "sess.a@example.com",
        password: "password123",
    })
    .await?;
    let mut user_b = create!(User::factory() {
        email: "sess.b@example.com",
        password: "password123",
    })
    .await?;
    let org_a = create_organization_with_defaults(&user_a, "Sess Org A", Some("sess-org-a")).await?;
    update!(user_a {
        active_organization_id: Some(org_a.id),
    })
    .await?;
    let org_b = create_organization_with_defaults(&user_b, "Sess Org B", Some("sess-org-b")).await?;
    update!(user_b {
        active_organization_id: Some(org_b.id),
    })
    .await?;

    let login_a = app
        .post("/login")
        .form([("email", "sess.a@example.com"), ("password", "password123")])
        .await;
    login_a.assert_redirect_to("/your-work");

    let session_a_id: String = db::table("sessions")
        .filter(col("user_id").eq(user_a.id as i64))
        .value("id")
        .await?
        .expect("session_a row exists");

    // User B cannot revoke User A's session ID
    app.delete(format!("/profile/sessions/{session_a_id}"))
        .acting_as(&user_b)
        .await
        .assert_redirect();
    let still_exists: u64 = db::table("sessions")
        .filter(col("id").eq(&session_a_id))
        .count()
        .await?;
    assert_eq!(still_exists, 1, "User B must not delete User A's session");

    // User A revokes own session -> cookie rejected on next request
    app.delete(format!("/profile/sessions/{session_a_id}"))
        .with_cookies_from(&login_a)
        .await
        .assert_redirect();
    app.get("/your-work")
        .with_cookies_from(&login_a)
        .await
        .assert_redirect_to("/login");

    // Path traversal probes on /uploads/editor-images/{file}
    let traversal_paths = [
        "/uploads/editor-images/..%2F..%2F.env",
        "/uploads/editor-images/%2e%2e%2fCargo.toml",
        &format!("/uploads/editor-images/{}_..%2Fsecret.png", org_a.id),
        &format!("/uploads/editor-images/{}_foo%5Cbar.png", org_a.id),
        &format!("/uploads/editor-images/{}_missing.png", org_a.id),
        "/uploads/editor-images/notanid_file.png",
    ];
    for path in traversal_paths {
        let res = app.get(path).acting_as(&user_a).await;
        assert_eq!(res.status(), 404, "Expected 404 for traversal path `{path}`");
    }

    // Path traversal / CRLF probe in attachment upload filename
    app.post("/projects")
        .acting_as(&user_a)
        .json(json!({ "key": "TRAV", "name": "Traversal", "template": "scrum" }))
        .await
        .assert_redirect();
    let proj = Project::first_where(Project::organization_id.eq(org_a.id) & Project::key.eq("TRAV"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org_a.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue = create_issue(CreateIssueParams {
        project: proj,
        reporter: user_a.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Attachment safety".into(),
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

    let att_res = app
        .post(format!("/issues/{}/attachments", issue.id))
        .acting_as(&user_a)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(b"payload".as_slice(), "../../etc/passwd"))
        .await
        .assert_created()
        .json();
    let att_id = att_res["id"].as_u64().unwrap();
    let att_record = AttachmentModel::find_or_fail(att_id).await?;
    assert!(
        att_record
            .storage_path
            .starts_with(&format!("attachments/{}/", issue.id))
            && !att_record.storage_path.contains(".."),
        "storage_path must stay confined: {}",
        att_record.storage_path
    );

    let dl = app
        .get(format!("/attachments/{att_id}?download=1"))
        .acting_as(&user_a)
        .await;
    dl.assert_ok();
    if let Some(cd) = dl.header("content-disposition") {
        assert!(
            !cd.contains('\r') && !cd.contains('\n'),
            "CRLF in Content-Disposition: {cd}"
        );
    }

    // Also probe CRLF / quote injection in attachment filename
    let crlf_res = app
        .post(format!("/issues/{}/attachments", issue.id))
        .acting_as(&user_a)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"payload".as_slice(), "evil\"\r\nX-Injected: true\r\n.txt"),
        )
        .await
        .assert_created()
        .json();
    let crlf_att_id = crlf_res["id"].as_u64().unwrap();
    let crlf_dl = app
        .get(format!("/attachments/{crlf_att_id}?download=1"))
        .acting_as(&user_a)
        .await;
    crlf_dl.assert_ok();
    assert!(
        crlf_dl.header("x-injected").is_none(),
        "Attachment download must not allow CRLF header injection"
    );
    if let Some(cd) = crlf_dl.header("content-disposition") {
        assert!(
            !cd.contains('\r') && !cd.contains('\n'),
            "CRLF in Content-Disposition: {cd}"
        );
    }

    // Live OAuth state-CSRF mismatch & suspended-user probes
    let super_admin = create!(User::factory() { is_super_admin: true }).await?;
    for (slug, cid, secret) in [
        ("github", "gh-csrf-client", "gh-csrf-secret"),
        ("google", "g-csrf-client", "g-csrf-secret"),
    ] {
        app.patch(format!("/admin/system-settings/social-providers/{slug}"))
            .acting_as(&super_admin)
            .json(json!({
                "enabled": true,
                "client_id": cid,
                "client_secret": secret,
            }))
            .await
            .assert_redirect_to("/admin/system-settings");
    }

    let extract_state = |url: &str| -> String {
        url.split('?')
            .nth(1)
            .unwrap_or("")
            .split('&')
            .find_map(|pair| pair.strip_prefix("state="))
            .expect("state param")
            .to_owned()
    };

    let redir_a = app.get("/auth/github/redirect").await;
    redir_a.assert_redirect();
    let state_a = extract_state(redir_a.header("location").unwrap());

    let redir_b = app.get("/auth/github/redirect").await;
    redir_b.assert_redirect();

    // 1. Cross-session state replay (Session B tries Session A's state) -> 403
    app.get(format!("/auth/github/callback?code=fake&state={state_a}"))
        .with_cookies_from(&redir_b)
        .await
        .assert_forbidden();

    // 2. Provider mismatch (github state submitted to google callback) -> 403
    app.get(format!("/auth/google/callback?code=fake&state={state_a}"))
        .with_cookies_from(&redir_a)
        .await
        .assert_forbidden();

    // 3. Callback with tampered state -> 403, and consumed state cannot be replayed -> 403
    app.get("/auth/github/callback?code=fake&state=wrong-state")
        .with_cookies_from(&redir_a)
        .await
        .assert_forbidden();
    app.get(format!("/auth/github/callback?code=fake&state={state_a}"))
        .with_cookies_from(&redir_a)
        .await
        .assert_forbidden();

    // 4. Suspended user cannot sign in via live OAuth
    let mut suspended_oauth = create!(User::factory() {
        email: "suspended.oauth@example.com",
        password: "password123",
    })
    .await?;
    update!(suspended_oauth {
        suspended_at: Some(laravel::now().timestamp()),
    })
    .await?;
    let redir_s = app.get("/auth/github/redirect").await;
    redir_s.assert_redirect();
    let state_s = extract_state(redir_s.header("location").unwrap());
    {
        let _http = laravel::http::client::fake()
            .on_host(
                "github.com",
                laravel::http::client::Response::json(json!({ "access_token": "gh-susp-token" })),
            )
            .on_path(
                "/user",
                laravel::http::client::Response::json(json!({
                    "id": 99001,
                    "login": "suspended",
                    "name": "Suspended",
                    "email": "suspended.oauth@example.com",
                })),
            )
            .on_path(
                "/user/emails",
                laravel::http::client::Response::json(json!([
                    { "email": "suspended.oauth@example.com", "primary": true, "verified": true }
                ])),
            );

        app.get(format!("/auth/github/callback?code=gh-susp-code&state={state_s}"))
            .with_cookies_from(&redir_s)
            .await
            .assert_redirect_to("/login")
            .assert_guest();
    }

    Ok(())
}

/// Probe 6: Cross-org component_ids / fix_version_ids / affects_version_ids isolation on PATCH /issues/{id}.
#[laravel::test]
async fn probe_cross_org_component_and_version_sync_isolation(app: Application) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let owner_b = User::factory().create().await?;

    let org_a = create_organization_with_defaults(&owner_a, "Comp Org A", Some("comp-org-a")).await?;
    let org_b = create_organization_with_defaults(&owner_b, "Comp Org B", Some("comp-org-b")).await?;

    app.post("/projects")
        .acting_as(&owner_a)
        .json(json!({ "key": "CMPA", "name": "Comp A", "template": "scrum" }))
        .await
        .assert_redirect();
    app.post("/projects")
        .acting_as(&owner_b)
        .json(json!({ "key": "CMPB", "name": "Comp B", "template": "scrum" }))
        .await
        .assert_redirect();

    let proj_a = Project::first_where(Project::organization_id.eq(org_a.id) & Project::key.eq("CMPA"))
        .await?
        .unwrap();
    let proj_b = Project::first_where(Project::organization_id.eq(org_b.id) & Project::key.eq("CMPB"))
        .await?
        .unwrap();

    let secret_comp_b = create!(app::models::Component {
        project_id: proj_b.id,
        name: "Secret B Component",
        default_assignee_type: "project_default",
    })
    .await?;
    let secret_ver_b = create!(app::models::Version {
        project_id: proj_b.id,
        name: "Secret B Version 9.9",
        status: app::models::VersionStatus::Unreleased,
    })
    .await?;

    let type_a = IssueType::first_where(IssueType::organization_id.eq(org_a.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue_a = create_issue(CreateIssueParams {
        project: proj_a,
        reporter: owner_a.clone(),
        issue_type_id: type_a.id,
        status_id: None,
        priority_id: None,
        summary: "Org A issue".into(),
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

    // Attacker in Org A tries to attach Org B's component and version to Org A's issue
    let _res = app
        .patch(format!("/issues/{}", issue_a.id))
        .acting_as(&owner_a)
        .json(json!({
            "component_ids": [secret_comp_b.id],
            "fix_version_ids": [secret_ver_b.id],
            "affects_version_ids": [secret_ver_b.id],
        }))
        .await;

    let mut reloaded = Issue::find_or_fail(issue_a.id).await?;
    reloaded
        .load((Issue::components, Issue::fix_versions, Issue::affects_versions))
        .await?;
    assert!(
        reloaded.components.is_empty(),
        "Foreign project/org component must NOT be synced onto issue"
    );
    assert!(
        reloaded.fix_versions.is_empty(),
        "Foreign project/org fix_version must NOT be synced onto issue"
    );
    assert!(
        reloaded.affects_versions.is_empty(),
        "Foreign project/org affects_version must NOT be synced onto issue"
    );

    Ok(())
}
