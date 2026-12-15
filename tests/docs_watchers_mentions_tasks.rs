#![recursion_limit = "256"]

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::mail::PageNotificationMail;
use app::models::{
    Notification, NotificationEmailMode, NotificationPreference, OrgRole, Organization, OrganizationMember, Page,
    PageAsset, PageLabel, PageLabelAssignment, PageWatcher, PersonalApiToken, Project, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
use app::services::{docs, file_storage};
use laravel::db::Json as DbJson;
use laravel::http::client::Attachment;
use laravel::mail;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

struct Fixture {
    org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    outsider: User,
    project: Project,
    dev_token: String,
    viewer_token: String,
}

async fn add_member(org: &Organization, user: &User) -> laravel::Result<()> {
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: user.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(())
}

async fn assign_role(org: &Organization, project: &Project, user: &User, role_name: &str) -> laravel::Result<()> {
    let role = ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq(role_name))
        .await?
        .expect("role exists");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: role.id,
        subject_type: SubjectType::User,
        subject_id: user.id,
    })
    .await?;
    Ok(())
}

async fn create_api_token(user: &User, name: &str) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    let prefix = raw[..12].to_owned();
    create!(PersonalApiToken {
        user_id: user.id,
        name,
        token_prefix: &prefix,
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Watchers Org", Some("watchers-org")).await?;
    for user in [&dev, &viewer, &outsider] {
        add_member(&org, user).await?;
    }

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DOC", "name": "Docs Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DOC"))
        .await?
        .expect("project created");
    assign_role(&org, &project, &dev, "Developers").await?;
    assign_role(&org, &project, &viewer, "Viewers").await?;

    let dev_token = create_api_token(&dev, "dev-token").await?;
    let viewer_token = create_api_token(&viewer, "viewer-token").await?;

    Ok(Fixture {
        org,
        owner,
        dev,
        viewer,
        outsider,
        project,
        dev_token,
        viewer_token,
    })
}

async fn create_page(app: &Application, user: &User, url: &str, body: Value) -> u64 {
    app.post(url)
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap()
}

fn mention_doc(user_ids: &[u64], suffix: &str) -> Value {
    let mut content: Vec<Value> = user_ids
        .iter()
        .map(|uid| json!({ "type": "mention", "attrs": { "id": uid.to_string(), "label": format!("User {uid}") } }))
        .collect();
    content.push(json!({ "type": "text", "text": format!(" {suffix}") }));
    json!({
        "type": "doc",
        "content": [{ "type": "paragraph", "content": content }]
    })
}

#[laravel::test]
async fn mention_deltas_across_save_content_and_web_api_comment_updates(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let f = fixture(&app).await?;
    let docs_url = format!("/projects/{}/docs", f.project.id);
    let page_id = create_page(&app, &f.dev, &docs_url, json!({ "title": "Mention Spec" })).await;

    // 1. save_content initial mention of viewer -> 1 notification
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": mention_doc(&[f.viewer.id], "please review"),
            "expected_version": 1
        }))
        .await
        .assert_ok();

    let count_viewer_mentions = || async {
        Notification::query()
            .filter(Notification::user_id.eq(f.viewer.id) & Notification::event_type.eq("page_mentioned"))
            .count()
            .await
    };
    assert_eq!(count_viewer_mentions().await?, 1);

    // 2. Repeated 800ms autosaves keeping the same mention produce 0 duplicates
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": mention_doc(&[f.viewer.id], "autosave 1"),
            "expected_version": 2
        }))
        .await
        .assert_ok();
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": mention_doc(&[f.viewer.id], "autosave 2"),
            "expected_version": 3
        }))
        .await
        .assert_ok();
    assert_eq!(count_viewer_mentions().await?, 1);

    // 3. Adding owner in autosave notifies ONLY owner (not viewer again)
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": mention_doc(&[f.viewer.id, f.owner.id], "also owner"),
            "expected_version": 4
        }))
        .await
        .assert_ok();
    assert_eq!(count_viewer_mentions().await?, 1);
    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(f.owner.id) & Notification::event_type.eq("page_mentioned"))
            .count()
            .await?,
        1
    );

    // 4. Web comment store & update delta
    let comment = app
        .post(format!("/docs/{page_id}/comments"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "body_json": mention_doc(&[f.viewer.id], "initial comment") }))
        .await
        .assert_status(201)
        .json();
    let comment_id = comment["id"].as_u64().unwrap();
    assert_eq!(count_viewer_mentions().await?, 2);

    // Edit comment keeping viewer and adding owner -> only owner gets notified
    app.patch(format!("/docs/{page_id}/comments/{comment_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "body_json": mention_doc(&[f.viewer.id, f.owner.id], "edited comment") }))
        .await
        .assert_ok();
    assert_eq!(count_viewer_mentions().await?, 2);
    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(f.owner.id) & Notification::event_type.eq("page_mentioned"))
            .count()
            .await?,
        2
    );

    // 5. API v1 comment update delta (and self-mention suppression)
    let api_comment = app
        .post(format!("/api/v1/docs/{page_id}/comments"))
        .header("authorization", format!("Bearer {}", f.dev_token))
        .header("accept", "application/json")
        .json(json!({ "body_json": mention_doc(&[f.dev.id], "self note") }))
        .await
        .assert_status(201)
        .json();
    let api_comment_id = api_comment["id"].as_u64().unwrap();
    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(f.dev.id) & Notification::event_type.eq("page_mentioned"))
            .count()
            .await?,
        0
    );

    app.patch(format!("/api/v1/docs/{page_id}/comments/{api_comment_id}"))
        .header("authorization", format!("Bearer {}", f.dev_token))
        .header("accept", "application/json")
        .json(json!({ "body_json": mention_doc(&[f.dev.id, f.viewer.id, f.outsider.id], "added viewer & outsider") }))
        .await
        .assert_ok();
    // viewer can view -> notified; outsider cannot view project doc -> suppressed
    assert_eq!(count_viewer_mentions().await?, 3);
    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(f.outsider.id) & Notification::event_type.eq("page_mentioned"))
            .count()
            .await?,
        0
    );

    Ok(())
}

#[laravel::test]
async fn watchers_subtree_cooldown_mutes_and_preferences(app: Application) -> laravel::Result<()> {
    let mailer = mail::fake();
    let f = fixture(&app).await?;

    let parent_id = create_page(&app, &f.dev, "/docs", json!({ "title": "Parent Guide" })).await;
    let child_id = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({ "title": "Child Guide", "parent_id": parent_id }),
    )
    .await;

    // Viewer watches parent with include_subpages = true; owner watches child directly via API v1
    app.post(format!("/docs/{parent_id}/watchers"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "include_subpages": true }))
        .await
        .assert_ok()
        .assert_json_path("watching", true)
        .assert_json_path("include_subpages", true);

    app.post(format!("/api/v1/docs/{child_id}/watchers"))
        .header("authorization", format!("Bearer {}", f.dev_token))
        .header("accept", "application/json")
        .json(json!({ "user_id": f.owner.id, "include_subpages": false }))
        .await
        .assert_ok()
        .assert_json_path("watching", true);

    // Non-manager cannot add another user as watcher
    app.post(format!("/docs/{child_id}/watchers"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "user_id": f.outsider.id }))
        .await
        .assert_status(403);

    // Owner sets email_mode = Digest so no instant email is sent to owner
    let mut owner_pref = NotificationPreference::for_user_in_org(f.owner.id, f.org.id).await?;
    update!(owner_pref {
        email_mode: NotificationEmailMode::Digest
    })
    .await?;

    // Save child content -> viewer (subtree watcher) and owner (direct watcher) get 1 page_updated each
    app.patch(format!("/docs/{child_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Update 1" }] }] },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(f.viewer.id) & Notification::event_type.eq("page_updated"))
            .count()
            .await?,
        1
    );
    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(f.owner.id) & Notification::event_type.eq("page_updated"))
            .count()
            .await?,
        1
    );
    // Instant email went to viewer, NOT to owner (Digest)
    mailer.assert_sent_times::<PageNotificationMail>(1);

    // Second autosave within 300s cooldown emits 0 additional page_updated notifications
    app.patch(format!("/docs/{child_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Update 2" }] }] },
            "expected_version": 2
        }))
        .await
        .assert_ok();
    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(f.viewer.id) & Notification::event_type.eq("page_updated"))
            .count()
            .await?,
        1
    );

    // Mute child for viewer; comment on child -> owner notified, viewer suppressed
    app.post(format!("/docs/{child_id}/mute"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("muted", true);

    app.post(format!("/docs/{child_id}/comments"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "body_text": "Comment while muted" }))
        .await
        .assert_status(201);

    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(f.owner.id) & Notification::event_type.eq("page_commented"))
            .count()
            .await?,
        1
    );
    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(f.viewer.id) & Notification::event_type.eq("page_commented"))
            .count()
            .await?,
        0
    );

    // Unmute & unwatch
    app.delete(format!("/docs/{child_id}/mute"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("muted", false);
    app.delete(format!("/docs/{parent_id}/watchers"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("watching", false);
    assert!(!PageWatcher::is_watching(parent_id, f.viewer.id).await?);

    // Viewer watching check via API v1
    app.get(format!("/api/v1/docs/{child_id}/watchers"))
        .header("authorization", format!("Bearer {}", f.viewer_token))
        .await
        .assert_ok()
        .assert_json_count_at("watchers", 1);

    Ok(())
}

#[laravel::test]
async fn duplicate_page_subtree_clones_assets_independently_and_skips_private_children(
    app: Application,
) -> laravel::Result<()> {
    let local_disk = storage::fake("local")?;
    let f = fixture(&app).await?;

    let root_id = create_page(&app, &f.dev, "/docs", json!({ "title": "Root Handbook" })).await;
    let public_child = create_page(
        &app,
        &f.dev,
        "/docs",
        json!({ "title": "Public Child", "parent_id": root_id }),
    )
    .await;
    let _private_child = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Owner Private Child", "parent_id": root_id, "access": "private" }),
    )
    .await;

    let asset = app
        .post(format!("/docs/{root_id}/assets"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::fake_image("arch.png", 8, 8))
        .await
        .assert_status(201)
        .json();
    let src_asset_id = asset["id"].as_u64().unwrap();
    let src_asset = PageAsset::find_or_fail(src_asset_id).await?;

    let label = create!(PageLabel {
        organization_id: f.org.id,
        name: "handbook",
        color: "#0C66E4",
    })
    .await?;
    create!(PageLabelAssignment {
        organization_id: f.org.id,
        page_id: root_id,
        page_label_id: label.id,
        created_at: laravel::now(),
    })
    .await?;

    let mut root_page = Page::find_or_fail(root_id).await?;
    update!(root_page {
        properties: json!({ "summary": "Handbook summary", "owner": "Platform" })
    })
    .await?;

    app.patch(format!("/docs/{root_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "image", "attrs": { "src": asset["url"], "alt": "Arch" } },
                    { "type": "pageEmbed", "attrs": { "page_id": public_child, "title": "Public Child" } }
                ]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    let dup = app
        .post(format!("/docs/{root_id}/duplicate"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "include_subpages": true, "title": "Cloned Handbook" }))
        .await
        .assert_status(201)
        .json();
    let dup_root_id = dup["id"].as_u64().unwrap();
    assert_eq!(dup["title"], "Cloned Handbook");
    assert_eq!(dup["properties"]["summary"], "Handbook summary");

    let dup_children = Page::query()
        .filter(Page::parent_id.eq(dup_root_id) & Page::deleted_at.is_null())
        .get()
        .await?;
    // Private child owned by owner must NOT be cloned by dev
    assert_eq!(dup_children.len(), 1);
    assert_eq!(dup_children[0].title, "Public Child");

    let dup_root = Page::find_or_fail(dup_root_id).await?;
    let dup_asset = PageAsset::first_where(PageAsset::page_id.eq(dup_root_id))
        .await?
        .expect("cloned asset exists");
    assert_ne!(dup_asset.id, src_asset.id);
    assert_ne!(dup_asset.storage_path, src_asset.storage_path);
    local_disk.assert_exists(&dup_asset.storage_path).await;

    // Cloned content rewrote image src and pageEmbed page_id to new clones
    let dup_doc_str = serde_json::to_string(&dup_root.content_json).unwrap();
    assert!(dup_doc_str.contains(&dup_asset.url()));
    assert!(!dup_doc_str.contains(&src_asset.url()));
    assert_eq!(
        dup_root.content_json["content"][1]["attrs"]["page_id"],
        dup_children[0].id
    );

    // Deleting source asset leaves cloned asset completely intact and servable
    app.delete(format!("/docs/{root_id}/assets/{src_asset_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();
    let _ = file_storage::disk_for_stored(&dup_asset.storage_disk)
        .await?
        .get(&dup_asset.storage_path)
        .await?;
    app.get(dup_asset.url()).acting_as(&f.viewer).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn bulk_move_preserves_hierarchy_rejects_cycles_and_restore_clears_trashed_parent(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let docs_url = format!("/projects/{}/docs", f.project.id);

    let target_folder = create_page(&app, &f.dev, &docs_url, json!({ "title": "Target Folder" })).await;
    let parent = create_page(&app, &f.dev, &docs_url, json!({ "title": "Parent" })).await;
    let child = create_page(
        &app,
        &f.dev,
        &docs_url,
        json!({ "title": "Child", "parent_id": parent }),
    )
    .await;

    // Cycle guard: cannot move parent into child
    app.post("/docs/bulk/move")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "page_ids": [parent], "parent_id": child }))
        .await
        .assert_status(422);

    // Bulk move with BOTH parent and child selected preserves parent-child hierarchy!
    app.post("/docs/bulk/move")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "page_ids": [parent, child], "parent_id": target_folder }))
        .await
        .assert_ok();

    assert_eq!(Page::find_or_fail(parent).await?.parent_id, Some(target_folder));
    assert_eq!(Page::find_or_fail(child).await?.parent_id, Some(parent));

    // Delete target_folder (soft-deleting parent & child too), then restore child alone -> parent_id cleared to NULL
    app.delete(format!("/docs/{target_folder}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok();
    let child_trashed = Page::find_or_fail(child).await?;
    assert!(child_trashed.is_deleted());
    docs::restore_from_trash(&child_trashed).await?;
    let child_restored = Page::find_or_fail(child).await?;
    assert!(!child_restored.is_deleted());
    assert_eq!(child_restored.parent_id, None);

    Ok(())
}

#[laravel::test]
async fn inline_tasks_sync_toggle_and_frontmatter_properties_and_api_v1_endpoints(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    // 1. Create page via API v1 with markdown frontmatter properties + inline task
    let created = app
        .post("/api/v1/pages")
        .header("authorization", format!("Bearer {}", f.dev_token))
        .header("accept", "application/json")
        .json(json!({
            "title": "API Frontmatter Page",
            "content_markdown": "---\nsummary: API summary\nowner: Platform Team\nteam: Core\n---\n\n- [ ] Ship feature @User <!-- date:2026-12-25 -->\n"
        }))
        .await
        .assert_status(201)
        .json();
    let api_page_id = created["id"].as_u64().unwrap();
    assert_eq!(created["properties"]["summary"], "API summary");
    assert_eq!(created["properties"]["owner"], "Platform Team");
    assert_eq!(created["properties"]["custom"]["team"], "Core");

    // 2. Patch content with explicit assignee_id + due_date taskItem
    app.patch(format!("/docs/{api_page_id}/content"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "taskList",
                    "content": [{
                        "type": "taskItem",
                        "attrs": { "checked": false, "assignee_id": f.viewer.id, "due_date": "2026-12-28" },
                        "content": [{
                            "type": "paragraph",
                            "content": [
                                { "type": "text", "text": "Verify release " },
                                { "type": "mention", "attrs": { "id": f.viewer.id.to_string(), "label": "Viewer" } },
                                { "type": "text", "text": " " },
                                { "type": "dateInline", "attrs": { "date": "2026-12-28" } }
                            ]
                        }]
                    }]
                }]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    let pending = app
        .get(format!(
            "/docs/macros/inline-tasks?scope=page&page_id={api_page_id}&status=pending"
        ))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    let tasks = pending["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0]["task_key"], "t-0");
    assert_eq!(tasks[0]["assignee_id"], f.viewer.id);
    assert_eq!(tasks[0]["due_date"], "2026-12-28");

    // Toggle inline task -> checked becomes true and disappears from pending
    app.post(format!("/docs/{api_page_id}/inline-tasks/t-0/toggle"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "checked": true }))
        .await
        .assert_ok()
        .assert_json_path("checked", true)
        .assert_json_path("content_version", 3);

    let pending_after = app
        .get(format!(
            "/docs/macros/inline-tasks?scope=page&page_id={api_page_id}&status=pending"
        ))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    assert_eq!(pending_after["tasks"].as_array().unwrap().len(), 0);

    let completed_after = app
        .get(format!(
            "/docs/macros/inline-tasks?scope=page&page_id={api_page_id}&status=completed"
        ))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    assert_eq!(completed_after["tasks"].as_array().unwrap().len(), 1);

    // 3. API v1 named versions & diff
    let v1 = app
        .post(format!("/api/v1/docs/{api_page_id}/versions"))
        .header("authorization", format!("Bearer {}", f.dev_token))
        .header("accept", "application/json")
        .json(json!({ "version_name": "v1.0", "version_note": "Initial" }))
        .await
        .assert_status(201)
        .json();
    let v1_id = v1["version"]["id"].as_u64().unwrap();
    assert_eq!(v1["version"]["version_name"], "v1.0");

    let empty_body_ver = app
        .post(format!("/api/v1/docs/{api_page_id}/versions"))
        .header("authorization", format!("Bearer {}", f.dev_token))
        .header("accept", "application/json")
        .await
        .assert_status(201)
        .json();
    let v2_id = empty_body_ver["version"]["id"].as_u64().unwrap();

    app.get(format!(
        "/api/v1/docs/{api_page_id}/versions/diff?from={v1_id}&to={v2_id}"
    ))
    .header("authorization", format!("Bearer {}", f.viewer_token))
    .await
    .assert_ok()
    .assert_json_path("from_version.id", v1_id)
    .assert_json_path("to_version.id", v2_id);

    // 4. Import .md with frontmatter properties & inline task
    let _local = storage::fake("local")?;
    let md_bytes = b"---\ntitle: Imported Tasks & Props\nsummary: Imported summary\nowner: Docs Team\nteam: Infra\n---\n\n- [ ] Imported inline task <!-- date:2026-12-30 -->\n".to_vec();
    let imp = app
        .post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(md_bytes, "imported-props.md"))
        .await
        .assert_status(201)
        .json();
    let imp_id = imp["pages"][0]["id"].as_u64().unwrap();
    let imp_page = Page::find_or_fail(imp_id).await?;
    assert_eq!(imp_page.properties["summary"], "Imported summary");
    assert_eq!(imp_page.properties["owner"], "Docs Team");
    assert_eq!(imp_page.properties["custom"]["team"], "Infra");

    let imp_tasks = app
        .get(format!(
            "/docs/macros/inline-tasks?scope=page&page_id={imp_id}&status=pending"
        ))
        .acting_as(&f.dev)
        .await
        .assert_ok()
        .json();
    assert_eq!(imp_tasks["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(imp_tasks["tasks"][0]["due_date"], "2026-12-30");

    // 5. Bulk archive & bulk delete
    app.post("/docs/bulk/archive")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "page_ids": [imp_id], "archived": true }))
        .await
        .assert_ok();
    assert!(Page::find_or_fail(imp_id).await?.is_archived());

    app.post("/docs/bulk/delete")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "page_ids": [imp_id] }))
        .await
        .assert_ok();
    assert!(Page::find_or_fail(imp_id).await?.is_deleted());

    Ok(())
}
