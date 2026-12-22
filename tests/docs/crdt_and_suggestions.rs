use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{OrgRole, Organization, OrganizationMember, Page, PersonalApiToken, User};
use app::services::docs_collab::{self, PROSEMIRROR_FRAGMENT, yrs_bytes_to_tiptap_json};
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use laravel::db::{self, Json as DbJson};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use yrs::types::Attrs;
use yrs::updates::decoder::Decode;
use yrs::{Any, Doc, OffsetKind, Options, ReadTxn, Text, Transact, Update, WriteTxn, XmlElementPrelim, XmlFragment};

#[allow(dead_code)]
struct Fixture {
    org: Organization,
    owner: User,
    editor: User,
    commenter: User,
    viewer: User,
    owner_token: String,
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

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let editor = User::factory().create().await?;
    let commenter = User::factory().create().await?;
    let viewer = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "CRDT Org", Some("crdt-org")).await?;
    for u in [&editor, &commenter, &viewer] {
        add_member(&org, u).await?;
    }

    // Create space COLLAB with explicit grants: editor=edit, commenter=comment_only, viewer=view_only
    app.post("/docs/spaces")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "key": "COLLAB", "name": "Collab Space", "kind": "workspace" }))
        .await
        .assert_status(201);

    app.put("/docs/spaces/COLLAB/permissions")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "user", "subject_id": editor.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": editor.id, "permission": "create_edit_pages" },
                { "subject_type": "user", "subject_id": editor.id, "permission": "comment_pages" },
                { "subject_type": "user", "subject_id": commenter.id, "permission": "view_space" },
                { "subject_type": "user", "subject_id": commenter.id, "permission": "comment_pages" },
                { "subject_type": "user", "subject_id": viewer.id, "permission": "view_space" }
            ]
        }))
        .await
        .assert_ok();

    let owner_token = create_api_token(&owner, "owner-crdt").await?;

    Ok(Fixture {
        org,
        owner,
        editor,
        commenter,
        viewer,
        owner_token,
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

fn new_client_doc_from_state_b64(client_id: u64, state_b64: &str) -> Doc {
    let doc = Doc::with_options(Options {
        client_id,
        offset_kind: OffsetKind::Utf16,
        ..Options::default()
    });
    let bytes = BASE64.decode(state_b64).expect("valid state b64");
    if !bytes.is_empty() {
        let update = Update::decode_v1(&bytes).expect("valid yrs v1 update");
        doc.transact_mut().apply_update(update).expect("apply update");
    }
    doc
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
async fn concurrent_crdt_deltas_converge_losslessly_and_section_patch_preserves_siblings(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    let page_res = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "COLLAB",
            "title": "Architecture Spec",
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Overview" }] },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Base overview" }] },
                    { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "API Contract" }] },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Base API" }] },
                    { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Operations" }] },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Base ops" }] }
                ]
            }
        }),
    )
    .await;
    let page_id = page_res["id"].as_u64().unwrap();

    // Both owner and editor fetch initial CRDT state
    let state_a: Value = app
        .get(format!("/docs/{page_id}/collab/state"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let state_b: Value = app
        .get(format!("/docs/{page_id}/collab/state"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(state_a["can_edit"], true);
    assert_eq!(state_b["can_edit"], true);

    let doc_a = new_client_doc_from_state_b64(1001, state_a["state_b64"].as_str().unwrap());
    let doc_b = new_client_doc_from_state_b64(2002, state_b["state_b64"].as_str().unwrap());
    let sv_a = doc_a.transact().state_vector();
    let sv_b = doc_b.transact().state_vector();

    // Concurrent edit A: append to Overview paragraph (index 1)
    {
        let mut txn = doc_a.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p = frag.get(&txn, 1).unwrap().into_xml_element().unwrap();
        let txt = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        txt.push(&mut txn, " [owner-edit]");
    }
    // Concurrent edit B: append to Operations paragraph (index 5)
    {
        let mut txn = doc_b.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p = frag.get(&txn, 5).unwrap().into_xml_element().unwrap();
        let txt = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        txt.push(&mut txn, " [editor-edit]");
    }

    let delta_a_b64 = BASE64.encode(doc_a.transact().encode_diff_v1(&sv_a));
    let delta_b_b64 = BASE64.encode(doc_b.transact().encode_diff_v1(&sv_b));

    // Apply both deltas against the same base state -> BOTH succeed with 200 (0 409 Conflicts!)
    let (res_a, res_b) = tokio::join!(
        app.post(format!("/docs/{page_id}/collab/delta"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "update_b64": delta_a_b64 })),
        app.post(format!("/docs/{page_id}/collab/delta"))
            .acting_as(&f.editor)
            .header("accept", "application/json")
            .json(json!({ "update_b64": delta_b_b64 })),
    );
    res_a.assert_ok();
    res_b.assert_ok();

    let page_after = Page::find_or_fail(page_id).await?;
    let json_dump = page_after.content_json.to_string();
    assert!(json_dump.contains("Base overview [owner-edit]"));
    assert!(json_dump.contains("Base ops [editor-edit]"));

    let crdt_bytes = load_crdt_bytes(page_id).await?.expect("content_crdt populated");
    let crdt_doc = yrs_bytes_to_tiptap_json(&crdt_bytes).unwrap();
    assert!(crdt_doc.to_string().contains("Base overview [owner-edit]"));
    assert!(crdt_doc.to_string().contains("Base ops [editor-edit]"));

    // 2. apply_section_patch updates ONLY "API Contract" while preserving concurrent sibling edits
    let patched = docs_collab::apply_section_patch(
        &page_after,
        &f.owner,
        "API Contract",
        &[json!({
            "type": "paragraph",
            "content": [{ "type": "text", "text": "v2 REST + GraphQL contract" }]
        })],
        false,
    )
    .await?
    .expect("section patch succeeds");

    let patched_dump = patched.content_json.to_string();
    assert!(patched_dump.contains("Base overview [owner-edit]"));
    assert!(patched_dump.contains("v2 REST + GraphQL contract"));
    assert!(!patched_dump.contains("Base API"));
    assert!(patched_dump.contains("Base ops [editor-edit]"));

    Ok(())
}

#[laravel::test]
async fn delta_built_on_replaced_history_is_refused_instead_of_dropped(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let page_res = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "COLLAB",
            "title": "Replaced history",
            "content_json": {
                "type": "doc",
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Base" }] }]
            }
        }),
    )
    .await;
    let page_id = page_res["id"].as_u64().unwrap();
    let append_delta = |state: &Value, text: &str| {
        let doc = new_client_doc_from_state_b64(3003, state["state_b64"].as_str().unwrap());
        let sv = doc.transact().state_vector();
        {
            let mut txn = doc.transact_mut();
            let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
            let p = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
            let txt = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
            txt.push(&mut txn, text);
        }
        BASE64.encode(doc.transact().encode_diff_v1(&sv))
    };
    let fetch_state = async || -> Value {
        app.get(format!("/docs/{page_id}/collab/state"))
            .acting_as(&f.editor)
            .header("accept", "application/json")
            .await
            .assert_ok()
            .json()
    };

    let stale_delta = append_delta(&fetch_state().await, " stale");
    let page = Page::find_or_fail(page_id).await?;
    docs_collab::sync_crdt_from_doc(page_id, &page.content_json).await?;

    let refused: Value = app
        .post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": stale_delta }))
        .await
        .assert_status(409)
        .json();
    assert_eq!(refused["resync_required"], true);
    assert_eq!(
        Page::find_or_fail(page_id).await?.content_version,
        page.content_version,
        "a refused delta must not change the page"
    );

    let fresh_delta = append_delta(&fetch_state().await, " fresh");
    app.post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": fresh_delta }))
        .await
        .assert_ok();
    let saved = Page::find_or_fail(page_id).await?.content_json.to_string();
    assert!(saved.contains("Base fresh"), "{saved}");

    Ok(())
}

#[laravel::test]
async fn crdt_server_write_authz_lock_archive_demotion_and_untrusted_delta_sanitization(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    let page_res = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "COLLAB",
            "title": "Protected CRDT Doc",
            "content_json": {
                "type": "doc",
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Original Safe Body" }] }]
            }
        }),
    )
    .await;
    let page_id = page_res["id"].as_u64().unwrap();

    let state: Value = app
        .get(format!("/docs/{page_id}/collab/state"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();

    // Prepare a valid delta from editor
    let client_doc = new_client_doc_from_state_b64(3003, state["state_b64"].as_str().unwrap());
    let sv = client_doc.transact().state_vector();
    {
        let mut txn = client_doc.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
        let txt = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        txt.push(&mut txn, " [mutated]");
    }
    let valid_delta_b64 = BASE64.encode(client_doc.transact().encode_diff_v1(&sv));

    // 1. Viewer CRDT write delta -> 403, DB untouched
    app.post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(json!({ "update_b64": valid_delta_b64 }))
        .await
        .assert_status(403);
    assert!(
        !Page::find_or_fail(page_id)
            .await?
            .content_json
            .to_string()
            .contains("[mutated]")
    );

    // 2. is_locked = true -> 403 without mutating DB
    app.post(format!("/docs/{page_id}/lock"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": valid_delta_b64 }))
        .await
        .assert_status(403);
    assert!(
        !Page::find_or_fail(page_id)
            .await?
            .content_json
            .to_string()
            .contains("[mutated]")
    );

    app.delete(format!("/docs/{page_id}/lock"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // 3. archived_at != null -> 403 without mutating DB
    app.post(format!("/docs/{page_id}/archive"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();
    app.post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": valid_delta_b64 }))
        .await
        .assert_status(403);
    app.delete(format!("/docs/{page_id}/archive"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();

    // 4. require_change_requests = true -> 409 without mutating DB
    app.patch("/docs/spaces/COLLAB")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "settings": { "require_change_requests": true } }))
        .await
        .assert_ok();
    app.post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": valid_delta_b64 }))
        .await
        .assert_status(409)
        .assert_json_path("change_request_required", true);
    assert!(
        !Page::find_or_fail(page_id)
            .await?
            .content_json
            .to_string()
            .contains("[mutated]")
    );

    app.patch("/docs/spaces/COLLAB")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "settings": { "require_change_requests": false } }))
        .await
        .assert_ok();

    // 5. Untrusted CRDT delta with forged suggestionInsert author_id != actor.id -> 403
    let forged_doc = new_client_doc_from_state_b64(4004, state["state_b64"].as_str().unwrap());
    let sv_forged = forged_doc.transact().state_vector();
    {
        let mut txn = forged_doc.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
        let txt = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        let mut mark_attrs = std::collections::HashMap::new();
        mark_attrs.insert("suggestion_id".to_owned(), Any::String("sug-spoof".into()));
        mark_attrs.insert("author_id".to_owned(), Any::from(f.owner.id as i64)); // spoofed!
        mark_attrs.insert("author_name".to_owned(), Any::String("Owner".into()));
        mark_attrs.insert("created_at".to_owned(), Any::String("2026-12-16T00:00:00Z".into()));
        let mut attrs = Attrs::new();
        attrs.insert("suggestionInsert".into(), Any::Map(std::sync::Arc::new(mark_attrs)));
        txt.insert_with_attributes(&mut txn, 0, "SPOOFED ", attrs);
    }
    let forged_b64 = BASE64.encode(forged_doc.transact().encode_diff_v1(&sv_forged));
    app.post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": forged_b64 }))
        .await
        .assert_status(403);
    assert!(
        !Page::find_or_fail(page_id)
            .await?
            .content_json
            .to_string()
            .contains("SPOOFED")
    );

    // 6. Untrusted CRDT delta injecting forbidden node (<script>/evilScript) & javascript: link -> sanitized before commit
    let xss_doc = new_client_doc_from_state_b64(5005, state["state_b64"].as_str().unwrap());
    let sv_xss = xss_doc.transact().state_vector();
    {
        let mut txn = xss_doc.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        frag.push_back(&mut txn, XmlElementPrelim::empty("script"));
        let p = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
        let txt = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        let mut link_attrs = std::collections::HashMap::new();
        link_attrs.insert("href".to_owned(), Any::String("javascript:alert(1)".into()));
        let mut attrs = Attrs::new();
        attrs.insert("link".into(), Any::Map(std::sync::Arc::new(link_attrs)));
        txt.insert_with_attributes(&mut txn, 0, "ClickEvil", attrs);
    }
    let xss_b64 = BASE64.encode(xss_doc.transact().encode_diff_v1(&sv_xss));
    let xss_res: Value = app
        .post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": xss_b64 }))
        .await
        .assert_ok()
        .json();
    assert_eq!(xss_res["resync_required"], true);
    let sanitized_page = Page::find_or_fail(page_id).await?;
    let page_dump = sanitized_page.content_json.to_string().to_ascii_lowercase();
    assert!(!page_dump.contains("javascript:"));
    assert!(!page_dump.contains("\"script\""));
    let crdt_dump = yrs_bytes_to_tiptap_json(&load_crdt_bytes(page_id).await?.unwrap())
        .unwrap()
        .to_string()
        .to_ascii_lowercase();
    assert!(!crdt_dump.contains("javascript:"));
    assert!(!crdt_dump.contains("\"script\""));

    // 7. Demote editor to Viewer only -> subsequent CRDT delta rejected with 403
    app.put("/docs/spaces/COLLAB/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "user", "subject_id": f.editor.id, "permission": "view_space" }
            ]
        }))
        .await
        .assert_ok();
    app.post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": valid_delta_b64 }))
        .await
        .assert_status(403);

    Ok(())
}

#[laravel::test]
async fn suggesting_mode_propose_accept_reject_and_non_crdt_mutation_syncs_crdt(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;

    let page_res = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "COLLAB",
            "title": "Database Choice",
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "We use MySQL in production." }] }
                ]
            }
        }),
    )
    .await;
    let page_id = page_res["id"].as_u64().unwrap();

    // 1. Commenter cannot send raw CRDT delta (403), CAN propose suggestion via POST /suggestions/propose
    let state: Value = app
        .get(format!("/docs/{page_id}/collab/state"))
        .acting_as(&f.commenter)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(state["can_edit"], false);
    assert_eq!(state["can_suggest"], true);

    let proposed_doc = json!({
        "type": "doc",
        "content": [{
            "type": "paragraph",
            "content": [
                { "type": "text", "text": "We use " },
                {
                    "type": "text",
                    "text": "MySQL",
                    "marks": [{
                        "type": "suggestionDelete",
                        "attrs": {
                            "suggestion_id": "sug_db_1",
                            "author_id": f.commenter.id,
                            "author_name": f.commenter.name,
                            "created_at": "2026-12-16T00:00:00Z"
                        }
                    }]
                },
                {
                    "type": "text",
                    "text": "PostgreSQL",
                    "marks": [{
                        "type": "suggestionInsert",
                        "attrs": {
                            "suggestion_id": "sug_db_1",
                            "author_id": f.commenter.id,
                            "author_name": f.commenter.name,
                            "created_at": "2026-12-16T00:00:00Z"
                        }
                    }]
                },
                { "type": "text", "text": " in production." }
            ]
        }]
    });

    // Commenter trying to sneak non-suggestion edit gets 403
    app.post(format!("/docs/{page_id}/suggestions/propose"))
        .acting_as(&f.commenter)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "proposed_content_json": {
                "type": "doc",
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Sneaky rewrite." }] }]
            }
        }))
        .await
        .assert_status(403);

    // Valid suggestion proposal succeeds
    let prop_res: Value = app
        .post(format!("/docs/{page_id}/suggestions/propose"))
        .acting_as(&f.commenter)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "proposed_content_json": proposed_doc
        }))
        .await
        .assert_ok()
        .json();
    let v_after_propose = prop_res["content_version"].as_i64().unwrap() as i32;

    // Commenter CANNOT accept or reject suggestions -> 403
    app.post(format!("/docs/{page_id}/suggestions/decide"))
        .acting_as(&f.commenter)
        .header("accept", "application/json")
        .json(json!({ "suggestion_id": "sug_db_1", "decision": "accept" }))
        .await
        .assert_status(403);

    // Editor accepts replacement -> MySQL removed, PostgreSQL unwrapped
    let accepted_res: Value = app
        .post(format!("/docs/{page_id}/suggestions/decide"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "suggestion_id": "sug_db_1", "decision": "accept" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(
        accepted_res["content_json"]["content"][0]["content"][0]["text"],
        "We use PostgreSQL in production."
    );
    assert!(accepted_res["content_json"]["content"][0]["content"][0]["marks"].is_null());
    let crdt_after_accept = yrs_bytes_to_tiptap_json(&load_crdt_bytes(page_id).await?.unwrap()).unwrap();
    assert_eq!(
        crdt_after_accept["content"][0]["content"][0]["text"],
        "We use PostgreSQL in production."
    );

    // Propose a second suggestion and Reject -> original text restored
    let v_before_reject = accepted_res["content_version"].as_i64().unwrap() as i32;
    assert!(v_before_reject > v_after_propose);
    let reject_proposal = json!({
        "type": "doc",
        "content": [{
            "type": "paragraph",
            "content": [
                { "type": "text", "text": "We use " },
                {
                    "type": "text",
                    "text": "PostgreSQL",
                    "marks": [{
                        "type": "suggestionDelete",
                        "attrs": {
                            "suggestion_id": "sug_db_2",
                            "author_id": f.commenter.id,
                            "author_name": f.commenter.name,
                            "created_at": "2026-12-16T00:01:00Z"
                        }
                    }]
                },
                {
                    "type": "text",
                    "text": "SQLite",
                    "marks": [{
                        "type": "suggestionInsert",
                        "attrs": {
                            "suggestion_id": "sug_db_2",
                            "author_id": f.commenter.id,
                            "author_name": f.commenter.name,
                            "created_at": "2026-12-16T00:01:00Z"
                        }
                    }]
                },
                { "type": "text", "text": " in production." }
            ]
        }]
    });
    app.post(format!("/docs/{page_id}/suggestions/propose"))
        .acting_as(&f.commenter)
        .header("accept", "application/json")
        .json(json!({ "expected_version": v_before_reject, "proposed_content_json": reject_proposal }))
        .await
        .assert_ok();

    let rejected_res: Value = app
        .post(format!("/docs/{page_id}/suggestions/decide"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "suggestion_id": "sug_db_2", "decision": "reject" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(
        rejected_res["content_json"]["content"][0]["content"][0]["text"],
        "We use PostgreSQL in production."
    );
    assert!(rejected_res["content_json"]["content"][0]["content"][0]["marks"].is_null());

    // 2. Non-CRDT mutation cross-path check: create manual snapshot v1, update via api_v1, then restore snapshot
    let snap: Value = app
        .post(format!("/docs/{page_id}/versions"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "version_name": "PostgreSQL Baseline" }))
        .await
        .assert_status(201)
        .json();
    let snap_id = snap["version"]["id"].as_u64().unwrap();

    // Update via API v1 -> collab/state must reflect API v1 update
    let cur_ver = Page::find_or_fail(page_id).await?.content_version;
    app.patch(format!("/api/v1/docs/{page_id}"))
        .token(&f.owner_token)
        .json(json!({
            "expected_version": cur_ver,
            "content_markdown": "Updated via API v1 body"
        }))
        .await
        .assert_ok();

    let state_after_api: Value = app
        .get(format!("/docs/{page_id}/collab/state"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let decoded_after_api =
        yrs_bytes_to_tiptap_json(&BASE64.decode(state_after_api["state_b64"].as_str().unwrap()).unwrap()).unwrap();
    assert!(decoded_after_api.to_string().contains("Updated via API v1 body"));

    // Restore version -> collab/state must reflect restored version
    app.post(format!("/docs/{page_id}/versions/{snap_id}/restore"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok();

    let state_after_restore: Value = app
        .get(format!("/docs/{page_id}/collab/state"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let decoded_after_restore = yrs_bytes_to_tiptap_json(
        &BASE64
            .decode(state_after_restore["state_b64"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert!(
        decoded_after_restore
            .to_string()
            .contains("We use PostgreSQL in production.")
    );
    assert!(!decoded_after_restore.to_string().contains("Updated via API v1 body"));

    Ok(())
}

#[laravel::test]
async fn crdt_in_place_redaction_synced_block_propagation_and_concurrent_section_patch(
    app: Application,
) -> laravel::Result<()> {
    use app::models::PageSyncedBlock;

    let f = fixture(&app).await?;

    // 1. Restricted syncedBlock source (owned by owner, private -> editor cannot view)
    let priv_src = create_page(
        &app,
        &f.owner,
        json!({ "title": "Private Synced Source", "space_key": "COLLAB", "access": "private" }),
    )
    .await;
    let priv_src_id = priv_src["id"].as_u64().unwrap();
    let priv_sb_res: Value = app
        .post(format!("/docs/{priv_src_id}/synced-blocks"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Top Secret Synced Body" }] }]
        }))
        .await
        .assert_status(201)
        .json();
    let secret_sync_id = priv_sb_res["synced_block"]["sync_group_id"]
        .as_str()
        .unwrap()
        .to_owned();
    app.patch(format!("/docs/{priv_src_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "syncedBlock",
                    "attrs": { "sync_group_id": &secret_sync_id, "source_page_id": priv_src_id },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Top Secret Synced Body" }] }]
                }]
            }
        }))
        .await
        .assert_ok();

    // Host page editable by f.editor embeds sibling text + restricted syncedBlock
    let host = create_page(
        &app,
        &f.owner,
        json!({ "title": "CRDT Host With Secret Block", "space_key": "COLLAB", "access": "public" }),
    )
    .await;
    let host_id = host["id"].as_u64().unwrap();
    app.patch(format!("/docs/{host_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Sibling overview" }] },
                    {
                        "type": "syncedBlock",
                        "attrs": { "sync_group_id": &secret_sync_id, "source_page_id": priv_src_id },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Top Secret Synced Body" }] }]
                    },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Trailing sibling" }] }
                ]
            }
        }))
        .await
        .assert_ok();

    // Unauthorized can_edit=true editor receives in-place redacted CRDT state, preserves sibling CRDT item IDs
    let editor_state_res: Value = app
        .get(format!("/docs/{host_id}/collab/state"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(editor_state_res["can_edit"], true);
    let editor_bytes = BASE64.decode(editor_state_res["state_b64"].as_str().unwrap()).unwrap();
    let editor_decoded = yrs_bytes_to_tiptap_json(&editor_bytes).unwrap();
    assert!(!editor_decoded.to_string().contains("Top Secret Synced Body"));
    assert!(editor_decoded.to_string().contains("[Restricted Block]"));

    // Editor edits sibling paragraph 0 using the redacted doc's CRDT IDs -> merges cleanly without corrupting restricted block
    let editor_state_b64 = editor_state_res["state_b64"].as_str().unwrap();
    let doc_ed = new_client_doc_from_state_b64(4101, editor_state_b64);
    let delta_ed_b64 = {
        let sv_before = doc_ed.transact().state_vector();
        let mut txn = doc_ed.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p0 = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
        let t0 = p0.get(&txn, 0).unwrap().into_xml_text().unwrap();
        let len = t0.len(&txn);
        t0.insert(&mut txn, len, " [sibling-ok]");
        BASE64.encode(txn.encode_state_as_update_v1(&sv_before))
    };

    app.post(format!("/docs/{host_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": delta_ed_b64 }))
        .await
        .assert_ok();

    // Owner still sees hydrated "Top Secret Synced Body" AND editor's "Sibling overview [sibling-ok]"
    let owner_show: Value = app
        .get(format!("/docs/{host_id}"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        owner_show["content_json"]
            .to_string()
            .contains("Sibling overview [sibling-ok]")
    );
    assert!(
        owner_show["content_json"]
            .to_string()
            .contains("Top Secret Synced Body")
    );
    assert!(owner_show["content_json"].to_string().contains("Trailing sibling"));
    let editor_show: Value = app
        .get(format!("/docs/{host_id}"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(editor_show["content_json"].to_string().contains("[Restricted Block]"));
    assert!(
        !editor_show["content_json"]
            .to_string()
            .contains("Top Secret Synced Body")
    );

    // 2. Authorized syncedBlock edits via apply_page_delta AND apply_section_patch propagate to PageSyncedBlock & sibling pages
    let pub_src = create_page(
        &app,
        &f.owner,
        json!({ "title": "Public Synced Source", "space_key": "COLLAB", "access": "public" }),
    )
    .await;
    let pub_src_id = pub_src["id"].as_u64().unwrap();
    let pub_sb_res: Value = app
        .post(format!("/docs/{pub_src_id}/synced-blocks"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": [{ "type": "paragraph", "content": [{ "type": "text", "text": "SLA v1" }] }]
        }))
        .await
        .assert_status(201)
        .json();
    let pub_sync_id = pub_sb_res["synced_block"]["sync_group_id"].as_str().unwrap().to_owned();
    app.patch(format!("/docs/{pub_src_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Shared Clause" }] },
                    {
                        "type": "syncedBlock",
                        "attrs": { "sync_group_id": &pub_sync_id, "source_page_id": pub_src_id },
                        "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "SLA v1" }] }]
                    }
                ]
            }
        }))
        .await
        .assert_ok();

    let sibling = create_page(
        &app,
        &f.owner,
        json!({ "title": "Sibling Consumer", "space_key": "COLLAB", "access": "public" }),
    )
    .await;
    let sibling_id = sibling["id"].as_u64().unwrap();
    app.patch(format!("/docs/{sibling_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "syncedBlock",
                    "attrs": { "sync_group_id": &pub_sync_id, "source_page_id": pub_src_id },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "stale" }] }]
                }]
            }
        }))
        .await
        .assert_ok();

    // 2a. apply_page_delta on authorized syncedBlock
    let pub_src_bytes = load_crdt_bytes(pub_src_id).await?.unwrap();
    let doc_pub = new_client_doc_from_state_b64(4102, &BASE64.encode(&pub_src_bytes));
    let delta_pub_b64 = {
        let sv_before = doc_pub.transact().state_vector();
        let mut txn = doc_pub.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let sb = frag.get(&txn, 1).unwrap().into_xml_element().unwrap();
        let p = sb.get(&txn, 0).unwrap().into_xml_element().unwrap();
        let t = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        let len = t.len(&txn);
        t.insert(&mut txn, len, " + delta-update");
        BASE64.encode(txn.encode_state_as_update_v1(&sv_before))
    };
    app.post(format!("/docs/{pub_src_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": delta_pub_b64 }))
        .await
        .assert_ok();

    let psb_after_delta = PageSyncedBlock::first_where(PageSyncedBlock::sync_group_id.eq(&pub_sync_id))
        .await?
        .unwrap();
    assert!(
        psb_after_delta
            .content_json
            .to_string()
            .contains("SLA v1 + delta-update")
    );
    let sib_after_delta: Value = app
        .get(format!("/docs/{sibling_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        sib_after_delta["content_json"]
            .to_string()
            .contains("SLA v1 + delta-update")
    );

    // 2b. apply_section_patch updating syncedBlock propagates to PageSyncedBlock & sibling
    let pub_src_latest = Page::find_or_fail(pub_src_id).await?;
    docs_collab::apply_section_patch(
        &pub_src_latest,
        &f.owner,
        "Shared Clause",
        &[json!({
            "type": "syncedBlock",
            "attrs": { "sync_group_id": &pub_sync_id, "source_page_id": pub_src_id },
            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "SLA v2 via section patch" }] }]
        })],
        false,
    )
    .await?
    .expect("section patch updates syncedBlock");

    let psb_after_patch = PageSyncedBlock::first_where(PageSyncedBlock::sync_group_id.eq(&pub_sync_id))
        .await?
        .unwrap();
    assert!(
        psb_after_patch
            .content_json
            .to_string()
            .contains("SLA v2 via section patch")
    );
    let sib_after_patch: Value = app
        .get(format!("/docs/{sibling_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert!(
        sib_after_patch["content_json"]
            .to_string()
            .contains("SLA v2 via section patch")
    );

    // 3. Concurrent apply_section_patch on Section Alpha + delta edit on Section Beta converge cleanly
    let multi = create_page(
        &app,
        &f.owner,
        json!({ "title": "Concurrent Sections", "space_key": "COLLAB", "access": "public" }),
    )
    .await;
    let multi_id = multi["id"].as_u64().unwrap();
    app.patch(format!("/docs/{multi_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Section Alpha" }] },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Alpha base" }] },
                    { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Section Beta" }] },
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Beta base" }] }
                ]
            }
        }))
        .await
        .assert_ok();

    let multi_page = Page::find_or_fail(multi_id).await?;
    let multi_bytes = load_crdt_bytes(multi_id).await?.unwrap();
    let doc_beta = new_client_doc_from_state_b64(4103, &BASE64.encode(&multi_bytes));
    let delta_beta_b64 = {
        let sv_before = doc_beta.transact().state_vector();
        let mut txn = doc_beta.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p_beta = frag.get(&txn, 3).unwrap().into_xml_element().unwrap();
        let t_beta = p_beta.get(&txn, 0).unwrap().into_xml_text().unwrap();
        let len = t_beta.len(&txn);
        t_beta.insert(&mut txn, len, " [concurrent-beta]");
        BASE64.encode(txn.encode_state_as_update_v1(&sv_before))
    };

    let alpha_blocks = vec![json!({
        "type": "paragraph",
        "content": [{ "type": "text", "text": "Alpha patched concurrently" }]
    })];
    let (patch_res, delta_res) = tokio::join!(
        docs_collab::apply_section_patch(&multi_page, &f.owner, "Section Alpha", &alpha_blocks, false,),
        app.post(format!("/docs/{multi_id}/collab/delta"))
            .acting_as(&f.editor)
            .header("accept", "application/json")
            .json(json!({ "update_b64": delta_beta_b64 })),
    );
    assert!(patch_res.unwrap().is_ok());
    delta_res.assert_ok();

    let multi_after = Page::find_or_fail(multi_id).await?;
    let multi_dump = multi_after.content_json.to_string();
    assert!(multi_dump.contains("Alpha patched concurrently"), "{multi_dump}");
    assert!(multi_dump.contains("Beta base [concurrent-beta]"), "{multi_dump}");
    let multi_crdt = yrs_bytes_to_tiptap_json(&load_crdt_bytes(multi_id).await?.unwrap()).unwrap();
    assert!(multi_crdt.to_string().contains("Alpha patched concurrently"));
    assert!(multi_crdt.to_string().contains("Beta base [concurrent-beta]"));

    Ok(())
}

#[laravel::test]
async fn propose_suggestion_preserves_mid_sentence_whitespace_and_blocks_forged_delete_mark(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let created = create_page(
        &app,
        &f.owner,
        json!({ "title": "Whitespace Suggestion", "space_key": "COLLAB", "access": "public" }),
    )
    .await;
    let page_id = created["id"].as_u64().unwrap();

    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 1,
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": "We use MySQL in production." }]
                }]
            }
        }))
        .await
        .assert_ok();

    // 1. Propose replacement preserving leading/trailing whitespace around inline marks
    let proposed_doc = json!({
        "type": "doc",
        "content": [{
            "type": "paragraph",
            "content": [
                { "type": "text", "text": "We use " },
                {
                    "type": "text",
                    "text": "MySQL",
                    "marks": [{ "type": "suggestionDelete", "attrs": { "suggestion_id": "sug_ws_1", "author_id": f.commenter.id, "author_name": f.commenter.name } }]
                },
                {
                    "type": "text",
                    "text": "PostgreSQL",
                    "marks": [{ "type": "suggestionInsert", "attrs": { "suggestion_id": "sug_ws_1", "author_id": f.commenter.id, "author_name": f.commenter.name } }]
                },
                { "type": "text", "text": " in production." }
            ]
        }]
    });

    let prop_res: Value = app
        .post(format!("/docs/{page_id}/suggestions/propose"))
        .acting_as(&f.commenter)
        .header("accept", "application/json")
        .json(json!({
            "expected_version": 2,
            "proposed_content_json": proposed_doc
        }))
        .await
        .assert_ok()
        .json();

    let check_whitespace = |doc: &Value, label: &str| {
        let runs = doc["content"][0]["content"].as_array().expect(label);
        assert_eq!(runs[0]["text"], "We use ", "{label}: {runs:?}");
        assert_eq!(runs[1]["text"], "MySQL", "{label}: {runs:?}");
        assert_eq!(runs[2]["text"], "PostgreSQL", "{label}: {runs:?}");
        assert_eq!(runs[3]["text"], " in production.", "{label}: {runs:?}");
    };

    check_whitespace(&prop_res["content_json"], "HTTP propose response");
    let db_page = Page::find_or_fail(page_id).await?;
    check_whitespace(&db_page.content_json, "DB content_json");
    let crdt_doc = yrs_bytes_to_tiptap_json(&load_crdt_bytes(page_id).await?.unwrap()).unwrap();
    check_whitespace(&crdt_doc, "CRDT content_crdt");

    // 2. Editor delta forging suggestionDelete with another user's author_id must be rejected (403)
    let base_bytes = load_crdt_bytes(page_id).await?.unwrap();
    let doc_forged = new_client_doc_from_state_b64(4104, &BASE64.encode(&base_bytes));
    let forged_delta_b64 = {
        let sv = doc_forged.transact().state_vector();
        let mut txn = doc_forged.transact_mut();
        let frag = txn.get_or_insert_xml_fragment(PROSEMIRROR_FRAGMENT);
        let p = frag.get(&txn, 0).unwrap().into_xml_element().unwrap();
        let t = p.get(&txn, 0).unwrap().into_xml_text().unwrap();
        let mut attrs = Attrs::new();
        attrs.insert(
            "suggestionDelete".into(),
            Any::from(std::collections::HashMap::from([
                ("suggestion_id".to_owned(), Any::from("sug_forged_del")),
                ("author_id".to_owned(), Any::from(f.owner.id as i64)),
            ])),
        );
        t.insert_with_attributes(&mut txn, 0, "FORGED", attrs);
        BASE64.encode(txn.encode_state_as_update_v1(&sv))
    };

    app.post(format!("/docs/{page_id}/collab/delta"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "update_b64": forged_delta_b64 }))
        .await
        .assert_status(403);

    Ok(())
}

#[laravel::test]
async fn author_can_extend_and_withdraw_own_pending_suggestion_but_not_others(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let created = create_page(
        &app,
        &f.owner,
        json!({ "title": "Growing Suggestion", "space_key": "COLLAB", "access": "public" }),
    )
    .await;
    let page_id = created["id"].as_u64().unwrap();

    let doc_with = |runs: Vec<Value>| json!({ "type": "doc", "content": [{ "type": "paragraph", "content": runs }] });
    let base = |text: &str| json!({ "type": "text", "text": text });
    let insert = |sid: &str, author: u64, text: &str, at: &str| {
        json!({ "type": "text", "text": text, "marks": [{ "type": "suggestionInsert", "attrs": {
            "suggestion_id": sid, "author_id": author, "author_name": "Someone", "created_at": at
        }}]})
    };
    let me = f.commenter.id;

    app.patch(format!("/docs/{page_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "expected_version": 1, "content_json": doc_with(vec![
            base("Hello"),
            insert("sug_owner", f.owner.id, " theirs", "2026-01-01T00:00:00Z"),
        ]) }))
        .await
        .assert_ok();
    let theirs = || insert("sug_owner", f.owner.id, " theirs", "2026-01-01T00:00:00Z");

    let mine = insert("sug_mine", me, " one", "2026-01-01T00:00:01Z");
    let more = insert("sug_mine", me, " two", "2026-01-01T00:00:02Z");
    let steps = [
        (vec![base("Hello"), theirs(), mine.clone()], 200),
        (vec![base("Hello"), theirs(), mine.clone(), more.clone()], 200),
        // Neither the page text nor another person's suggestion may change along the way.
        (vec![base("Hi"), theirs(), mine.clone(), more.clone()], 403),
        (vec![base("Hello"), mine.clone(), more], 403),
        (
            vec![base("Hello"), theirs(), insert("sug_owner", me, " forged", "")],
            403,
        ),
        (
            vec![base("Hello"), insert("sug_owner", me, " forged", ""), theirs()],
            403,
        ),
        (vec![base("Hello"), theirs()], 200),
    ];
    for (index, (runs, status)) in steps.into_iter().enumerate() {
        let version = Page::find_or_fail(page_id).await?.content_version;
        let response = app
            .post(format!("/docs/{page_id}/suggestions/propose"))
            .acting_as(&f.commenter)
            .header("accept", "application/json")
            .json(json!({ "expected_version": version, "proposed_content_json": doc_with(runs) }))
            .await;
        assert_eq!(response.status().as_u16(), status, "step {index}");
    }

    let page = Page::find_or_fail(page_id).await?;
    // The other person's suggestion is still on the page, but it is not searchable text yet.
    assert!(page.content_json.to_string().contains(" theirs"));
    assert_eq!(page.content_stripped.as_deref().unwrap_or_default().trim(), "Hello");
    Ok(())
}

#[laravel::test]
async fn an_empty_page_can_be_filled_from_a_template_by_editors_only(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let page = create_page(&app, &f.editor, json!({ "space_key": "COLLAB", "title": "Blank" })).await;
    let page_id = page["id"].as_u64().unwrap();
    let templates: Value = app
        .get("/docs/templates")
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let template_id = templates["templates"][0]["id"].as_u64().unwrap();
    let url = format!("/docs/{page_id}/template-content");
    let body = json!({ "template_id": template_id });

    let filled: Value = app
        .post(&url)
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(body.clone())
        .await
        .assert_ok()
        .json();
    assert_eq!(filled["content_json"]["type"], "doc");

    app.post(&url)
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .json(body)
        .await
        .assert_forbidden();
    Ok(())
}

async fn continue_writing(app: &Application, user: &User) -> Value {
    let payload: Value = app
        .get("/docs?space=COLLAB")
        .acting_as(user)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    payload["mine"]["continueWriting"].clone()
}

#[laravel::test]
async fn docs_home_lists_what_the_reader_wrote(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let page = create_page(&app, &f.editor, json!({ "space_key": "COLLAB", "title": "Mine" })).await;

    assert_eq!(continue_writing(&app, &f.editor).await[0]["id"], page["id"]);
    assert_eq!(continue_writing(&app, &f.viewer).await, json!([]));
    Ok(())
}

#[laravel::test]
async fn deciding_a_suggestion_removes_the_blocks_it_empties(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let attrs = json!({
        "suggestion_id": "sug_drop_block",
        "author_id": f.editor.id,
        "author_name": f.editor.name,
        "created_at": "2026-12-16T00:00:00Z"
    });
    let page = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "COLLAB",
            "title": "Trim",
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "paragraph", "content": [{ "type": "text", "text": "Keep this." }] },
                    { "type": "bulletList", "content": [{ "type": "listItem", "content": [
                        { "type": "paragraph", "content": [{
                            "type": "text", "text": "Drop this.",
                            "marks": [{ "type": "suggestionDelete", "attrs": attrs }]
                        }] }
                    ] }] }
                ]
            }
        }),
    )
    .await;
    let page_id = page["id"].as_u64().unwrap();

    let accepted: Value = app
        .post(format!("/docs/{page_id}/suggestions/decide"))
        .acting_as(&f.editor)
        .header("accept", "application/json")
        .json(json!({ "suggestion_id": "sug_drop_block", "decision": "accept" }))
        .await
        .assert_ok()
        .json();

    let blocks = accepted["content_json"]["content"].as_array().unwrap();
    assert_eq!(blocks.len(), 1, "the emptied list should be gone: {blocks:?}");
    assert_eq!(blocks[0]["content"][0]["text"], "Keep this.");
    Ok(())
}
