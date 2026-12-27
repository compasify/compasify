//! Spaces that require approval before publishing: what is held back, what an approval publishes,
//! and what people outside the organization are shown.

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    Notification, OrgRole, Organization, OrganizationMember, Page, PageSpace, PageVersion, PageVersionReason,
    PersonalApiToken, Project, ServicePortal, User,
};
use compasify_approvals::{ApprovalFinished, ApprovalRequest};
use compasify_docs::events::PagePublished;
use compasify_docs::services::page_search::DocsVisibility;
use laravel::db::Json as DbJson;
use laravel::event;
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

struct Fixture {
    org: Organization,
    owner: User,
    author: User,
    reviewer: User,
    reader: User,
}

async fn member(org: &Organization) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: user.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(user)
}

/// An organization with the space `GATED`, which requires approval, and the space `FREE`. The
/// author edits both; the reviewer and the reader only read them.
async fn fixture(app: &Application, settings: Value) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "Publishing Org", Some("publishing-org")).await?;
    let f = Fixture {
        author: member(&org).await?,
        reviewer: member(&org).await?,
        reader: member(&org).await?,
        owner,
        org,
    };
    for (key, settings) in [("GATED", settings), ("FREE", json!({}))] {
        app.post("/docs/spaces")
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "key": key, "name": key, "kind": "workspace", "settings": settings }))
            .await
            .assert_status(201);
        let mut grants = vec![json!({ "subject_type": "org_members", "subject_id": 0, "permission": "view_space" })];
        for permission in ["create_edit_pages", "restrict_pages"] {
            grants.push(json!({ "subject_type": "user", "subject_id": f.author.id, "permission": permission }));
        }
        app.put(format!("/docs/spaces/{key}/permissions"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "grants": grants }))
            .await
            .assert_ok();
    }
    Ok(f)
}

fn gated() -> Value {
    json!({ "require_approval_to_publish": true })
}

fn doc(text: &str) -> Value {
    json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": text }] }] })
}

async fn require_approval(app: &Application, f: &Fixture, required: bool) {
    app.patch("/docs/spaces/GATED")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "settings": { "require_approval_to_publish": required } }))
        .await
        .assert_ok();
}

async fn create_page(app: &Application, user: &User, body: Value) -> u64 {
    app.post("/docs")
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap()
}

async fn policy(app: &Application, f: &Fixture, space: &str, text: &str) -> u64 {
    create_page(
        app,
        &f.author,
        json!({ "space_key": space, "title": "Leave policy", "content_json": doc(text) }),
    )
    .await
}

async fn save(app: &Application, user: &User, page_id: u64, title: &str, content: Value) -> laravel::Result<()> {
    let version = Page::find_or_fail(page_id).await?.content_version;
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(user)
        .header("accept", "application/json")
        .json(json!({ "title": title, "content_json": content, "expected_version": version }))
        .await
        .assert_ok();
    // The title has a route of its own.
    app.patch(format!("/docs/{page_id}"))
        .acting_as(user)
        .header("accept", "application/json")
        .json(json!({ "title": title }))
        .await
        .assert_ok();
    Ok(())
}

async fn update_page(app: &Application, user: &User, page_id: u64) -> (u16, Value) {
    let response = app
        .post(format!("/docs/{page_id}/versions"))
        .acting_as(user)
        .header("accept", "application/json")
        .json(json!({}))
        .await;
    (response.status().as_u16(), response.json())
}

async fn send(app: &Application, f: &Fixture, page_id: u64, publish: Option<Value>) -> Value {
    let mut body = json!({ "reviewer_ids": [f.reviewer.id] });
    if let Some(publish) = publish {
        body["publish"] = publish;
    }
    app.post(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(201)
        .json()
}

async fn answer(app: &Application, f: &Fixture, page_id: u64, decision: &str) -> Value {
    app.post(format!("/docs/{page_id}/approvals/decide"))
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .json(json!({ "decision": decision }))
        .await
        .assert_ok()
        .json()
}

async fn approve(app: &Application, f: &Fixture, page_id: u64) -> Value {
    send(app, f, page_id, None).await;
    answer(app, f, page_id, "approved").await
}

async fn share(app: &Application, user: &User, page_id: u64) -> (u16, Value) {
    let response = app
        .post(format!("/docs/{page_id}/public-links"))
        .acting_as(user)
        .header("accept", "application/json")
        .json(json!({ "include_subpages": true }))
        .await;
    (response.status().as_u16(), response.json())
}

async fn public_link(app: &Application, user: &User, page_id: u64) -> String {
    let (status, body) = share(app, user, page_id).await;
    assert_eq!(status, 201, "{body}");
    body["link"]["token"].as_str().unwrap().to_owned()
}

/// What someone without an account gets.
async fn outside(app: &Application, path: &str, accept: &str) -> (u16, String) {
    let response = app.get(format!("/public/docs/{path}")).header("accept", accept).await;
    (response.status().as_u16(), response.text())
}

async fn upload(app: &Application, user: &User, page_id: u64, name: &str) -> u64 {
    app.post(format!("/docs/{page_id}/assets"))
        .acting_as(user)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(PNG.to_vec(), name))
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap()
}

/// Lets someone edit the pages of `GATED`, besides the author.
async fn let_edit(app: &Application, f: &Fixture, user: &User) {
    let mut grants = vec![json!({ "subject_type": "org_members", "subject_id": 0, "permission": "view_space" })];
    for permission in ["create_edit_pages", "restrict_pages"] {
        for id in [f.author.id, user.id] {
            grants.push(json!({ "subject_type": "user", "subject_id": id, "permission": permission }));
        }
    }
    app.put("/docs/spaces/GATED/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "grants": grants }))
        .await
        .assert_ok();
}

async fn move_to(app: &Application, f: &Fixture, page_id: u64, space: &str, confirm: bool) -> (u16, Value) {
    let response = app
        .patch(format!("/docs/{page_id}/move"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "space_key": space, "confirm_public_links": confirm }))
        .await;
    (response.status().as_u16(), response.json())
}

async fn publishing_impact(app: &Application, f: &Fixture) -> Value {
    app.get("/docs/spaces/GATED/publishing-impact")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json()
}

async fn token(user: &User) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    create!(PersonalApiToken {
        user_id: user.id,
        name: "Publishing",
        token_prefix: &raw[..12],
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    Ok(raw)
}

async fn blog_ids(app: &Application, user: &User) -> Vec<u64> {
    let feed: Value = app
        .get("/docs/spaces/GATED/blog")
        .acting_as(user)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    feed["blog_posts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|post| post["id"].as_u64().unwrap())
        .collect()
}

#[laravel::test]
async fn an_update_needs_an_approval_of_exactly_this_content(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let raw = token(&f.author).await?;
    let page_id = policy(&app, &f, "GATED", "Twelve days").await;
    let events = event::fake().only::<PagePublished>();

    let api_update = async || {
        let response = app
            .post(format!("/api/v1/docs/{page_id}/versions"))
            .header("authorization", format!("Bearer {raw}"))
            .header("accept", "application/json")
            .json(json!({}))
            .await;
        (response.status().as_u16(), response.json())
    };

    for (status, body) in [update_page(&app, &f.author, page_id).await, api_update().await] {
        assert_eq!(status, 409, "{body}");
        assert_eq!(body["approval_required"], true);
    }
    events.assert_not_dispatched::<PagePublished>();

    approve(&app, &f, page_id).await;
    events.assert_not_dispatched::<PagePublished>();
    assert_eq!(update_page(&app, &f.author, page_id).await.0, 201);
    assert_eq!(api_update().await.0, 201);
    events.assert_dispatched_times::<PagePublished>(2);

    save(&app, &f.author, page_id, "Leave policy", doc("Fifteen days")).await?;
    assert_eq!(update_page(&app, &f.author, page_id).await.0, 409);
    assert_eq!(api_update().await.0, 409);

    // A refused newer version is not published by putting the approved text back.
    send(&app, &f, page_id, None).await;
    answer(&app, &f, page_id, "changes_requested").await;
    save(&app, &f.author, page_id, "Leave policy", doc("Twelve days")).await?;
    assert_eq!(update_page(&app, &f.author, page_id).await.0, 409);

    require_approval(&app, &f, false).await;
    assert_eq!(update_page(&app, &f.author, page_id).await.0, 201);
    Ok(())
}

#[laravel::test]
async fn an_approval_publishes_the_sent_version_once(app: Application) -> laravel::Result<()> {
    let f = fixture(
        &app,
        json!({ "require_approval_to_publish": true, "approval_edit_behavior": "reset_status" }),
    )
    .await?;
    let page_id = policy(&app, &f, "GATED", "Twelve days").await;
    app.post(format!("/docs/{page_id}/watchers"))
        .acting_as(&f.reader)
        .header("accept", "application/json")
        .json(json!({}))
        .await;
    let events = event::fake().only::<PagePublished>();

    let publish =
        json!({ "version_name": " Spring edition ", "version_note": "Two more days", "notify_watchers": true });
    let sent = send(&app, &f, page_id, Some(publish)).await;
    assert_eq!(sent["approval"]["publish"]["version_name"], "Spring edition");
    assert!(sent["approval"]["publish"]["published_at"].is_null());
    let version_id = sent["approval"]["submitted_version_id"].as_u64().unwrap();

    save(&app, &f.author, page_id, "Leave policy 2", doc("Unlimited")).await?;
    let decided = answer(&app, &f, page_id, "approved").await;
    assert!(decided["approval"]["publish"]["published_at"].is_string());
    assert_eq!(decided["approval"]["has_newer_changes"], true);

    let version = PageVersion::find_or_fail(version_id).await?;
    assert_eq!(version.snapshot_reason, PageVersionReason::Approval);
    assert_eq!(version.version_name.as_deref(), Some("Spring edition"));
    assert_eq!(version.version_note.as_deref(), Some("Two more days"));
    assert_eq!(version.content_json, doc("Twelve days"));
    assert_eq!(Page::find_or_fail(page_id).await?.content_json, doc("Unlimited"));

    events.assert_dispatched_times::<PagePublished>(1);
    events.assert_dispatched_where::<PagePublished>(|event| {
        event.version_number == version.version_number && event.title == "Leave policy" && event.actor_id == f.author.id
    });
    let told: Vec<String> = Notification::query()
        .filter(Notification::user_id.eq(f.reader.id))
        .get()
        .await?
        .into_iter()
        .map(|notification| json!(notification).to_string())
        .filter(|text| text.contains("Spring edition"))
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");

    // The newer text still needs its own approval.
    assert_eq!(update_page(&app, &f.author, page_id).await.0, 409);
    Ok(())
}

#[laravel::test]
async fn a_refused_or_cancelled_request_publishes_nothing(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let page_id = policy(&app, &f, "GATED", "Twelve days").await;
    let events = event::fake().only::<PagePublished>();

    send(&app, &f, page_id, Some(json!({}))).await;
    answer(&app, &f, page_id, "changes_requested").await;
    send(&app, &f, page_id, Some(json!({}))).await;
    app.delete(format!("/docs/{page_id}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_ok();
    events.assert_not_dispatched::<PagePublished>();
    assert_eq!(share(&app, &f.owner, page_id).await.0, 409);

    // Elsewhere there is nothing to hold back, so asking for it is a mistake.
    let free = policy(&app, &f, "FREE", "Twelve days").await;
    app.post(format!("/docs/{free}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "reviewer_ids": [f.reviewer.id], "publish": {} }))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn outsiders_only_ever_see_the_approved_version(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = fixture(&app, gated()).await?;
    let root = policy(&app, &f, "GATED", "placeholder").await;
    let child = create_page(
        &app,
        &f.author,
        json!({ "space_key": "GATED", "parent_id": root, "title": "Sick leave", "content_json": doc("Child approved") }),
    )
    .await;
    let hidden = create_page(
        &app,
        &f.author,
        json!({ "space_key": "GATED", "parent_id": root, "title": "Secret bonus", "content_json": doc("Child draft") }),
    )
    .await;
    let below_hidden = create_page(
        &app,
        &f.author,
        json!({ "space_key": "GATED", "parent_id": hidden, "title": "Bonus table", "content_json": doc("Grandchild") }),
    )
    .await;

    let used = upload(&app, &f.author, root, "used.png").await;
    let unused = upload(&app, &f.author, root, "unused.png").await;
    let image = |asset: u64| json!({ "type": "image", "attrs": { "src": format!("/docs/{root}/assets/{asset}") } });
    let mut content = doc("Root approved");
    content["content"].as_array_mut().unwrap().push(image(used));
    content["content"].as_array_mut().unwrap().push(json!({
        "type": "paragraph",
        "content": [{ "type": "text", "text": "Undecided idea", "marks": [{ "type": "suggestionInsert", "attrs": {
            "suggestion_id": "s1", "author_id": 1, "author_name": "Editor", "created_at": "2026-12-22T00:00:00Z"
        } }] }]
    }));
    save(&app, &f.author, root, "Leave policy", content).await?;

    let (status, body) = share(&app, &f.owner, root).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["approval_required"], true);

    for page_id in [root, child, below_hidden] {
        approve(&app, &f, page_id).await;
    }
    let token = public_link(&app, &f.owner, root).await;

    // Everything below happens after the approval.
    let later = upload(&app, &f.author, root, "later.png").await;
    let mut content = doc("Root LEAKED");
    content["content"].as_array_mut().unwrap().push(image(later));
    save(&app, &f.author, root, "Title LEAKED", content).await?;
    save(&app, &f.author, child, "Child title LEAKED", doc("Child LEAKED")).await?;
    send(&app, &f, root, None).await;

    let everything = || async {
        let mut seen = Vec::new();
        for path in [
            token.clone(),
            format!("{token}/pages/{root}"),
            format!("{token}/pages/{child}"),
        ] {
            for accept in ["application/json", "text/html", "text/markdown"] {
                let (status, body) = outside(&app, &path, accept).await;
                assert_eq!(status, 200, "{path} {accept}");
                for secret in [
                    "LEAKED",
                    "leaked",
                    "Secret bonus",
                    "Bonus table",
                    "Undecided",
                    "unused.png",
                    "later.png",
                ] {
                    assert!(!body.contains(secret), "{secret} in {path} as {accept}: {body}");
                }
                seen.push(body);
            }
        }
        seen.join("\n")
    };
    let seen = everything().await;
    for expected in [
        "Leave policy",
        "Root approved",
        "Sick leave",
        "Child approved",
        "used.png",
    ] {
        assert!(seen.contains(expected), "{expected}");
    }

    for page_id in [hidden, below_hidden] {
        for suffix in ["", ".md"] {
            let (status, body) = outside(&app, &format!("{token}/pages/{page_id}{suffix}"), "application/json").await;
            assert_eq!(status, 404, "{body}");
        }
    }
    for (asset, expected) in [(used, 200), (unused, 404), (later, 404)] {
        let (status, _) = outside(&app, &format!("{token}/assets/{asset}"), "*/*").await;
        assert_eq!(status, expected, "asset {asset}");
    }

    // A refused newer version leaves the approved one in place; an approved one replaces it.
    answer(&app, &f, root, "changes_requested").await;
    everything().await;
    approve(&app, &f, root).await;
    let (_, body) = outside(&app, &token, "application/json").await;
    assert!(body.contains("Root LEAKED") && body.contains("later.png"), "{body}");
    assert_eq!(outside(&app, &format!("{token}/assets/{later}"), "*/*").await.0, 200);
    assert_eq!(outside(&app, &format!("{token}/assets/{used}"), "*/*").await.0, 404);

    // Without the setting the link follows the page again.
    require_approval(&app, &f, false).await;
    let (_, body) = outside(&app, &token, "application/json").await;
    assert!(body.contains("Secret bonus") && body.contains("unused.png"), "{body}");
    Ok(())
}

#[laravel::test]
async fn turning_the_setting_on_pauses_links_to_pages_without_an_approval(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, json!({})).await?;
    let page_id = policy(&app, &f, "GATED", "Twelve days").await;
    let approved = policy(&app, &f, "GATED", "Already approved").await;
    approve(&app, &f, approved).await;
    let token = public_link(&app, &f.owner, page_id).await;
    let approved_token = public_link(&app, &f.owner, approved).await;

    // The approved page is shared with a subpage nobody has approved.
    create_page(
        &app,
        &f.author,
        json!({ "space_key": "GATED", "parent_id": approved, "title": "Sick leave", "content_json": doc("Draft") }),
    )
    .await;
    let impact = publishing_impact(&app, &f).await;
    assert_eq!(
        impact,
        json!({ "unapproved_public_links": 1, "public_links_losing_subpages": 1 })
    );
    app.get("/docs/spaces/GATED/publishing-impact")
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    app.patch("/docs/spaces/GATED")
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "settings": { "require_approval_to_publish": true } }))
        .await
        .assert_status(403);

    require_approval(&app, &f, true).await;
    for accept in ["application/json", "text/html", "text/markdown"] {
        let (status, body) = outside(&app, &token, accept).await;
        assert_eq!(status, 404);
        assert!(body.contains("notPublished"), "{body}");
        assert!(!body.contains("Leave policy") && !body.contains("Twelve"), "{body}");
    }
    assert_eq!(outside(&app, &approved_token, "application/json").await.0, 200);

    approve(&app, &f, page_id).await;
    let (status, body) = outside(&app, &token, "application/json").await;
    assert_eq!(status, 200);
    assert!(body.contains("Twelve days"), "{body}");
    Ok(())
}

#[laravel::test]
async fn an_unapproved_blog_post_is_a_draft_only_editors_see(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    // Reviewing a draft means seeing it, which takes edit access.
    let_edit(&app, &f, &f.reviewer).await;
    let events = event::fake().only::<PagePublished>();
    let new_post = |space: &'static str, title: &'static str| {
        create_page(
            &app,
            &f.author,
            json!({ "space_key": space, "title": title, "content_type": "blog_post", "content_json": doc(title) }),
        )
    };
    let post = new_post("GATED", "Office move").await;
    let copy = app
        .post(format!("/docs/{post}/duplicate"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .json()["id"]
        .as_u64()
        .unwrap();
    events.assert_not_dispatched::<PagePublished>();
    assert!(Page::find_or_fail(post).await?.published_at.is_none());
    assert!(Page::find_or_fail(copy).await?.published_at.is_none());
    assert_eq!(blog_ids(&app, &f.author).await.len(), 2);
    assert_eq!(blog_ids(&app, &f.reader).await, Vec::<u64>::new());

    send(&app, &f, post, Some(json!({ "notify_watchers": false }))).await;
    answer(&app, &f, post, "approved").await;
    events.assert_dispatched_times::<PagePublished>(1);
    let published_at = Page::find_or_fail(post).await?.published_at;
    assert!(published_at.is_some());
    assert_eq!(blog_ids(&app, &f.reader).await, [post]);

    // Publishing it again keeps the date; approving without asking to publish leaves a draft.
    assert_eq!(update_page(&app, &f.author, post).await.0, 201);
    assert_eq!(Page::find_or_fail(post).await?.published_at, published_at);
    approve(&app, &f, copy).await;
    assert_eq!(blog_ids(&app, &f.reader).await, [post]);
    assert_eq!(update_page(&app, &f.author, copy).await.0, 201);
    assert_eq!(blog_ids(&app, &f.reader).await.len(), 2);

    let free = new_post("FREE", "Lunch menu").await;
    assert!(Page::find_or_fail(free).await?.published_at.is_some());
    Ok(())
}

#[laravel::test]
async fn readers_find_a_draft_post_nowhere_until_someone_publishes_it(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let post = create_page(
        &app,
        &f.author,
        json!({ "space_key": "GATED", "title": "Zeppelin plans", "content_type": "blog_post", "content_json": doc("Zeppelin hangar") }),
    )
    .await;
    let reader_token = token(&f.reader).await?;
    let author_token = token(&f.author).await?;
    let finds = async |user: &User, raw: &str| -> laravel::Result<[bool; 7]> {
        let web = async |url: String| {
            let answer = app.get(url).acting_as(user).header("accept", "application/json").await;
            answer.status().as_u16() == 200 && answer.text().contains("Zeppelin")
        };
        let api = async |url: String| {
            let answer = app
                .get(url)
                .header("authorization", format!("Bearer {raw}"))
                .header("accept", "application/json")
                .await;
            answer.status().as_u16() == 200 && answer.text().contains("Zeppelin plans")
        };
        let retrieval = DocsVisibility::for_user(user, f.org.id).await?;
        Ok([
            web(format!("/docs/{post}")).await,
            web("/docs/page-search?q=Zeppelin".to_owned()).await,
            web("/docs/page-search?cql=type%20%3D%20blog_post".to_owned()).await,
            web("/docs/spaces/GATED/blog".to_owned()).await || web("/docs/spaces/FREE/blog".to_owned()).await,
            api(format!("/api/v1/docs/{post}")).await,
            api("/api/v1/docs/search?q=Zeppelin".to_owned()).await,
            retrieval.visible_page_ids.contains(&post),
        ])
    };
    assert_eq!(finds(&f.author, &author_token).await?, [true; 7]);
    assert_eq!(finds(&f.reader, &reader_token).await?, [false; 7]);

    // Neither a relaxed setting nor another space publishes it.
    require_approval(&app, &f, false).await;
    assert_eq!(finds(&f.reader, &reader_token).await?, [false; 7]);
    assert_eq!(share(&app, &f.author, post).await.0, 422);
    assert_eq!(move_to(&app, &f, post, "FREE", false).await.0, 200);
    assert_eq!(finds(&f.reader, &reader_token).await?, [false; 7]);
    assert_eq!(finds(&f.author, &author_token).await?, [true; 7]);

    assert_eq!(update_page(&app, &f.author, post).await.0, 201);
    assert_eq!(finds(&f.reader, &reader_token).await?, [true; 7]);
    Ok(())
}

#[laravel::test]
async fn a_trashed_draft_stays_hidden_from_readers(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let post = create_page(
        &app,
        &f.author,
        json!({ "space_key": "GATED", "title": "Zeppelin plans", "content_type": "blog_post" }),
    )
    .await;
    app.delete(format!("/docs/{post}"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_ok();
    let trash = async |user: &User| {
        app.get("/docs/trash?space=GATED")
            .acting_as(user)
            .header("accept", "application/json")
            .await
            .assert_ok()
            .text()
    };
    assert!(trash(&f.author).await.contains("Zeppelin"));
    assert!(!trash(&f.reader).await.contains("Zeppelin"));
    Ok(())
}

#[laravel::test]
async fn many_drafts_do_not_push_published_posts_out(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, json!({})).await?;
    let new_post = async |title: String| {
        create_page(
            &app,
            &f.author,
            json!({ "space_key": "GATED", "title": title, "content_type": "blog_post" }),
        )
        .await
    };
    let published = new_post("Published".to_owned()).await;
    require_approval(&app, &f, true).await;
    for number in 0..26 {
        new_post(format!("Draft {number}")).await;
    }
    assert!(blog_ids(&app, &f.author).await.contains(&published));
    Ok(())
}

#[laravel::test]
async fn publishing_is_saved_together_with_the_approval(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let_edit(&app, &f, &f.reviewer).await;
    let post = create_page(
        &app,
        &f.author,
        json!({ "space_key": "GATED", "title": "Office move", "content_type": "blog_post", "content_json": doc("Soon") }),
    )
    .await;
    send(&app, &f, post, Some(json!({ "version_name": "First" }))).await;

    // Nothing that runs after the approval is committed gets a chance.
    let _finished = event::fake().only::<ApprovalFinished>();
    let decided = answer(&app, &f, post, "approved").await;
    assert!(decided["approval"]["publish"]["published_at"].is_string(), "{decided}");
    assert!(Page::find_or_fail(post).await?.published_at.is_some());
    let version = decided["approval"]["submitted_version_id"].as_u64().unwrap();
    let version = PageVersion::find_or_fail(version).await?;
    assert_eq!(version.version_name.as_deref(), Some("First"));
    Ok(())
}

#[laravel::test]
async fn nobody_reviews_their_own_page_where_approval_is_required(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let ask = async |page_id: u64, reviewers: &[&User]| {
        let ids: Vec<u64> = reviewers.iter().map(|user| user.id).collect();
        let answer = app
            .post(format!("/docs/{page_id}/approvals"))
            .acting_as(&f.author)
            .header("accept", "application/json")
            .json(json!({ "reviewer_ids": ids }))
            .await;
        (answer.status().as_u16(), answer.json())
    };
    let change = async |page_id: u64, body: Value| {
        app.patch(format!("/docs/{page_id}/approvals/approvers"))
            .acting_as(&f.author)
            .header("accept", "application/json")
            .json(body)
            .await
            .status()
            .as_u16()
    };
    let offered = async |url: String| -> Vec<u64> {
        app.get(url)
            .acting_as(&f.author)
            .header("accept", "application/json")
            .await
            .assert_ok()
            .json()["users"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|user| user["id"].as_u64())
            .collect()
    };

    let page_id = policy(&app, &f, "GATED", "Twelve days").await;
    for reviewers in [&[&f.author][..], &[&f.reviewer, &f.author][..]] {
        let (status, refused) = ask(page_id, reviewers).await;
        assert_eq!(status, 422, "{refused}");
    }
    let found = offered(format!("/docs/{page_id}/approvals/reviewers")).await;
    assert!(found.contains(&f.reviewer.id) && !found.contains(&f.author.id));
    let (status, sent) = ask(page_id, &[&f.reviewer]).await;
    assert_eq!(status, 201, "{sent}");
    let request = sent["approval"]["id"].as_u64().unwrap();
    assert_eq!(sent["approval"]["steps"][0]["can_add"], true);
    assert_eq!(change(page_id, json!({ "add": [f.author.id] })).await, 422);
    let found = offered(format!("/docs/{page_id}/approvals/reviewers?approval_id={request}")).await;
    assert!(!found.contains(&f.author.id));
    app.post(format!("/docs/{page_id}/approvals/hand-over"))
        .acting_as(&f.reviewer)
        .header("accept", "application/json")
        .json(json!({ "approval_id": request, "user_id": f.author.id }))
        .await
        .assert_status(422);

    // Elsewhere people may still sign off their own page, but not once the space asks for more.
    let own = policy(&app, &f, "FREE", "My notes").await;
    assert_eq!(ask(own, &[&f.author]).await.0, 201);
    let waiting = policy(&app, &f, "GATED", "Sent before").await;
    require_approval(&app, &f, false).await;
    let (_, sent) = ask(waiting, &[&f.author]).await;
    assert_eq!(sent["approval"]["can_decide"], true);
    require_approval(&app, &f, true).await;
    let shown = app
        .get(format!("/docs/{waiting}/approvals"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .json();
    assert_eq!(shown["active"]["can_decide"], false);
    assert_eq!(shown["active"]["hand_over_steps"], json!([]));
    app.post(format!("/docs/{waiting}/approvals/decide"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "decision": "approved" }))
        .await
        .assert_status(403);
    assert_eq!(
        change(waiting, json!({ "add": [f.reviewer.id], "remove": [f.author.id] })).await,
        200
    );
    Ok(())
}

#[laravel::test]
async fn an_approval_counts_only_in_the_space_it_was_given_for(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let page_id = policy(&app, &f, "FREE", "Unlimited leave").await;
    approve(&app, &f, page_id).await;
    let token = public_link(&app, &f.author, page_id).await;

    assert_eq!(move_to(&app, &f, page_id, "GATED", false).await.0, 200);
    assert_eq!(update_page(&app, &f.author, page_id).await.0, 409);
    assert_eq!(share(&app, &f.author, page_id).await.0, 409);
    let (status, body) = outside(&app, &token, "application/json").await;
    assert_eq!(status, 404);
    assert!(!body.contains("Unlimited"), "{body}");
    let impact = publishing_impact(&app, &f).await;
    assert_eq!(impact["unapproved_public_links"], 1, "{impact}");

    approve(&app, &f, page_id).await;
    assert_eq!(update_page(&app, &f.author, page_id).await.0, 201);
    assert_eq!(outside(&app, &token, "application/json").await.0, 200);
    Ok(())
}

#[laravel::test]
async fn moving_to_another_space_cancels_the_open_request(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let root = policy(&app, &f, "FREE", "Root").await;
    let child = create_page(
        &app,
        &f.author,
        json!({ "space_key": "FREE", "parent_id": root, "title": "Child", "content_json": doc("Child") }),
    )
    .await;
    for page_id in [root, child] {
        send(&app, &f, page_id, None).await;
    }
    let statuses = async || -> laravel::Result<Vec<String>> {
        Ok(ApprovalRequest::query()
            .filter(ApprovalRequest::entity_id.is_in([root, child]))
            .get()
            .await?
            .into_iter()
            .map(|request| request.status)
            .collect())
    };

    app.patch(format!("/docs/{root}/move"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "parent_id": null }))
        .await
        .assert_ok();
    assert_eq!(statuses().await?, ["pending", "pending"]);

    assert_eq!(move_to(&app, &f, root, "GATED", false).await.0, 200);
    assert_eq!(statuses().await?, ["cancelled", "cancelled"]);
    for page_id in [root, child] {
        assert_eq!(
            Page::find_or_fail(page_id).await?.approval_status,
            app::models::PageApprovalStatus::Draft
        );
    }
    Ok(())
}

#[laravel::test]
async fn shared_pages_leave_a_gated_space_only_when_confirmed(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let root = policy(&app, &f, "GATED", "Root").await;
    let child = create_page(
        &app,
        &f.author,
        json!({ "space_key": "GATED", "parent_id": root, "title": "Child", "content_json": doc("Child approved") }),
    )
    .await;
    approve(&app, &f, child).await;
    let link = public_link(&app, &f.author, child).await;
    save(&app, &f.author, child, "Child", doc("Child unapproved")).await?;
    let free = PageSpace::first_where(PageSpace::organization_id.eq(f.org.id) & PageSpace::key.eq("FREE"))
        .await?
        .unwrap();

    let (status, body) = move_to(&app, &f, root, "FREE", false).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["confirm_public_links"], true);
    assert_eq!(body["public_links"], 1);
    let bulk = async |confirm: bool| {
        app.post("/docs/bulk/move")
            .acting_as(&f.author)
            .header("accept", "application/json")
            .json(json!({ "page_ids": [root], "space_id": free.id, "confirm_public_links": confirm }))
            .await
            .status()
            .as_u16()
    };
    assert_eq!(bulk(false).await, 409);
    let raw = token(&f.author).await?;
    app.post(format!("/api/v1/docs/{root}/move"))
        .header("authorization", format!("Bearer {raw}"))
        .header("accept", "application/json")
        .json(json!({ "space_key": "FREE" }))
        .await
        .assert_status(409);
    assert_ne!(Page::find_or_fail(root).await?.space_id, Some(free.id));
    assert!(!outside(&app, &link, "application/json").await.1.contains("unapproved"));

    assert_eq!(bulk(true).await, 200);
    assert_eq!(Page::find_or_fail(child).await?.space_id, Some(free.id));
    assert!(outside(&app, &link, "application/json").await.1.contains("unapproved"));
    // Coming back needs no confirmation: the approval given here covers the older text.
    assert_eq!(move_to(&app, &f, root, "GATED", false).await.0, 200);
    assert!(!outside(&app, &link, "application/json").await.1.contains("unapproved"));
    assert_eq!(move_to(&app, &f, root, "FREE", true).await.0, 200);
    Ok(())
}

#[laravel::test]
async fn outsiders_do_not_see_an_unapproved_icon_or_cover(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let page_id = policy(&app, &f, "GATED", "Twelve days").await;
    approve(&app, &f, page_id).await;
    let token = public_link(&app, &f.owner, page_id).await;
    let mut page = Page::find_or_fail(page_id).await?;
    update!(page {
        icon_emoji: Some("🦄"),
        cover_color: Some("rose")
    })
    .await?;

    let body: Value = serde_json::from_str(&outside(&app, &token, "application/json").await.1)?;
    assert_eq!(body["page"]["icon_emoji"], Value::Null, "{body}");
    assert_eq!(body["page"]["cover_color"], Value::Null);
    assert_eq!(body["subpagesTree"][0]["icon_emoji"], Value::Null);
    Ok(())
}

#[laravel::test]
async fn whiteboards_databases_and_links_follow_what_was_approved(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let new_page = |body: Value| create_page(&app, &f.author, body);
    let board = new_page(json!({ "space_key": "GATED", "content_type": "whiteboard", "title": "Ideas" })).await;
    let database = new_page(json!({ "space_key": "GATED", "content_type": "database", "title": "Suppliers" })).await;
    let link = new_page(json!({
        "space_key": "GATED", "content_type": "smart_link", "title": "Portal", "external_url": "https://example.com/private-portal"
    }))
    .await;
    let write_note = async |text: &str| {
        app.patch(format!("/docs/{board}/whiteboard"))
            .acting_as(&f.author)
            .header("accept", "application/json")
            .json(json!({ "elements_json": [{ "id": "a", "text": text, "color": "yellow", "x": 1, "y": 2 }] }))
            .await
            .assert_ok();
    };
    write_note("Note approved").await;

    for page_id in [board, database, link] {
        assert_eq!(update_page(&app, &f.author, page_id).await.0, 409);
        approve(&app, &f, page_id).await;
        assert_eq!(update_page(&app, &f.author, page_id).await.0, 201);
        // The notes, rows and address were never part of a public link.
        let token = public_link(&app, &f.owner, page_id).await;
        let (status, body) = outside(&app, &token, "application/json").await;
        assert_eq!(status, 200);
        assert!(
            !body.contains("Note approved") && !body.contains("private-portal"),
            "{body}"
        );
    }

    write_note("Note changed").await;
    assert_eq!(update_page(&app, &f.author, board).await.0, 409);
    write_note("Note approved").await;
    assert_eq!(update_page(&app, &f.author, board).await.0, 201);
    Ok(())
}

#[laravel::test]
async fn the_help_centre_suggests_approved_text_only(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    app.post("/projects")
        .acting_as(&f.owner)
        .json(json!({ "key": "SUP", "name": "Support", "template": "kanban" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(f.org.id) & Project::key.eq("SUP"))
        .await?
        .unwrap();
    create!(ServicePortal {
        organization_id: f.org.id,
        project_id: project.id,
        slug: "help",
        name: "Help",
        is_active: true,
        branding_config: json!({}),
    })
    .await?;
    let page_id = policy(&app, &f, "GATED", "Reset your token").await;
    approve(&app, &f, page_id).await;
    public_link(&app, &f.owner, page_id).await;
    save(&app, &f.author, page_id, "Renamed policy", doc("Unreviewed workaround")).await?;

    let ask = async |query: &str| {
        app.post("/portal/help/deflect")
            .header("accept", "application/json")
            .json(json!({ "query": query }))
            .await
            .assert_ok()
            .json()["articles"]
            .clone()
    };
    let found = ask("reset token").await;
    assert_eq!(found[0]["title"], "Leave policy", "{found}");
    assert_eq!(found[0]["slug"], "leave-policy");
    assert!(!found.to_string().contains("Unreviewed"));
    assert_eq!(ask("unreviewed workaround renamed").await, json!([]));
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn outsiders_see_a_design_only_as_it_was_approved(app: Application) -> laravel::Result<()> {
    let f = fixture(&app, gated()).await?;
    let edit = async |id: u64, text: &str| {
        app.post(format!("/docs/{id}/design"))
            .acting_as(&f.author)
            .header("accept", "application/json")
            .json(json!({ "ops": [{ "op": "add", "page": 1, "elements": [{ "type": "text", "text": text }] }] }))
            .await
            .assert_ok();
    };
    let kind = json!({ "space_key": "FREE", "title": "Poster", "content_type": "design" });
    let free = create_page(&app, &f.author, kind.clone()).await;
    edit(free, "Open day").await;
    app.post(format!("/docs/{free}/design"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "ops": [{ "op": "add", "page": 1, "elements": [
            { "type": "text", "text": "Internal price", "hidden": true }
        ] }] }))
        .await
        .assert_ok();
    let link = public_link(&app, &f.author, free).await;
    let (_, shown) = outside(&app, &link, "application/json").await;
    assert!(
        shown.contains("Open day") && !shown.contains("Internal price"),
        "{shown}"
    );
    let (status, picture) = outside(&app, &format!("{link}/design/{free}/1"), "image/png").await;
    assert!(status == 200 && picture.contains("PNG"));
    assert_eq!(
        outside(&app, &format!("{link}/design/{free}/2"), "image/png").await.0,
        404
    );

    let mut kind = kind;
    kind["space_key"] = json!("GATED");
    let id = create_page(&app, &f.author, kind).await;
    edit(id, "Approved text").await;
    approve(&app, &f, id).await;
    let link = public_link(&app, &f.author, id).await;
    let picture = format!("{link}/design/{id}/1");
    assert_eq!(outside(&app, &picture, "image/png").await.0, 200);

    edit(id, "Not seen by a reviewer").await;
    assert_eq!(outside(&app, &picture, "image/png").await.0, 404);
    let (_, shown) = outside(&app, &link, "application/json").await;
    assert!(!shown.contains("Not seen by a reviewer"), "{shown}");
    assert!(shown.contains("\"design\":[]"), "{shown}");
    Ok(())
}
