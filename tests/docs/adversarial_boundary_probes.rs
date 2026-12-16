use std::collections::HashMap;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{OrgRole, OrganizationMember, User};
use app::services::{docs_diff, docs_export, docs_macros, docx_export, tiptap};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

#[test]
fn sanitize_page_properties_enforces_all_size_and_key_count_limits() {
    // > 1000 chars summary rejected
    let long_summary = "a".repeat(1001);
    assert!(tiptap::sanitize_page_properties(&json!({ "summary": long_summary })).is_err());

    // Exactly 1000 chars summary accepted
    let ok_summary = "a".repeat(1000);
    assert!(tiptap::sanitize_page_properties(&json!({ "summary": ok_summary })).is_ok());

    // > 160 chars owner rejected
    let long_owner = "b".repeat(161);
    assert!(tiptap::sanitize_page_properties(&json!({ "owner": long_owner })).is_err());

    // > 20 custom keys rejected
    let mut too_many = serde_json::Map::new();
    for i in 0..21 {
        too_many.insert(format!("k{i}"), json!("v"));
    }
    assert!(tiptap::sanitize_page_properties(&json!({ "custom": too_many })).is_err());

    // Exactly 20 custom keys accepted
    let mut max_custom = serde_json::Map::new();
    for i in 0..20 {
        max_custom.insert(format!("k{i}"), json!("v"));
    }
    assert!(tiptap::sanitize_page_properties(&json!({ "custom": max_custom })).is_ok());

    // > 64 char custom key rejected
    let mut long_key = serde_json::Map::new();
    long_key.insert("k".repeat(65), json!("v"));
    assert!(tiptap::sanitize_page_properties(&json!({ "custom": long_key })).is_err());

    // > 500 char custom value rejected
    let mut long_val = serde_json::Map::new();
    long_val.insert("team".to_owned(), json!("v".repeat(501)));
    assert!(tiptap::sanitize_page_properties(&json!({ "custom": long_val })).is_err());

    // Non-string custom value rejected
    assert!(tiptap::sanitize_page_properties(&json!({ "custom": { "num": 42 } })).is_err());
}

#[test]
fn sanitize_doc_blocks_xss_urls_unsafe_styles_invalid_dates_anchors_and_oversized_blocks() {
    let huge_mermaid = "graph TD;\n".to_owned() + &"A-->B;\n".repeat(6000);
    assert!(huge_mermaid.chars().count() > 32_768);

    let dirty = json!({
        "type": "doc",
        "content": [
            {
                "type": "paragraph",
                "content": [
                    {
                        "type": "text",
                        "text": "xss link",
                        "marks": [{ "type": "link", "attrs": { "href": "javascript:alert(1)" } }]
                    },
                    {
                        "type": "text",
                        "text": "data link",
                        "marks": [{ "type": "link", "attrs": { "href": "data:text/html,<script>alert(1)</script>" } }]
                    },
                    {
                        "type": "text",
                        "text": "url color",
                        "marks": [{ "type": "textStyle", "attrs": { "color": "url(javascript:alert(1))" } }]
                    },
                    {
                        "type": "text",
                        "text": "expr highlight",
                        "marks": [{ "type": "highlight", "attrs": { "color": "expression(alert(1))" } }]
                    },
                    { "type": "dateInline", "attrs": { "date": "2026-13-01" } },
                    { "type": "dateInline", "attrs": { "date": "2026-00-10" } },
                    { "type": "anchor", "attrs": { "id": "../evil" } },
                    { "type": "anchor", "attrs": { "id": "a".repeat(65) } }
                ]
            },
            {
                "type": "excerptInclude",
                "attrs": { "page_id": 0 }
            },
            {
                "type": "mermaidBlock",
                "attrs": { "code": huge_mermaid, "view_mode": "split" }
            }
        ]
    });

    let clean = tiptap::sanitize_doc_for_page(&dirty);
    let dumped = clean.to_string();
    assert!(!dumped.contains("javascript:"));
    assert!(!dumped.contains("data:text/html"));
    assert!(!dumped.contains("url("));
    assert!(!dumped.contains("expression("));
    assert!(!dumped.contains("2026-13-01"));
    assert!(!dumped.contains("2026-00-10"));
    assert!(!dumped.contains("../evil"));
    assert!(!dumped.contains("excerptInclude"));

    let mmd_code = clean["content"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["type"] == "mermaidBlock")
        .unwrap()["attrs"]["code"]
        .as_str()
        .unwrap();
    assert_eq!(mmd_code.chars().count(), 32_768);
}

#[laravel::test]
async fn mutual_excerpt_include_cycle_terminates_cleanly_in_html_md_pdf_and_docx(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Cycle Org", Some("cycle-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let page_a_id = app
        .post("/docs")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "title": "Cycle Page A" }))
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap();

    let page_b_id = app
        .post("/docs")
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "title": "Cycle Page B",
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "excerpt",
                    "attrs": { "name": "loop", "hidden": false },
                    "content": [
                        { "type": "paragraph", "content": [{ "type": "text", "text": "From B" }] },
                        { "type": "excerptInclude", "attrs": { "page_id": page_a_id, "excerpt_name": "loop" } }
                    ]
                }]
            }
        }))
        .await
        .assert_status(201)
        .json()["id"]
        .as_u64()
        .unwrap();

    app.patch(format!("/docs/{page_a_id}/content"))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [{
                    "type": "excerpt",
                    "attrs": { "name": "loop", "hidden": false },
                    "content": [
                        { "type": "paragraph", "content": [{ "type": "text", "text": "From A" }] },
                        { "type": "excerptInclude", "attrs": { "page_id": page_b_id, "excerpt_name": "loop" } }
                    ]
                }]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    let page_a = app::models::Page::find_or_fail(page_a_id).await?;
    let macros = docs_macros::resolve_for_document(&member, &page_a, &page_a.content_json).await?;

    let html = tiptap::to_clean_html_with_macros(&page_a.title, &page_a.content_json, true, &HashMap::new(), &macros);
    assert!(html.contains("From A"));
    assert!(html.contains("From B"));

    let md = tiptap::to_markdown_with_macros(&page_a.title, &page_a.content_json, true, &HashMap::new(), &macros);
    assert!(md.contains("From A"));
    assert!(md.contains("From B"));

    let pdf = docs_export::to_pdf_with_macros(
        &page_a.title,
        &page_a.content_json,
        true,
        &HashMap::new(),
        &HashMap::new(),
        &macros,
    )?;
    assert!(pdf.starts_with(b"%PDF-"));

    let docx = docx_export::to_docx(
        &page_a.title,
        &page_a.content_json,
        true,
        &HashMap::new(),
        &HashMap::new(),
        &macros,
    )?;
    assert!(docx.starts_with(b"PK"));

    // Also verify diff_documents on empty vs populated docs doesn't panic
    let diff = docs_diff::diff_documents("A", &tiptap::empty_doc(), "B", &page_a.content_json);
    assert!(diff.title_changed);
    assert!(!diff.blocks.is_empty());

    Ok(())
}
