#![recursion_limit = "256"]

use std::io::Write;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    OrgRole, Organization, OrganizationMember, Page, PageAsset, PersonalApiToken, Project, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
use app::services::docs::MAX_REDIRECT_HOPS;
use app::services::tiptap::{self, ImportLinkContext};
use laravel::db::Json as DbJson;
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

fn build_zip(entries: &[(&str, &[u8])], method: CompressionMethod) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buf);
        let options = SimpleFileOptions::default().compression_method(method);
        for (path, data) in entries {
            writer.start_file(*path, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }
    buf.into_inner()
}

fn build_docx_with_media_and_link(href: &str, media_name: &str, media_bytes: &[u8]) -> Vec<u8> {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="svg" ContentType="image/svg+xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;

    let rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdImg1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{media_name}"/>
  <Relationship Id="rIdLink1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{href}" TargetMode="External"/>
</Relationships>"#
    );

    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>DOCX Probe</w:t></w:r></w:p>
    <w:p><w:hyperlink r:id="rIdLink1"><w:r><w:t>Click</w:t></w:r></w:hyperlink></w:p>
    <w:p><w:r><a:blip r:embed="rIdImg1"/></w:r></w:p>
  </w:body>
</w:document>"#;

    let media_path = format!("word/media/{media_name}");
    build_zip(
        &[
            ("[Content_Types].xml", content_types.as_bytes()),
            ("word/document.xml", doc_xml.as_bytes()),
            ("word/_rels/document.xml.rels", rels.as_bytes()),
            (&media_path, media_bytes),
        ],
        CompressionMethod::Deflated,
    )
}

async fn setup_org_and_project(app: &Application) -> laravel::Result<(Organization, User, User, Project, Project)> {
    let owner = User::factory().super_admin().create().await?;
    let dev = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Probe Org", Some("probe-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "PRB", "name": "Probe Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let proj1 = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("PRB"))
        .await?
        .expect("proj1");

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "PRB2", "name": "Probe Project 2", "template": "scrum" }))
        .await
        .assert_redirect();
    let proj2 = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("PRB2"))
        .await?
        .expect("proj2");

    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("Developers role");
    for p in [&proj1, &proj2] {
        create!(ProjectRoleAssignment {
            project_id: p.id,
            project_role_id: dev_role.id,
            subject_type: SubjectType::User,
            subject_id: dev.id,
        })
        .await?;
    }

    Ok((org, owner, dev, proj1, proj2))
}

async fn create_scoped_token(user: &User, project_ids: Vec<u64>) -> laravel::Result<String> {
    let raw = format!("jc_probe_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    let prefix = raw[..12].to_owned();
    let mut tok = create!(PersonalApiToken {
        user_id: user.id,
        name: "Scoped Probe",
        token_prefix: &prefix,
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    update!(tok {
        project_ids: Some(DbJson(project_ids))
    })
    .await?;
    Ok(raw)
}

#[laravel::test]
async fn tiptap_strips_entity_obfuscated_xss_urls_and_svg_in_html_and_markdown(
    _app: Application,
) -> laravel::Result<()> {
    let ctx = ImportLinkContext::default();

    let html = r#"
        <h1>Clean Heading</h1>
        <p><a href="&#106;avascript:alert(1)">dec</a></p>
        <p><a href="&#x6a;avascript&#58;alert(2)">hex</a></p>
        <p><a href="java&#x09;script:alert(3)">tab</a></p>
        <p><img src="&#106;avascript:alert(4)" alt="bad"></p>
        <p><img src="data:image/svg+xml,%3Csvg onload=alert(5)%3E" alt="data-svg"></p>
        <svg onload="alert(6)"><script>alert(7)</script><circle r="5"/></svg>
        <p>Preserved text</p>
    "#;

    let html_res = tiptap::html_to_doc(html, &ctx);
    let html_json = html_res.doc.to_string();
    assert!(!html_json.contains("javascript:"));
    assert!(!html_json.contains("alert("));
    assert!(!html_json.contains("<svg"));
    assert!(!html_json.contains("data:image/svg+xml"));
    assert!(html_json.contains("Preserved text"));

    let md = r#"
[ent](&#106;avascript:alert(1))
[hex](&#x6A;avascript:alert(2))
![svg](data:image/svg+xml,%3Csvg%20onload=alert(3)%3E)
![svg64](data:image/svg+xml;base64,PHN2Zz4=)
<a href="&#106;avascript:alert(4)">raw-html-in-md</a>
<svg onload="alert(5)"><text>xss</text></svg>
"#;
    let md_res = tiptap::markdown_to_doc(md, &ctx);
    let md_json = md_res.doc.to_string();
    assert!(!md_json.contains("javascript:"));
    assert!(!md_json.contains("alert("));
    assert!(!md_json.contains("data:image/svg+xml"));
    assert!(!md_json.contains("\"type\":\"image\""));
    assert!(!md_json.contains("\"type\":\"link\""));

    assert!(!tiptap::is_safe_url("java\tscript:alert(1)"));
    assert!(!tiptap::is_safe_url("JaVaScRiPt:alert(1)"));
    assert!(!tiptap::is_safe_url("data:text/html,<script>alert(1)</script>"));
    Ok(())
}

#[laravel::test]
async fn import_blocks_backslash_zip_traversal_docx_svg_and_zip_bomb_boundary(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let (_org, _owner, dev, proj1, _proj2) = setup_org_and_project(&app).await?;

    // 1. Backslash path traversal inside ZIP (`..\evil.md` and `sub\evil.md`) -> 422
    for bad_path in ["..\\evil.md", "sub\\..\\evil.md", "a\\b.md"] {
        let z = build_zip(&[(bad_path, b"# Evil")], CompressionMethod::Deflated);
        app.post("/docs/import")
            .acting_as(&dev)
            .header("accept", "application/json")
            .attach("file", Attachment::from_data(z, "backslash.zip"))
            .await
            .assert_status(422);
    }

    // 2. Zip-bomb boundary: ratio > 100:1 -> 422; ratio <= 100:1 -> 201
    let payload_over = vec![b'Z'; 250_000];
    let z_over = build_zip(&[("over.md", &payload_over)], CompressionMethod::Deflated);
    assert!(payload_over.len() / z_over.len().max(1) > 100);
    app.post("/docs/import")
        .acting_as(&dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(z_over, "over-ratio.zip"))
        .await
        .assert_status(422);

    // Stored (uncompressed) small markdown file has ratio 1:1 -> 201
    let z_stored = build_zip(&[("valid.md", b"# Valid Stored\n\nBody")], CompressionMethod::Stored);
    app.post("/docs/import")
        .acting_as(&dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(z_stored, "stored.zip"))
        .await
        .assert_status(201);

    // 3. SVG inside DOCX word/media/evil.svg & javascript: hyperlink -> blocked asset, stripped link
    let svg_bytes = br#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(1)</script></svg>"#;
    let docx_bytes = build_docx_with_media_and_link("javascript:alert(1)", "evil.svg", svg_bytes);
    let docx_res: Value = app
        .post(format!("/projects/{}/docs/import", proj1.id))
        .acting_as(&dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(docx_bytes, "evil-svg.docx"))
        .await
        .assert_status(201)
        .json();
    assert_eq!(docx_res["assets_stored"], 0);
    assert!(
        docx_res["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["code"] == "blocked_asset")
    );
    let page_id = docx_res["pages"][0]["id"].as_u64().unwrap();
    let page = Page::find_or_fail(page_id).await?;
    assert!(!page.content_json.to_string().contains("javascript:"));
    assert_eq!(
        PageAsset::query()
            .filter(PageAsset::page_id.eq(page_id))
            .count()
            .await?,
        0
    );

    Ok(())
}

#[laravel::test]
async fn page_import_batch_auth_and_release_show_payload_match(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let (org, _owner, dev, proj1, proj2) = setup_org_and_project(&app).await?;

    let stranger = User::factory().create().await?;
    create_organization_with_defaults(&stranger, "Other Org", Some("other-org")).await?;

    // Stage a workspace preview as dev in Org 1
    let ws_preview: Value = app
        .post("/docs/import/preview")
        .acting_as(&dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(b"# WS Batch\n\nHi".to_vec(), "ws.md"))
        .await
        .assert_ok()
        .json();
    let ws_batch_id = ws_preview["batch_id"].as_u64().unwrap();

    // Cross-org user cannot execute Org 1's batch_id -> 404
    app.post("/docs/import")
        .acting_as(&stranger)
        .header("accept", "application/json")
        .json(json!({ "batch_id": ws_batch_id, "conflict_strategy": "create_copy" }))
        .await
        .assert_status(404);

    // Same-org dev cannot execute workspace batch_id under project endpoint -> 404
    app.post(format!("/projects/{}/docs/import", proj1.id))
        .acting_as(&dev)
        .header("accept", "application/json")
        .json(json!({ "batch_id": ws_batch_id, "conflict_strategy": "create_copy" }))
        .await
        .assert_status(404);

    // Project-scoped API token (proj1 only) cannot poll workspace batch or import into proj2
    let scoped_tok = create_scoped_token(&dev, vec![proj1.id]).await?;
    app.get(format!("/api/v1/docs/import/{ws_batch_id}"))
        .token(&scoped_tok)
        .await
        .assert_status(403);
    app.post(format!("/api/v1/projects/{}/docs/import", proj2.id))
        .token(&scoped_tok)
        .attach("file", Attachment::from_data(b"# Wrong Proj".to_vec(), "p2.md"))
        .await
        .assert_status(403);

    // ReleaseShow.tsx createNativeDoc exact payload: Inertia POST /projects/{id}/docs { title, content_markdown }
    // Note: JSON requests return 201 Created; Inertia router.post sends x-inertia: true and receives a redirect.
    let release_resp = app
        .post(format!("/projects/{}/docs", proj1.id))
        .acting_as(&dev)
        .header("x-inertia", "true")
        .json(json!({
            "title": "PRB — v1.0.0 Release Notes",
            "content_markdown": "# Probe Project - v1.0.0\n\n## Story\n- **PRB-1** Ship feature (Done)"
        }))
        .await;
    release_resp.assert_redirect();
    let created_page = Page::query()
        .filter(Page::organization_id.eq(org.id) & Page::title.eq("PRB — v1.0.0 Release Notes"))
        .first()
        .await?
        .expect("release note page should be persisted");
    assert_eq!(created_page.project_id().await?, Some(proj1.id));
    assert!(created_page.content_json.to_string().contains("Probe Project - v1.0.0"));

    Ok(())
}

#[laravel::test]
async fn redirect_chain_exceeding_max_hops_terminates_with_404(app: Application) -> laravel::Result<()> {
    let (_org, owner, _dev, _proj1, _proj2) = setup_org_and_project(&app).await?;

    // Create 18 pages: P0 .. P17
    let mut ids = Vec::new();
    for i in 0..=17 {
        let res: Value = app
            .post("/docs")
            .acting_as(&owner)
            .header("accept", "application/json")
            .json(json!({ "title": format!("Hop404 {i}") }))
            .await
            .assert_status(201)
            .json();
        ids.push(res["id"].as_u64().unwrap());
    }

    // Link P0 -> P1 -> ... -> P16 -> P17 (17 hops > MAX_REDIRECT_HOPS=16)
    assert_eq!(MAX_REDIRECT_HOPS, 16);
    for i in 0..17 {
        app.post(format!("/docs/{}/redirect", ids[i]))
            .acting_as(&owner)
            .header("accept", "application/json")
            .json(json!({ "target_page_id": ids[i + 1] }))
            .await
            .assert_ok();
    }

    // P0 -> ... -> P17 exceeds MAX_REDIRECT_HOPS=16 and terminates safely with 404 (no infinite loop)
    app.get(format!("/docs/{}", ids[0]))
        .acting_as(&owner)
        .await
        .assert_status(404);

    // Meanwhile P1 -> ... -> P17 is exact 16 hops and still resolves to P17
    app.get(format!("/docs/{}", ids[1]))
        .acting_as(&owner)
        .await
        .assert_redirect_to(format!("/docs/{}", ids[17]));

    Ok(())
}

#[laravel::test]
async fn redirect_chain_max_hops_boundary_and_16_hop_cycle_check(app: Application) -> laravel::Result<()> {
    let (_org, owner, _dev, _proj1, _proj2) = setup_org_and_project(&app).await?;

    // Create 17 pages: P0 .. P16
    let mut ids = Vec::new();
    for i in 0..=16 {
        let res: Value = app
            .post("/docs")
            .acting_as(&owner)
            .header("accept", "application/json")
            .json(json!({ "title": format!("Hop {i}") }))
            .await
            .assert_status(201)
            .json();
        ids.push(res["id"].as_u64().unwrap());
    }

    // Link P0 -> P1 -> ... -> P16 (exact MAX_REDIRECT_HOPS = 16 hops)
    assert_eq!(MAX_REDIRECT_HOPS, 16);
    for i in 0..16 {
        app.post(format!("/docs/{}/redirect", ids[i]))
            .acting_as(&owner)
            .header("accept", "application/json")
            .json(json!({ "target_page_id": ids[i + 1] }))
            .await
            .assert_ok();
    }

    // 16-hop chain resolves cleanly from P0 -> P16
    app.get(format!("/docs/{}", ids[0]))
        .acting_as(&owner)
        .await
        .assert_redirect_to(format!("/docs/{}", ids[16]));

    // Closing the cycle P16 -> P0 must be rejected with 422!
    app.post(format!("/docs/{}/redirect", ids[16]))
        .acting_as(&owner)
        .header("accept", "application/json")
        .json(json!({ "target_page_id": ids[0] }))
        .await
        .assert_status(422);

    Ok(())
}
