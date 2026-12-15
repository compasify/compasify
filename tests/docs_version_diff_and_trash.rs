use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    OrgRole, Organization, OrganizationMember, Page, PageAsset, PageVersion, PageVersionReason, Project, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

struct Fixture {
    owner: User,
    member: User,
    viewer: User,
    outsider: User,
    project: Project,
}

async fn add_member(org: &Organization, user: &User, role: OrgRole) -> laravel::Result<()> {
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: user.id,
        role,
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

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let member = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Docs Phase 2 Org", Some("docs-p2-org")).await?;
    add_member(&org, &member, OrgRole::Member).await?;
    add_member(&org, &viewer, OrgRole::Member).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DOCP", "name": "Docs Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DOCP"))
        .await?
        .expect("project created");
    assign_role(&org, &project, &member, "Developers").await?;
    assign_role(&org, &project, &viewer, "Viewers").await?;

    Ok(Fixture {
        owner,
        member,
        viewer,
        outsider,
        project,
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

fn doc_blocks(blocks: Vec<Value>) -> Value {
    json!({ "type": "doc", "content": blocks })
}

fn h(level: u8, text: &str) -> Value {
    json!({ "type": "heading", "attrs": { "level": level }, "content": [{ "type": "text", "text": text }] })
}

fn p(text: &str) -> Value {
    json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] })
}

#[laravel::test]
async fn named_versions_visual_diff_and_restore_preserves_pre_restore_snapshot(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let page_id = create_page(
        &app,
        &f.member,
        "/docs",
        json!({
            "title": "Architecture Spec v1",
            "content_json": doc_blocks(vec![
                h(1, "Overview"),
                p("The legacy queue processes jobs slowly."),
                p("This legacy section will be removed.")
            ])
        }),
    )
    .await;

    let v1 = PageVersion::query()
        .filter(PageVersion::page_id.eq(page_id))
        .order_by(PageVersion::version_number.asc())
        .first()
        .await?
        .expect("initial version exists");

    // Edit content and save a snapshot with empty body (backward compatibility).
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({
            "title": "Architecture Spec v2",
            "content_json": doc_blocks(vec![
                h(1, "Overview"),
                p("The new worker processes jobs quickly.")
            ]),
            "expected_version": 1
        }))
        .await
        .assert_ok();

    let v2_res = app
        .post(format!("/docs/{page_id}/versions"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_status(201)
        .json();
    assert_eq!(v2_res["version"]["snapshot_reason"], "manual");
    assert!(v2_res["version"]["version_name"].is_null());

    // Edit again and create a Named Version with note (verifying trimming).
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({
            "title": "Architecture Spec v3",
            "content_json": doc_blocks(vec![
                h(1, "Overview"),
                p("The new worker processes jobs reliably and fast."),
                p("Added observability metrics for latency.")
            ]),
            "expected_version": 2
        }))
        .await
        .assert_ok();

    let v3_res = app
        .post(format!("/docs/{page_id}/versions"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({
            "version_name": "  v1.0 Sign-off  ",
            "version_note": "  Finalized worker architecture and metrics.  "
        }))
        .await
        .assert_status(201)
        .json();
    let v3_id = v3_res["version"]["id"].as_u64().unwrap();
    assert_eq!(v3_res["version"]["version_name"], "v1.0 Sign-off");
    assert_eq!(
        v3_res["version"]["version_note"],
        "Finalized worker architecture and metrics."
    );

    // Oversized version_name is rejected with 422.
    app.post(format!("/docs/{page_id}/versions"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "version_name": "a".repeat(161) }))
        .await
        .assert_status(422);

    // PATCH updates version name & note.
    let v2_id = v2_res["version"]["id"].as_u64().unwrap();
    let patched = app
        .patch(format!("/docs/{page_id}/versions/{v2_id}"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({
            "version_name": "  Draft 2  ",
            "version_note": "  Removed legacy queue notes  "
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(patched["version"]["version_name"], "Draft 2");
    assert_eq!(patched["version"]["version_note"], "Removed legacy queue notes");

    // Outsider cannot read or diff versions.
    app.get(format!("/docs/{page_id}/versions/diff?from={}&to={v3_id}", v1.id))
        .acting_as(&f.outsider)
        .await
        .assert_status(404);

    // Visual diff between v1 and v3.
    let diff = app
        .get(format!("/docs/{page_id}/versions/diff?from={}&to={v3_id}", v1.id))
        .acting_as(&f.viewer)
        .await
        .assert_ok()
        .json();
    assert_eq!(diff["title_changed"], true);
    assert_eq!(diff["old_title"], "Architecture Spec v1");
    assert_eq!(diff["new_title"], "Architecture Spec v3");
    assert_eq!(diff["from_version"]["id"], v1.id);
    assert_eq!(diff["to_version"]["id"], v3_id);
    assert_eq!(diff["to_version"]["version_name"], "v1.0 Sign-off");

    let blocks = diff["blocks"].as_array().unwrap();
    assert_eq!(blocks[0]["kind"], "unchanged");
    assert_eq!(blocks[0]["node_type"], "heading");
    assert_eq!(blocks[1]["kind"], "modified");
    let inline = blocks[1]["inline_diff"].as_array().unwrap();
    assert!(inline.iter().any(|seg| seg["kind"] == "removed"));
    assert!(inline.iter().any(|seg| seg["kind"] == "added"));
    assert!(inline.iter().any(|seg| seg["kind"] == "unchanged"));
    assert_eq!(blocks[2]["kind"], "modified");
    assert_eq!(diff["unchanged_count"], 1);
    assert_eq!(diff["modified_count"], 2);

    // Cross-page version ID returns 404.
    let other_page_id = create_page(&app, &f.member, "/docs", json!({ "title": "Other Page" })).await;
    let other_v = PageVersion::first_where(PageVersion::page_id.eq(other_page_id))
        .await?
        .expect("other page initial version");
    app.get(format!(
        "/docs/{other_page_id}/versions/diff?from={}&to={v3_id}",
        other_v.id
    ))
    .acting_as(&f.member)
    .await
    .assert_status(404);

    // Missing query params return 422.
    app.get(format!("/docs/{page_id}/versions/diff"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_status(422);

    // Restore v1 and verify PreRestore snapshot is recorded.
    let restored = app
        .post(format!("/docs/{page_id}/versions/{}/restore", v1.id))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(restored["title"], "Architecture Spec v1");
    assert_eq!(restored["restored_from"], v1.version_number);

    let latest = PageVersion::query()
        .filter(PageVersion::page_id.eq(page_id))
        .order_by(PageVersion::version_number.desc())
        .first()
        .await?
        .unwrap();
    assert_eq!(latest.snapshot_reason, PageVersionReason::PreRestore);
    assert_eq!(latest.title, "Architecture Spec v3");

    Ok(())
}

#[laravel::test]
async fn workspace_trash_list_policy_and_orphan_child_restore(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    let parent_id = create_page(&app, &f.owner, "/docs", json!({ "title": "Workspace Parent" })).await;
    let child_id = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Workspace Child", "parent_id": parent_id }),
    )
    .await;
    let grandchild_id = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Workspace Grandchild", "parent_id": child_id }),
    )
    .await;
    let private_id = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Owner Secret Doc", "access": "private" }),
    )
    .await;
    let project_doc_id = create_page(
        &app,
        &f.owner,
        &format!("/projects/{}/docs", f.project.id),
        json!({ "title": "Project Only Doc" }),
    )
    .await;

    // Soft-delete workspace subtree, private doc, and project doc.
    for id in [parent_id, private_id, project_doc_id] {
        app.delete(format!("/docs/{id}"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .await
            .assert_ok();
    }

    // Non-owner non-admin member sees public trashed workspace docs, NOT owner's private doc or project doc.
    let member_list = app
        .get("/docs/trash")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let member_ids: Vec<u64> = member_list["docs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_u64().unwrap())
        .collect();
    assert!(member_ids.contains(&parent_id));
    assert!(member_ids.contains(&child_id));
    assert!(member_ids.contains(&grandchild_id));
    assert!(!member_ids.contains(&private_id));
    assert!(!member_ids.contains(&project_doc_id));
    assert_eq!(member_list["canPurge"], false);
    for item in member_list["docs"].as_array().unwrap() {
        assert_eq!(item["can_restore"], false);
        assert_eq!(item["can_purge"], false);
    }

    // Outsider (orgless) cannot view, restore, or purge workspace trash.
    app.get("/docs/trash")
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    app.post("/docs/trash/restore")
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .json(json!({ "id": parent_id }))
        .await
        .assert_status(403);
    app.delete(format!("/docs/trash/purge?id={parent_id}"))
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .await
        .assert_status(403);

    // Owner (org admin) sees all trashed workspace docs including own private doc.
    let owner_list = app
        .get("/docs/trash")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let owner_ids: Vec<u64> = owner_list["docs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_u64().unwrap())
        .collect();
    assert!(owner_ids.contains(&parent_id));
    assert!(owner_ids.contains(&private_id));
    assert!(!owner_ids.contains(&project_doc_id));
    assert_eq!(owner_list["canPurge"], true);

    // Non-owner non-admin cannot restore public doc (403) or private doc (404).
    app.post("/docs/trash/restore")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "id": parent_id }))
        .await
        .assert_status(403);
    app.post("/docs/trash/restore")
        .acting_as(&f.member)
        .header("accept", "application/json")
        .json(json!({ "id": private_id }))
        .await
        .assert_status(404);

    // Restore child while parent remains trashed -> child.parent_id cleared to NULL, grandchild keeps parent_id = child_id.
    app.post("/docs/trash/restore")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "id": child_id }))
        .await
        .assert_ok()
        .assert_json_path("restored", true);

    let restored_child = Page::find_or_fail(child_id).await?;
    let restored_grandchild = Page::find_or_fail(grandchild_id).await?;
    let still_trashed_parent = Page::find_or_fail(parent_id).await?;
    assert!(restored_child.deleted_at.is_none());
    assert_eq!(restored_child.parent_id, None);
    assert!(restored_grandchild.deleted_at.is_none());
    assert_eq!(restored_grandchild.parent_id, Some(child_id));
    assert!(still_trashed_parent.deleted_at.is_some());

    // Restored child appears in live workspace docs tree at root level.
    app.get(format!("/docs/{child_id}"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("parent_id", Value::Null);

    Ok(())
}

#[laravel::test]
async fn workspace_trash_purge_subtree_deletes_assets_and_enforces_descendant_policy(
    app: Application,
) -> laravel::Result<()> {
    let local_disk = storage::fake("local")?;
    let f = fixture(&app).await?;

    // 1. Subtree containing another user's Private doc rejects purge with 403.
    let mixed_parent = create_page(&app, &f.owner, "/docs", json!({ "title": "Mixed Parent" })).await;
    let member_private_child = create_page(
        &app,
        &f.member,
        "/docs",
        json!({ "title": "Member Private Child", "parent_id": mixed_parent, "access": "private" }),
    )
    .await;
    app.delete(format!("/docs/{mixed_parent}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();

    app.delete(format!("/docs/trash/purge?id={mixed_parent}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    assert!(Page::find(mixed_parent).await?.is_some());
    assert!(Page::find(member_private_child).await?.is_some());

    // 2. Clean subtree with PageAssets on both parent & child: non-admin rejected, admin purge deletes DB rows & files.
    let parent = create_page(&app, &f.member, "/docs", json!({ "title": "Asset Parent" })).await;
    let child = create_page(
        &app,
        &f.member,
        "/docs",
        json!({ "title": "Asset Child", "parent_id": parent }),
    )
    .await;

    let parent_asset_res = app
        .post(format!("/docs/{parent}/assets"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .attach("file", Attachment::fake_image("parent.png", 8, 8))
        .await
        .assert_status(201)
        .json();
    let child_asset_res = app
        .post(format!("/docs/{child}/assets"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .attach("file", Attachment::fake_image("child.png", 8, 8))
        .await
        .assert_status(201)
        .json();

    let parent_asset = PageAsset::find_or_fail(parent_asset_res["id"].as_u64().unwrap()).await?;
    let child_asset = PageAsset::find_or_fail(child_asset_res["id"].as_u64().unwrap()).await?;
    local_disk.assert_exists(&parent_asset.storage_path).await;
    local_disk.assert_exists(&child_asset.storage_path).await;

    // Member (page owner, not org admin) soft-deletes parent subtree.
    app.delete(format!("/docs/{parent}"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // Member cannot permanently purge even their own page.
    app.delete(format!("/docs/trash/purge?id={parent}"))
        .acting_as(&f.member)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    local_disk.assert_exists(&parent_asset.storage_path).await;

    // Org admin purges the subtree.
    app.delete(format!("/docs/trash/purge?id={parent}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("purged", true);

    assert!(Page::find(parent).await?.is_none());
    assert!(Page::find(child).await?.is_none());
    assert!(PageAsset::find(parent_asset.id).await?.is_none());
    assert!(PageAsset::find(child_asset.id).await?.is_none());
    local_disk.assert_missing(&parent_asset.storage_path).await;
    local_disk.assert_missing(&child_asset.storage_path).await;

    Ok(())
}
