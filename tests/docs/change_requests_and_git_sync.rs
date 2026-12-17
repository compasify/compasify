use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    AuditLog, OrgRole, Organization, OrganizationMember, Page, PageAsset, PageSpace, PageVersion, PersonalApiToken,
    SpaceGitSyncRun, User,
};
use app::services::docs_collab::{PROSEMIRROR_FRAGMENT, yrs_bytes_to_tiptap_json};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use hmac::{Hmac, KeyInit, Mac};
use laravel::db::{self, Json as DbJson};
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use yrs::updates::decoder::Decode;
use yrs::{Doc, OffsetKind, Options, ReadTxn, Text, Transact, Update, WriteTxn, XmlFragment};

type HmacSha256 = Hmac<Sha256>;

const VALID_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

#[allow(dead_code)]
struct Fixture {
    org: Organization,
    owner: User,
    editor: User,
    viewer: User,
    owner_token: String,
    editor_token: String,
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

async fn fixture() -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let editor = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "CR & GitSync Org", Some("cr-gitsync-org")).await?;
    for u in [&editor, &viewer] {
        add_member(&org, u).await?;
    }
    let owner_token = create_api_token(&owner, "owner-cr").await?;
    let editor_token = create_api_token(&editor, "editor-cr").await?;
    Ok(Fixture {
        org,
        owner,
        editor,
        viewer,
        owner_token,
        editor_token,
    })
}

async fn create_page(app: &Application, user: &User, body: Value) -> Value {
    app.post("/docs")
        .acting_as(user)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_status(201)
        .json()
}

fn sign_github_payload(secret: &str, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("hmac key");
    mac.update(body);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

#[derive(db::FromRow)]
struct CrdtRow {
    content_crdt: Option<Vec<u8>>,
}

async fn load_crdt_bytes(page_id: u64) -> laravel::Result<Option<Vec<u8>>> {
    let pid = page_id as i64;
    let row = db::query!("SELECT content_crdt FROM pages WHERE id = {pid}")
        .select_one_as::<CrdtRow>()
        .await?;
    Ok(row.and_then(|r| r.content_crdt))
}

#[laravel::test]
async fn change_requests_block_direct_published_writes_and_merge_atomically(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;

    // Space GOV with require_change_requests = true and guest access enabled
    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "key": "GOV",
            "name": "Governed Space",
            "kind": "workspace",
            "settings": { "allow_guest_access": true, "require_change_requests": true }
        }))
        .await
        .assert_status(201);
    app.put("/docs/spaces/GOV/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "user", "subject_id": f.editor.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": f.editor.id, "permission": "create_edit_pages" },
                { "subject_type": "user", "subject_id": f.editor.id, "permission": "comment_pages" },
                { "subject_type": "user", "subject_id": f.viewer.id, "permission": "view_space" }
            ]
        }))
        .await
        .assert_ok();

    let page_res = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "GOV",
            "title": "Security Policy",
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Original Policy v1" }] },
                    {
                        "type": "taskList",
                        "content": [{
                            "type": "taskItem",
                            "attrs": { "checked": false },
                            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Annual audit" }] }]
                        }]
                    }
                ]
            }
        }),
    )
    .await;
    let page_id = page_res["id"].as_u64().unwrap();

    // Save a baseline snapshot for versions::restore test
    let ver_res: Value = app
        .post(format!("/docs/{page_id}/versions"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "version_name": "v1 baseline" }))
        .await
        .assert_status(201)
        .json();
    let version_id = ver_res["version"]["id"].as_u64().unwrap();

    // 1. ALL direct published-body writes are blocked with 409 change_request_required: true
    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": { "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Bypass" }] }] }
        }))
        .await
        .assert_status(409)
        .assert_json_path("change_request_required", true);

    app.patch(format!("/api/v1/docs/{page_id}"))
        .token(&f.editor_token)
        .json(json!({ "expected_version": 1, "content_markdown": "API Bypass" }))
        .await
        .assert_status(409)
        .assert_json_path("change_request_required", true);

    // CRDT delta blocked with 409
    let state: Value = app
        .get(format!("/docs/{page_id}/collab/state"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(state["require_change_requests"], true);
    assert_eq!(state["can_edit"], false);

    let ydoc = Doc::with_options(Options {
        client_id: 777,
        offset_kind: OffsetKind::Utf16,
        ..Options::default()
    });
    ydoc.transact_mut()
        .apply_update(Update::decode_v1(&BASE64.decode(state["state_b64"].as_str().unwrap()).unwrap()).unwrap())
        .unwrap();
    let sv = ydoc.transact().state_vector();
    {
        let mut txn = ydoc.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
        let txt = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        txt.push(&mut txn, " CRDT-Bypass");
    }
    let crdt_delta_b64 = BASE64.encode(ydoc.transact().encode_diff_v1(&sv));

    app.post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": crdt_delta_b64 }))
        .await
        .assert_status(409)
        .assert_json_path("change_request_required", true);

    app.post(format!("/docs/{page_id}/inline-tasks/t-0/toggle"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "checked": true }))
        .await
        .assert_status(409)
        .assert_json_path("change_request_required", true);

    app.post(format!("/docs/{page_id}/versions/{version_id}/restore"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_status(409)
        .assert_json_path("change_request_required", true);

    // Live page remains completely untouched
    let live_before = Page::find_or_fail(page_id).await?;
    assert_eq!(live_before.content_version, 1);
    assert!(live_before.content_json.to_string().contains("Original Policy v1"));
    assert!(!live_before.content_json.to_string().contains("Bypass"));

    // 2. Editor creates Change Request #1 and CR #2 (to test stale-base conflict)
    let cr1_res: Value = app
        .post(format!("/docs/{page_id}/change-requests"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({
            "title": "Update Retention Window",
            "description": "Bump to 90 days."
        }))
        .await
        .assert_status(201)
        .json();
    let cr1_id = cr1_res["change_request"]["id"].as_u64().unwrap();

    let cr2_res: Value = app
        .post(format!("/docs/{page_id}/change-requests"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({
            "title": "Parallel Edit CR",
            "draft_content_json": {
                "type": "doc",
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Parallel CR body" }] }]
            }
        }))
        .await
        .assert_status(201)
        .json();
    let cr2_id = cr2_res["change_request"]["id"].as_u64().unwrap();

    // Edit CR1 via PATCH AND isolated CRDT room
    app.patch(format!("/docs/{page_id}/change-requests/{cr1_id}"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({
            "draft_title": "Security Policy v2",
            "draft_content_json": {
                "type": "doc",
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Updated Policy Draft" }] }]
            }
        }))
        .await
        .assert_ok();

    let cr_state: Value = app
        .get(format!("/docs/{page_id}/change-requests/{cr1_id}/collab/state"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(cr_state["can_edit"], true);

    let cr_ydoc = Doc::with_options(Options {
        client_id: 888,
        offset_kind: OffsetKind::Utf16,
        ..Options::default()
    });
    cr_ydoc
        .transact_mut()
        .apply_update(Update::decode_v1(&BASE64.decode(cr_state["state_b64"].as_str().unwrap()).unwrap()).unwrap())
        .unwrap();
    let cr_sv = cr_ydoc.transact().state_vector();
    {
        let mut txn = cr_ydoc.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
        let txt = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        txt.push(&mut txn, " + CRDT-Room-Edit");
    }
    let cr_delta_b64 = BASE64.encode(cr_ydoc.transact().encode_diff_v1(&cr_sv));

    let cr_delta_res: Value = app
        .post(format!("/docs/{page_id}/change-requests/{cr1_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": cr_delta_b64 }))
        .await
        .assert_ok()
        .json();
    assert!(
        cr_delta_res["draft_content_json"]
            .to_string()
            .contains("Updated Policy Draft + CRDT-Room-Edit")
    );

    // Live published page is STILL untouched!
    assert_eq!(Page::find_or_fail(page_id).await?.content_version, 1);

    // Check Visual Diff & Add Review Comment
    app.post(format!("/docs/{page_id}/change-requests/{cr1_id}/comments"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "body": "LGTM, ready to merge." }))
        .await
        .assert_status(201);

    let detail: Value = app
        .get(format!("/docs/{page_id}/change-requests/{cr1_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(detail["change_request"]["diff"]["title_changed"], true);
    assert!(
        !detail["change_request"]["diff"]["blocks"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(detail["change_request"]["comments"].as_array().unwrap().len(), 1);

    // 3. External Guest Editor can create/update own CR, CANNOT approve or merge (403)
    let guest_invite: Value = app
        .post("/docs/spaces/GOV/guests")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "email": "guest.editor@vendor.example",
            "name": "Guest Editor",
            "page_id": page_id,
            "role": "editor"
        }))
        .await
        .assert_status(201)
        .json();
    let guest = User::find_or_fail(guest_invite["guest"]["user_id"].as_u64().unwrap()).await?;

    let guest_cr: Value = app
        .post(format!("/docs/{page_id}/change-requests"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .json(json!({ "title": "Guest Proposed Fix" }))
        .await
        .assert_status(201)
        .json();
    let guest_cr_id = guest_cr["change_request"]["id"].as_u64().unwrap();
    assert!(guest_cr["change_request"]["author"]["email"].is_null());

    app.post(format!("/docs/{page_id}/change-requests/{guest_cr_id}/approve"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .await
        .assert_status(403);
    app.post(format!("/docs/{page_id}/change-requests/{guest_cr_id}/merge"))
        .acting_as(&guest)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_status(403);

    // 4. Owner approves & merges CR1 -> updates live page, content_crdt, creates PageVersion, records AuditLog
    app.post(format!("/docs/{page_id}/change-requests/{cr1_id}/approve"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .assert_json_path("change_request.status", "approved");

    let merge_res: Value = app
        .post(format!("/docs/{page_id}/change-requests/{cr1_id}/merge"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(merge_res["change_request"]["status"], "merged");
    assert_eq!(merge_res["page"]["title"], "Security Policy v2");
    assert_eq!(merge_res["page"]["content_version"], 2);

    let merged_page = Page::find_or_fail(page_id).await?;
    assert!(
        merged_page
            .content_json
            .to_string()
            .contains("Updated Policy Draft + CRDT-Room-Edit")
    );
    let crdt_after_merge = yrs_bytes_to_tiptap_json(&load_crdt_bytes(page_id).await?.unwrap()).unwrap();
    assert!(
        crdt_after_merge
            .to_string()
            .contains("Updated Policy Draft + CRDT-Room-Edit")
    );

    let merged_ver_id = merge_res["merged_version_id"].as_u64().unwrap();
    let merged_ver = PageVersion::find_or_fail(merged_ver_id).await?;
    assert!(
        merged_ver
            .version_name
            .as_deref()
            .unwrap_or("")
            .starts_with(&format!("CR #{cr1_id}:"))
    );

    assert!(
        AuditLog::query()
            .filter(
                AuditLog::organization_id.eq(f.org.id)
                    & AuditLog::action.eq("change_request.merged")
                    & AuditLog::target_id.eq(page_id)
            )
            .exists()
            .await?
    );

    // 5. Stale-base guard: CR2 was based on version 1, live is now version 2 -> 409 stale_base: true
    app.post(format!("/docs/{page_id}/change-requests/{cr2_id}/merge"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_status(409)
        .assert_json_path("stale_base", true)
        .assert_json_path("current_version", 2)
        .assert_json_path("base_content_version", 1);

    Ok(())
}

#[derive(Default)]
struct MockGitHubRepoState {
    head_sha: String,
    head_message: String,
    tree_sha: String,
    truncated: bool,
    tree_entries: Vec<Value>,
    blobs: HashMap<String, Vec<u8>>,
    pushed_commits: Vec<Value>,
    pushed_blobs: Vec<String>,
    pushed_trees: Vec<Value>,
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> (String, String, String) {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0_u8; 4096];
    let mut expected_total = None;

    loop {
        let n = stream.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if expected_total.is_none()
            && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let h_end = pos + 4;
            let head_str = String::from_utf8_lossy(&buf[..pos]);
            let content_len = head_str
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        v.trim().parse::<usize>().ok()
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            expected_total = Some(h_end + content_len);
        }
        if let Some(total) = expected_total
            && buf.len() >= total
        {
            break;
        }
    }

    let raw = String::from_utf8_lossy(&buf).to_string();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let first_line = head.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_owned();
    let target = parts.next().unwrap_or("/").to_owned();
    (method, target, body.to_owned())
}

async fn spawn_mock_github_server(initial_state: MockGitHubRepoState) -> (SocketAddr, Arc<Mutex<MockGitHubRepoState>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock github");
    let addr = listener.local_addr().unwrap();
    let state = Arc::new(Mutex::new(initial_state));
    let state_clone = Arc::clone(&state);

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let state_inner = Arc::clone(&state_clone);
            tokio::spawn(async move {
                let (method, target, body) = read_http_request(&mut stream).await;
                let path = target.split('?').next().unwrap_or("/");
                let (status, resp_json): (&str, Value) = {
                    let mut guard = state_inner.lock().unwrap();
                    match (method.as_str(), path) {
                        ("GET", "/api/v3/repos/acme/handbook/git/ref/heads/main") => {
                            ("200 OK", json!({ "object": { "sha": guard.head_sha } }))
                        }
                        ("GET", p) if p.starts_with("/api/v3/repos/acme/handbook/git/commits/") => (
                            "200 OK",
                            json!({
                                "sha": guard.head_sha,
                                "message": guard.head_message,
                                "tree": { "sha": guard.tree_sha }
                            }),
                        ),
                        ("GET", p) if p.starts_with("/api/v3/repos/acme/handbook/git/trees/") => (
                            "200 OK",
                            json!({
                                "sha": guard.tree_sha,
                                "truncated": guard.truncated,
                                "tree": guard.tree_entries
                            }),
                        ),
                        ("GET", p) if p.starts_with("/api/v3/repos/acme/handbook/git/blobs/") => {
                            let sha = p.rsplit('/').next().unwrap_or("");
                            if let Some(bytes) = guard.blobs.get(sha) {
                                (
                                    "200 OK",
                                    json!({ "content": BASE64.encode(bytes), "encoding": "base64" }),
                                )
                            } else {
                                ("404 Not Found", json!({ "message": "blob not found" }))
                            }
                        }
                        ("POST", "/api/v3/repos/acme/handbook/git/blobs") => {
                            let val: Value = serde_json::from_str(&body).unwrap_or_default();
                            let content = val["content"].as_str().unwrap_or("").to_owned();
                            let idx = guard.pushed_blobs.len() + 1;
                            guard.pushed_blobs.push(content);
                            ("201 Created", json!({ "sha": format!("blob_out_{idx}") }))
                        }
                        ("POST", "/api/v3/repos/acme/handbook/git/trees") => {
                            let val: Value = serde_json::from_str(&body).unwrap_or_default();
                            guard.pushed_trees.push(val);
                            ("201 Created", json!({ "sha": "tree_out_1" }))
                        }
                        ("POST", "/api/v3/repos/acme/handbook/git/commits") => {
                            let val: Value = serde_json::from_str(&body).unwrap_or_default();
                            guard.pushed_commits.push(val);
                            ("201 Created", json!({ "sha": "commit_out_999" }))
                        }
                        ("PATCH", "/api/v3/repos/acme/handbook/git/refs/heads/main") => {
                            ("200 OK", json!({ "object": { "sha": "commit_out_999" } }))
                        }
                        _ => (
                            "404 Not Found",
                            json!({ "message": format!("unhandled {method} {path}") }),
                        ),
                    }
                };
                let body_bytes = serde_json::to_vec(&resp_json).unwrap();
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body_bytes.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.write_all(&body_bytes).await;
            });
        }
    });

    (addr, state)
}

#[laravel::test]
async fn git_sync_inbound_outbound_anti_loop_and_security_guards(app: Application) -> laravel::Result<()> {
    let local_disk = storage::fake("local")?;
    let f = fixture().await?;

    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "GIT", "name": "Git Docs Space", "kind": "workspace" }))
        .await
        .assert_status(201);
    let space = PageSpace::first_where(PageSpace::organization_id.eq(f.org.id) & PageSpace::key.eq("GIT"))
        .await?
        .expect("GIT space");

    // 1. Secret masking in DTO & SSRF validation
    let mut blobs = HashMap::new();
    let summary_md = b"- [Architecture](arch.md)\n- [Traversal](../../secret.md)\n- [Encoded](%2e%2e/secret.md)\n";
    let arch_md = b"# Architecture Guide\n\nClean content.\n\n![Diagram](./diagram.png)\n![Vector](./bad.svg)\n![Html](./evil.html)\n";
    let clean_svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><circle cx="5" cy="5" r="4"/></svg>"#;

    blobs.insert("sha_summary".to_owned(), summary_md.to_vec());
    blobs.insert("sha_arch".to_owned(), arch_md.to_vec());
    blobs.insert("sha_png".to_owned(), VALID_PNG.to_vec());
    blobs.insert("sha_svg".to_owned(), clean_svg.to_vec());
    blobs.insert("sha_html".to_owned(), b"<script>alert(1)</script>".to_vec());

    let (addr, mock_state) = spawn_mock_github_server(MockGitHubRepoState {
        head_sha: "commit_in_1".to_owned(),
        head_message: "docs: add architecture guide".to_owned(),
        tree_sha: "tree_in_1".to_owned(),
        tree_entries: vec![
            json!({ "path": "docs/SUMMARY.md", "mode": "100644", "type": "blob", "sha": "sha_summary", "size": summary_md.len() }),
            json!({ "path": "docs/arch.md", "mode": "100644", "type": "blob", "sha": "sha_arch", "size": arch_md.len() }),
            json!({ "path": "docs/diagram.png", "mode": "100644", "type": "blob", "sha": "sha_png", "size": VALID_PNG.len() }),
            json!({ "path": "docs/bad.svg", "mode": "100644", "type": "blob", "sha": "sha_svg", "size": clean_svg.len() }),
            json!({ "path": "docs/evil.html", "mode": "100644", "type": "blob", "sha": "sha_html", "size": 25 }),
            // Malicious symlink entry (120000 -> /etc/passwd)
            json!({ "path": "docs/passwd-link.md", "mode": "120000", "type": "symlink", "sha": "sha_symlink", "size": 11 }),
        ],
        blobs,
        ..Default::default()
    })
    .await;

    // First test SSRF guard: 169.254.169.254 without allowlist fails on pull cleanly as failed run
    app.put("/docs/spaces/GIT/git-sync")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "github",
            "repo_url": "http://169.254.169.254/acme/handbook",
            "branch": "main",
            "docs_root": "docs",
            "is_enabled": true
        }))
        .await
        .assert_ok();
    let ssrf_pull: Value = app
        .post("/docs/spaces/GIT/git-sync/pull")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(ssrf_pull["run"]["status"], "failed");
    assert!(
        ssrf_pull["run"]["error_message"]
            .as_str()
            .unwrap()
            .to_ascii_lowercase()
            .contains("ssrf")
    );

    // Embedded credentials in repo_url rejected with 422
    app.put("/docs/spaces/GIT/git-sync")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "github",
            "repo_url": "https://user:secret@github.com/acme/handbook"
        }))
        .await
        .assert_status(422);

    // Configure pointing to mock 127.0.0.1 server with ssrf_allowlist = ["127.0.0.1"]
    let webhook_secret = "git-sync-webhook-secret-123";
    let cfg_res: Value = app
        .put("/docs/spaces/GIT/git-sync")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "github",
            "repo_url": format!("http://127.0.0.1:{}/acme/handbook", addr.port()),
            "branch": "main",
            "docs_root": "docs",
            "is_enabled": true,
            "auto_push": true,
            "auto_pull": true,
            "access_token": "ghp_super_secret_token",
            "webhook_secret": webhook_secret,
            "ssrf_allowlist": ["127.0.0.1"]
        }))
        .await
        .assert_ok()
        .json();

    let cfg_id = cfg_res["config"]["id"].as_u64().unwrap();
    assert_eq!(cfg_res["config"]["has_access_token"], true);
    assert_eq!(cfg_res["config"]["has_webhook_secret"], true);
    assert!(!cfg_res.to_string().contains("ghp_super_secret_token"));
    assert!(!cfg_res.to_string().contains(webhook_secret));

    // 2. Inbound pull sync imports valid page + PNG and rejects symlink, traversal, and .svg/.html
    let pull_res: Value = app
        .post("/docs/spaces/GIT/git-sync/pull")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let run = &pull_res["run"];
    assert_eq!(run["status"], "partial"); // partial because warnings were emitted for blocked entries
    assert_eq!(run["pages_created"], 1);
    assert_eq!(run["assets_imported"], 1);

    let warnings = run["warnings"].as_array().unwrap();
    let codes: Vec<&str> = warnings.iter().filter_map(|w| w["code"].as_str()).collect();
    assert!(
        codes.contains(&"symlink_rejected"),
        "missing symlink_rejected in {codes:?}"
    );
    assert!(
        codes.contains(&"path_traversal_rejected"),
        "missing path_traversal_rejected in {codes:?}"
    );
    assert!(
        codes.contains(&"blocked_asset_type"),
        "missing blocked_asset_type in {codes:?}"
    );

    // Only Architecture Guide page created; zero pages for symlink or traversal
    let space_pages = Page::query()
        .filter(Page::space_id.eq(space.id) & Page::deleted_at.is_null())
        .get()
        .await?;
    assert_eq!(space_pages.len(), 1);
    let arch_page = &space_pages[0];
    assert_eq!(arch_page.title, "Architecture Guide");
    assert_eq!(arch_page.external_source.as_deref(), Some("git_sync"));

    // Only 1 valid PNG PageAsset stored (zero .svg / .html)
    let assets = PageAsset::query()
        .filter(PageAsset::page_id.eq(arch_page.id))
        .get()
        .await?;
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].mime_type, "image/png");
    local_disk.assert_exists(&assets[0].storage_path).await;

    // 3. Outbound push sync generates clean Markdown + SUMMARY.md + [compasify-sync] marker
    let push_res: Value = app
        .post("/docs/spaces/GIT/git-sync/push")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(push_res["run"]["status"], "success");
    assert_eq!(push_res["run"]["commit_sha"], "commit_out_999");

    {
        let guard = mock_state.lock().unwrap();
        assert_eq!(guard.pushed_commits.len(), 1);
        let commit_msg = guard.pushed_commits[0]["message"].as_str().unwrap();
        assert!(commit_msg.contains("[compasify-sync]"));
        let all_pushed = guard.pushed_blobs.join("\n");
        assert!(all_pushed.contains("Architecture Guide"));
        assert!(all_pushed.contains("SUMMARY") || all_pushed.contains("[Architecture Guide](arch.md)"));
    }

    // 4. Webhook anti-loop skips [compasify-sync] commits & rejects invalid signatures
    let sync_webhook_body = serde_json::to_vec(&json!({
        "ref": "refs/heads/main",
        "after": "commit_out_999",
        "head_commit": {
            "id": "commit_out_999",
            "message": "docs(GIT): sync 1 page(s) [compasify-sync]\n\nCompasify-Sync: space:1"
        }
    }))
    .unwrap();

    // Invalid signature -> 401
    app.post(format!("/webhooks/docs-git/{cfg_id}"))
        .header("accept", "application/json")
        .header("x-github-event", "push")
        .header("x-hub-signature-256", "sha256=deadbeef")
        .body(sync_webhook_body.clone())
        .await
        .assert_status(401);

    // Valid signature with [compasify-sync] -> skipped
    let valid_sig = sign_github_payload(webhook_secret, &sync_webhook_body);
    let skipped_wh: Value = app
        .post(format!("/webhooks/docs-git/{cfg_id}"))
        .header("accept", "application/json")
        .header("x-github-event", "push")
        .header("x-hub-signature-256", &valid_sig)
        .body(sync_webhook_body)
        .await
        .assert_ok()
        .json();
    assert_eq!(skipped_wh["skipped"], true);
    assert_eq!(skipped_wh["reason"], "anti_loop_marker");

    // Inbound pull when remote head commit carries [compasify-sync] creates a skipped run
    {
        let mut guard = mock_state.lock().unwrap();
        guard.head_sha = "commit_sync_echo".to_owned();
        guard.head_message = "docs(GIT): sync 1 page(s) [compasify-sync]".to_owned();
    }
    let skipped_pull: Value = app
        .post("/docs/spaces/GIT/git-sync/pull")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(skipped_pull["run"]["status"], "skipped");

    // Runs history endpoint lists recorded runs
    let runs_res: Value = app
        .get("/docs/spaces/GIT/git-sync/runs")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        runs_res["runs"].as_array().unwrap().len() >= 3,
        "expected inbound, outbound, and skipped runs"
    );
    assert!(
        SpaceGitSyncRun::query()
            .filter(SpaceGitSyncRun::space_id.eq(space.id))
            .exists()
            .await?
    );

    Ok(())
}

#[laravel::test]
async fn change_request_mode_blocks_import_overwrite_api_v1_partial_mutation_and_title_update_preserves_crdt(
    app: Application,
) -> laravel::Result<()> {
    use app::models::PageAccess;
    use laravel::http::client::Attachment;

    let f = fixture().await?;

    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "key": "CRLOCK",
            "name": "CR Strict Space",
            "kind": "workspace",
            "settings": { "require_change_requests": true }
        }))
        .await
        .assert_status(201);
    app.put("/docs/spaces/CRLOCK/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "user", "subject_id": f.editor.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": f.editor.id, "permission": "create_edit_pages" }
            ]
        }))
        .await
        .assert_ok();

    let space = PageSpace::first_where(PageSpace::organization_id.eq(f.org.id) & PageSpace::key.eq("CRLOCK"))
        .await?
        .expect("CRLOCK space");

    let created = create_page(
        &app,
        &f.owner,
        json!({
            "title": "Base Policy",
            "space_key": "CRLOCK",
            "access": "public",
            "content_json": {
                "type": "doc",
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Live v1" }] }]
            }
        }),
    )
    .await;
    let page_id = created["id"].as_u64().unwrap();

    // 1. PATCH /api/v1/docs/{page_id} with metadata + content_markdown must return 409 AND leave zero partial metadata mutations
    app.patch(format!("/api/v1/docs/{page_id}"))
        .header("authorization", format!("Bearer {}", f.owner_token))
        .header("accept", "application/json")
        .json(json!({
            "title": "Hijacked Title",
            "access": "private",
            "content_markdown": "Bypass content"
        }))
        .await
        .assert_status(409);

    let after_api_block = Page::find_or_fail(page_id).await?;
    assert_eq!(after_api_block.title, "Base Policy");
    assert_eq!(after_api_block.access, PageAccess::Public);

    // 2. docs_import Overwrite into require_change_requests space must be blocked with 409
    app.post("/docs/import")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .form([
            ("space_id", &space.id.to_string()),
            ("conflict_strategy", &"overwrite".to_owned()),
        ])
        .attach(
            "file",
            Attachment::from_data(b"# Base Policy\n\nOverwrite attempt\n".to_vec(), "Base Policy.md"),
        )
        .await
        .assert_status(409);

    let after_import_block = Page::find_or_fail(page_id).await?;
    assert!(
        after_import_block.content_json.to_string().contains("Live v1"),
        "expected Live v1 preserved"
    );
    assert!(
        !after_import_block
            .content_json
            .to_string()
            .contains("Overwrite attempt"),
        "overwrite bypassed require_change_requests"
    );

    // 3. update_change_request title-only update preserves draft_content_crdt item IDs
    let cr_res: Value = app
        .post(format!("/docs/{page_id}/change-requests"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "title": "Initial CR", "draft_title": "Base Policy" }))
        .await
        .assert_status(201)
        .json();
    let cr_id = cr_res["change_request"]["id"].as_u64().unwrap();

    let state_1: Value = app
        .get(format!("/docs/{page_id}/change-requests/{cr_id}/collab/state"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let bytes_1 = BASE64.decode(state_1["state_b64"].as_str().unwrap()).unwrap();

    // Apply a CRDT edit to the draft
    let doc_a = Doc::with_options(Options {
        client_id: 5101,
        offset_kind: OffsetKind::Utf16,
        ..Options::default()
    });
    {
        let mut txn = doc_a.transact_mut();
        txn.apply_update(Update::decode_v1(&bytes_1).unwrap()).unwrap();
    }
    let delta_a = {
        let sv = doc_a.transact().state_vector();
        let mut txn = doc_a.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
        let t = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        let len = t.len(&txn);
        t.insert(&mut txn, len, " [draft-a]");
        BASE64.encode(txn.encode_state_as_update_v1(&sv))
    };
    app.post(format!("/docs/{page_id}/change-requests/{cr_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": delta_a }))
        .await
        .assert_ok();

    #[derive(db::FromRow)]
    struct CrdtBytesRow {
        draft_content_crdt: Option<Vec<u8>>,
    }
    let cr_id_i64 = cr_id as i64;
    let before_rename = db::query!("SELECT draft_content_crdt FROM page_change_requests WHERE id = {cr_id_i64}")
        .select_one_as::<CrdtBytesRow>()
        .await?
        .and_then(|r| r.draft_content_crdt)
        .expect("crdt bytes");

    // Prepare concurrent peer delta against pre-rename CRDT state
    let doc_b = Doc::with_options(Options {
        client_id: 5102,
        offset_kind: OffsetKind::Utf16,
        ..Options::default()
    });
    {
        let mut txn = doc_b.transact_mut();
        txn.apply_update(Update::decode_v1(&bytes_1).unwrap()).unwrap();
    }
    let delta_b = {
        let sv = doc_b.transact().state_vector();
        let mut txn = doc_b.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
        let t = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        t.insert(&mut txn, 0, "[peer-b] ");
        BASE64.encode(txn.encode_state_as_update_v1(&sv))
    };

    // Title-only PATCH on CR must NOT reset draft_content_crdt
    app.patch(format!("/docs/{page_id}/change-requests/{cr_id}"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "title": "Renamed CR Only", "draft_title": "Renamed Draft Title" }))
        .await
        .assert_ok();

    let after_rename = db::query!("SELECT draft_content_crdt FROM page_change_requests WHERE id = {cr_id_i64}")
        .select_one_as::<CrdtBytesRow>()
        .await?
        .and_then(|r| r.draft_content_crdt)
        .expect("crdt bytes after rename");
    assert_eq!(
        before_rename, after_rename,
        "title-only CR update must preserve draft_content_crdt"
    );

    app.post(format!("/docs/{page_id}/change-requests/{cr_id}/collab/delta"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "update_b64": delta_b }))
        .await
        .assert_ok();

    let state_after: Value = app
        .get(format!("/docs/{page_id}/change-requests/{cr_id}/collab/state"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let merged = yrs_bytes_to_tiptap_json(&BASE64.decode(state_after["state_b64"].as_str().unwrap()).unwrap()).unwrap();
    assert!(merged.to_string().contains("[peer-b] Live v1 [draft-a]"), "{merged}");

    Ok(())
}

#[laravel::test]
async fn git_sync_summary_fragment_traversal_truncated_tree_unchanged_skip_and_delete_push(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture().await?;

    let summary = b"# Summary\n\n* [Intro](intro.md#overview)\n* [Guide](guides/guide.md#usage)\n* [Escape Up](../../secret.md#leak)\n* [Escape Mid](guides/../../etc/passwd.md#leak)\n".to_vec();
    let intro = b"# Intro\n\nSafe intro body.\n".to_vec();
    let guide = b"# Guide\n\nSafe guide body.\n".to_vec();
    let secret = b"# Secret\n\nMUST NOT IMPORT\n".to_vec();

    let (addr, mock_state) = spawn_mock_github_server(MockGitHubRepoState {
        head_sha: "commit_grx_1".to_owned(),
        head_message: "docs: seed summary with fragment traversal".to_owned(),
        tree_sha: "tree_grx_1".to_owned(),
        truncated: false,
        tree_entries: vec![
            json!({ "path": "docs/SUMMARY.md", "mode": "100644", "type": "blob", "sha": "b_sum", "size": summary.len() }),
            json!({ "path": "docs/intro.md", "mode": "100644", "type": "blob", "sha": "b_intro", "size": intro.len() }),
            json!({ "path": "docs/guides/guide.md", "mode": "100644", "type": "blob", "sha": "b_guide", "size": guide.len() }),
            json!({ "path": "../../secret.md", "mode": "100644", "type": "blob", "sha": "b_sec", "size": secret.len() }),
            json!({ "path": "etc/passwd.md", "mode": "100644", "type": "blob", "sha": "b_pwd", "size": secret.len() }),
        ],
        blobs: HashMap::from([
            ("b_sum".to_owned(), summary),
            ("b_intro".to_owned(), intro),
            ("b_guide".to_owned(), guide),
            ("b_sec".to_owned(), secret.clone()),
            ("b_pwd".to_owned(), secret),
        ]),
        ..Default::default()
    })
    .await;

    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "GRX", "name": "Git Edge Space", "kind": "workspace" }))
        .await
        .assert_status(201);
    let space = PageSpace::first_where(PageSpace::organization_id.eq(f.org.id) & PageSpace::key.eq("GRX"))
        .await?
        .expect("GRX space");

    app.put("/docs/spaces/GRX/git-sync")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "provider": "github",
            "repo_url": format!("http://127.0.0.1:{}/acme/handbook", addr.port()),
            "branch": "main",
            "docs_root": "docs",
            "access_token": "ghp_grx_test_secret_token",
            "webhook_secret": "whsec_grx_test_secret",
            "ssrf_allowlist": ["127.0.0.1"],
            "auto_push": false,
            "is_enabled": true
        }))
        .await
        .assert_ok();

    // 1. Pull imports intro.md#overview and guides/guide.md#usage, rejects #fragment traversal paths
    let pull_1: Value = app
        .post("/docs/spaces/GRX/git-sync/pull")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(pull_1["run"]["status"], "partial", "{pull_1}");

    let pages = Page::query()
        .filter(Page::organization_id.eq(f.org.id) & Page::space_id.eq(space.id))
        .get()
        .await?;
    let titles: Vec<&str> = pages.iter().map(|p| p.title.as_str()).collect();
    assert!(titles.contains(&"Intro"), "{titles:?}");
    assert!(titles.contains(&"Guide"), "{titles:?}");
    assert!(
        !titles.contains(&"Secret"),
        "fragment traversal imported secret: {titles:?}"
    );
    let guide_id = pages.iter().find(|p| p.title == "Guide").unwrap().id;

    // 2. truncated: true GitHub tree aborts cleanly without deleting pages
    {
        let mut guard = mock_state.lock().unwrap();
        guard.head_sha = "commit_trunc_2".to_owned();
        guard.truncated = true;
    }
    let trunc_res = app
        .post("/docs/spaces/GRX/git-sync/pull")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await;
    let trunc_status = trunc_res.status();
    if trunc_status.is_success() {
        let trunc_json: Value = trunc_res.json();
        assert_eq!(trunc_json["run"]["status"], "failed", "{trunc_json}");
        assert!(
            trunc_json["run"]["error_message"]
                .as_str()
                .unwrap_or("")
                .to_ascii_lowercase()
                .contains("truncat"),
            "{trunc_json}"
        );
    } else {
        assert!(matches!(trunc_status.as_u16(), 422 | 500 | 502));
    }
    let pages_after_trunc = Page::query()
        .filter(Page::organization_id.eq(f.org.id) & Page::space_id.eq(space.id))
        .count()
        .await?;
    assert_eq!(pages_after_trunc, 2);

    // 3. Outbound push, then unchanged remote tree skip via check_remote_tree_matches
    {
        let mut guard = mock_state.lock().unwrap();
        guard.truncated = false;
        guard.head_sha = "commit_grx_1".to_owned();
    }
    app.post("/docs/spaces/GRX/git-sync/push")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    assert_eq!(mock_state.lock().unwrap().pushed_commits.len(), 1);

    // Populate mock remote tree + blobs with the pushed tree so check_remote_tree_matches matches
    {
        let mut guard = mock_state.lock().unwrap();
        let tree_req = guard.pushed_trees.last().unwrap().clone();
        let items = tree_req["tree"].as_array().unwrap().clone();
        let blobs_snapshot = guard.pushed_blobs.clone();
        let mut new_entries = Vec::new();
        for item in items {
            let path = item["path"].as_str().unwrap().to_owned();
            let fake_sha = item["sha"].as_str().unwrap().to_owned();
            let idx: usize = fake_sha.strip_prefix("blob_out_").unwrap().parse().unwrap();
            let content_bytes = blobs_snapshot[idx - 1].as_bytes().to_vec();
            guard.blobs.insert(fake_sha.clone(), content_bytes);
            new_entries.push(json!({
                "path": path,
                "mode": "100644",
                "type": "blob",
                "sha": fake_sha
            }));
        }
        guard.tree_entries = new_entries;
        guard.head_sha = "commit_out_999".to_owned();
        guard.head_message = "docs(GRX): sync 2 page(s) [compasify-sync]".to_owned();
    }

    let unchanged_push: Value = app
        .post("/docs/spaces/GRX/git-sync/push")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(unchanged_push["run"]["status"], "skipped");
    assert_eq!(
        mock_state.lock().unwrap().pushed_commits.len(),
        1,
        "unchanged remote tree must skip creating a new commit"
    );

    // 4. Delete "Guide" page in Compasify, then push -> must NOT skip AND must emit deletion entry (sha: null) in GitHub tree!
    app.delete(format!("/docs/{guide_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();

    let del_push: Value = app
        .post("/docs/spaces/GRX/git-sync/push")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_ne!(
        del_push["run"]["status"], "skipped",
        "deletion must trigger outbound push"
    );
    let guard = mock_state.lock().unwrap();
    assert_eq!(guard.pushed_commits.len(), 2, "expected outbound deletion commit");
    let latest_tree = guard.pushed_trees.last().unwrap()["tree"].as_array().unwrap();
    let guide_delete_entry = latest_tree
        .iter()
        .find(|entry| entry["path"].as_str().is_some_and(|p| p.ends_with("guide.md")) && entry["sha"].is_null());
    assert!(
        guide_delete_entry.is_some(),
        "outbound GitHub tree must delete removed .md path with sha: null; got {latest_tree:?}"
    );

    Ok(())
}
