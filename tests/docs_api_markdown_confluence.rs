#![recursion_limit = "256"]

use std::io::Write;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    ConfluenceImportBatch, OrgRole, OrganizationMember, Page, PageAsset, PageLog, PageLogEntityType, PersonalApiToken,
    Project, ProjectRole, ProjectRoleAssignment, SubjectType, SystemSetting, User,
};
use laravel::db::Json as DbJson;
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

const VALID_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

struct Fixture {
    owner: User,
    dev: User,
    project: Project,
    owner_token: String,
    scoped_token: String,
}

async fn create_api_token(user: &User, name: &str, project_ids: Option<Vec<u64>>) -> laravel::Result<String> {
    let raw = format!("jc_test_{}", laravel::str::random(32));
    let hash = hex::encode(Sha256::digest(raw.as_bytes()));
    let prefix = raw[..12].to_owned();
    let mut tok = create!(PersonalApiToken {
        user_id: user.id,
        name,
        token_prefix: &prefix,
        token_hash: &hash,
        scopes: DbJson(vec!["read".to_owned(), "write".to_owned()]),
        last_used_at: None,
        expires_at: None,
    })
    .await?;
    if let Some(pids) = project_ids {
        update!(tok {
            project_ids: Some(DbJson(pids))
        })
        .await?;
    }
    Ok(raw)
}

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let dev = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "API & Confluence Org", Some("api-conf-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: dev.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "REL", "name": "Release Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("REL"))
        .await?
        .expect("project created");

    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("Developers role");
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: dev.id,
    })
    .await?;

    let owner_token = create_api_token(&owner, "Owner Token", None).await?;
    let scoped_token = create_api_token(&dev, "Project Scoped Token", Some(vec![project.id])).await?;

    Ok(Fixture {
        owner,
        dev,
        project,
        owner_token,
        scoped_token,
    })
}

fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buf);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (path, data) in entries {
            writer.start_file(*path, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }
    buf.into_inner()
}

fn contains_node_type(node: &Value, target_type: &str) -> bool {
    if node.get("type").and_then(Value::as_str) == Some(target_type) {
        return true;
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            if contains_node_type(child, target_type) {
                return true;
            }
        }
    }
    false
}

fn contains_mark_type(node: &Value, target_mark: &str) -> bool {
    if let Some(marks) = node.get("marks").and_then(Value::as_array)
        && marks
            .iter()
            .any(|m| m.get("type").and_then(Value::as_str) == Some(target_mark))
    {
        return true;
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            if contains_mark_type(child, target_mark) {
                return true;
            }
        }
    }
    false
}

fn collect_link_hrefs(node: &Value, out: &mut Vec<String>) {
    if let Some(marks) = node.get("marks").and_then(Value::as_array) {
        for mark in marks {
            if mark.get("type").and_then(Value::as_str) == Some("link")
                && let Some(href) = mark.pointer("/attrs/href").and_then(Value::as_str)
            {
                out.push(href.to_owned());
            }
        }
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            collect_link_hrefs(child, out);
        }
    }
}

#[laravel::test]
async fn release_notes_markdown_to_native_doc_and_api_v1_parity(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = fixture(&app).await?;

    // 1. Release Notes -> Native Doc flow (POST /projects/{project}/docs with content_markdown)
    let release_md = "# REL — v2.4.0 Release Notes\n\n## Highlights\n\n- [x] **Fast** Markdown AST\n- [ ] Follow-up item\n\n| Issue | Summary |\n| --- | --- |\n| REL-1 | Native Doc Export |\n\n> [!WARNING]\n> Run database migrations first.\n";
    let release_res: Value = app
        .post(format!("/projects/{}/docs", f.project.id))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "title": "REL — v2.4.0 Release Notes",
            "content_markdown": release_md
        }))
        .await
        .assert_status(201)
        .json();
    let release_page_id = release_res["id"].as_u64().unwrap();
    let release_page = Page::find_or_fail(release_page_id).await?;
    assert!(contains_node_type(&release_page.content_json, "heading"));
    assert!(contains_node_type(&release_page.content_json, "taskList"));
    assert!(contains_node_type(&release_page.content_json, "table"));
    assert!(contains_node_type(&release_page.content_json, "callout"));
    assert!(contains_mark_type(&release_page.content_json, "bold"));
    let stripped = release_page.content_stripped.as_deref().unwrap_or("");
    assert!(!stripped.contains("- [x]"));
    assert!(!stripped.contains("**Fast**"));

    // Web mutually exclusive format check -> 422
    app.post("/docs")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "title": "Conflict Formats",
            "content_json": { "type": "doc", "content": [] },
            "content_markdown": "# Conflict"
        }))
        .await
        .assert_status(422);

    // 2. API v1 OpenAPI UI preserved on GET /api/v1/docs (200 HTML)
    let openapi_ui = app.get("/api/v1/docs").await;
    openapi_ui
        .assert_ok()
        .assert_header_contains("content-type", "text/html")
        .assert_see("Compasify REST API v1");

    // 3. POST /api/v1/pages, POST /api/v1/docs/pages, and POST /api/v1/projects/{project}/docs
    //    with content_markdown and content_html (sanitizing XSS)
    let api_md: Value = app
        .post("/api/v1/pages")
        .token(&f.owner_token)
        .json(json!({
            "title": "API Workspace Markdown",
            "content_markdown": "## Overview\n\n- [x] Shipped **API**\n"
        }))
        .await
        .assert_status(201)
        .json();
    let api_md_id = api_md["id"].as_u64().unwrap();
    assert!(contains_node_type(&api_md["content_json"], "heading"));
    assert!(contains_node_type(&api_md["content_json"], "taskList"));
    assert!(contains_mark_type(&api_md["content_json"], "bold"));

    let api_html: Value = app
        .post("/api/v1/docs/pages")
        .token(&f.owner_token)
        .json(json!({
            "title": "API Sanitized HTML",
            "content_html": "<h2>Safe</h2><p>Hello <a href=\"javascript:alert(1)\">click</a></p><script>alert(1)</script><img src=\"https://example.com/a.png\" onerror=\"alert(2)\">"
        }))
        .await
        .assert_status(201)
        .json();
    let html_json_str = api_html["content_json"].to_string();
    assert!(!html_json_str.contains("javascript:"));
    assert!(!html_json_str.contains("<script"));
    assert!(!html_json_str.contains("onerror"));
    assert!(contains_node_type(&api_html["content_json"], "heading"));

    let proj_api_md: Value = app
        .post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.scoped_token)
        .json(json!({
            "title": "Scoped Project Doc",
            "content_markdown": "# Project Spec\n\nContent with `inline code`."
        }))
        .await
        .assert_status(201)
        .json();
    assert!(contains_node_type(&proj_api_md["content_json"], "heading"));
    assert!(contains_mark_type(&proj_api_md["content_json"], "code"));

    // 4. Sending both content_json and content_markdown -> 422
    app.post("/api/v1/pages")
        .token(&f.owner_token)
        .json(json!({
            "title": "Both Formats",
            "content_json": { "type": "doc", "content": [] },
            "content_markdown": "# Hello"
        }))
        .await
        .assert_status(422);

    app.post(format!("/api/v1/projects/{}/docs", f.project.id))
        .token(&f.owner_token)
        .json(json!({
            "title": "Both Formats Project",
            "content_json": { "type": "doc", "content": [] },
            "content_html": "<p>Hello</p>"
        }))
        .await
        .assert_status(422);

    app.patch(format!("/api/v1/docs/{api_md_id}"))
        .token(&f.owner_token)
        .json(json!({
            "content_json": { "type": "doc", "content": [] },
            "content_markdown": "# Conflict"
        }))
        .await
        .assert_status(422);

    // 5. PATCH /api/v1/docs/{page} with content_markdown updates content cleanly
    let patched: Value = app
        .patch(format!("/api/v1/docs/{api_md_id}"))
        .token(&f.owner_token)
        .json(json!({
            "title": "API Workspace Markdown v2",
            "content_markdown": "# Updated\n\n> [!TIP]\n> Updated via Markdown PATCH."
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(patched["title"], "API Workspace Markdown v2");
    assert_eq!(patched["content_version"], 2);
    assert!(contains_node_type(&patched["content_json"], "callout"));

    // 6. Route Shadowing Guard: POST /api/v1/docs/import works for workspace docs (not shadowed by /docs/{page})
    let ws_import: Value = app
        .post("/api/v1/docs/import")
        .token(&f.owner_token)
        .attach(
            "file",
            Attachment::from_data(b"# Imported Via API\n\nBody text.\n".to_vec(), "api-ws.md"),
        )
        .await
        .assert_status(201)
        .json();
    assert_eq!(ws_import["status"], "completed");
    assert_eq!(ws_import["created"], 1);
    assert_eq!(ws_import["pages"][0]["title"], "Imported Via API");

    // 7. Project-scoped token attempting to create/import Workspace doc is rejected (403)
    app.post("/api/v1/pages")
        .token(&f.scoped_token)
        .json(json!({ "title": "Forbidden Workspace", "content_markdown": "# Nope" }))
        .await
        .assert_status(403);

    app.post("/api/v1/docs/pages")
        .token(&f.scoped_token)
        .json(json!({ "title": "Forbidden Workspace 2", "content_markdown": "# Nope" }))
        .await
        .assert_status(403);

    app.post("/api/v1/docs/import")
        .token(&f.scoped_token)
        .attach(
            "file",
            Attachment::from_data(b"# Forbidden Workspace Import".to_vec(), "forbidden.md"),
        )
        .await
        .assert_status(403);

    app.post("/api/v1/docs/import/preview")
        .token(&f.scoped_token)
        .attach(
            "file",
            Attachment::from_data(b"# Forbidden Preview".to_vec(), "forbidden.md"),
        )
        .await
        .assert_status(403);

    // Same scoped token CAN import into its allowed project
    let proj_import: Value = app
        .post(format!("/api/v1/projects/{}/docs/import", f.project.id))
        .token(&f.scoped_token)
        .attach(
            "file",
            Attachment::from_data(b"# Project API Import\n\nAllowed.\n".to_vec(), "proj.md"),
        )
        .await
        .assert_status(201)
        .json();
    assert_eq!(proj_import["created"], 1);

    Ok(())
}

#[laravel::test]
async fn confluence_offline_archive_and_batch_promote_on_s3(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let s3_disk = storage::fake("s3")?;
    let f = fixture(&app).await?;

    let mut sys = SystemSetting::current().await?;
    update!(sys { storage_driver: "s3" }).await?;

    // 1. Offline Confluence Space XML (entities.xml) archive with macros, <ri:page>, valid PNG & blocked SVG
    let entities_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<hibernate-generic>
  <object class="Space" package="com.atlassian.confluence.spaces">
    <id name="id">10</id>
    <property name="key">OFFLINE</property>
  </object>
  <object class="Page" package="com.atlassian.confluence.pages">
    <id name="id">100</id>
    <property name="title">Parent Guide</property>
    <property name="contentStatus">current</property>
    <collection name="bodyContents" class="java.util.Collection">
      <element class="BodyContent" package="com.atlassian.confluence.core"><id name="id">200</id></element>
    </collection>
    <collection name="attachments" class="java.util.Collection">
      <element class="Attachment" package="com.atlassian.confluence.pages"><id name="id">300</id></element>
      <element class="Attachment" package="com.atlassian.confluence.pages"><id name="id">301</id></element>
    </collection>
  </object>
  <object class="Page" package="com.atlassian.confluence.pages">
    <id name="id">101</id>
    <property name="title">Child Spec</property>
    <property name="contentStatus">current</property>
    <property name="parent" class="Page" package="com.atlassian.confluence.pages"><id name="id">100</id></property>
    <collection name="bodyContents" class="java.util.Collection">
      <element class="BodyContent" package="com.atlassian.confluence.core"><id name="id">201</id></element>
    </collection>
  </object>
  <object class="BodyContent" package="com.atlassian.confluence.core">
    <id name="id">200</id>
    <property name="bodyType">2</property>
    <property name="body"><![CDATA[
      <ac:structured-macro ac:name="toc"></ac:structured-macro>
      <ac:structured-macro ac:name="info"><ac:rich-text-body><p>Offline Confluence notice</p></ac:rich-text-body></ac:structured-macro>
      <ac:structured-macro ac:name="expand"><ac:parameter ac:name="title">Details</ac:parameter><ac:rich-text-body><p>Hidden toggle body</p></ac:rich-text-body></ac:structured-macro>
      <p>Status: <ac:structured-macro ac:name="status"><ac:parameter ac:name="title">Approved</ac:parameter><ac:parameter ac:name="colour">Green</ac:parameter></ac:structured-macro></p>
      <p>Read <ac:link><ri:page ri:content-title="Child Spec"/></ac:link></p>
      <p><ac:image><ri:attachment ri:filename="arch.png"/></ac:image></p>
      <p><ac:image><ri:attachment ri:filename="evil.svg"/></ac:image></p>
    ]]></property>
  </object>
  <object class="BodyContent" package="com.atlassian.confluence.core">
    <id name="id">201</id>
    <property name="bodyType">2</property>
    <property name="body"><![CDATA[<p>Child specification content.</p>]]></property>
  </object>
  <object class="Attachment" package="com.atlassian.confluence.pages">
    <id name="id">300</id>
    <property name="fileName">arch.png</property>
    <property name="content" class="Page"><id name="id">100</id></property>
  </object>
  <object class="Attachment" package="com.atlassian.confluence.pages">
    <id name="id">301</id>
    <property name="fileName">evil.svg</property>
    <property name="content" class="Page"><id name="id">100</id></property>
  </object>
</hibernate-generic>"#;

    let svg_bytes = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
    let xml_zip = build_zip(&[
        ("export/entities.xml", entities_xml.as_bytes()),
        ("export/attachments/100/300/1", VALID_PNG),
        ("export/attachments/100/301/1", svg_bytes),
    ]);

    let archive_res: Value = app
        .post(format!("/projects/{}/confluence/import-archive", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(xml_zip, "confluence-space.zip"))
        .await
        .assert_status(201)
        .json();

    let batch_id = archive_res["batch"]["id"].as_u64().unwrap();
    assert_eq!(archive_res["batch"]["storage_disk"], "s3");
    assert!(archive_res["batch"]["confluence_instance_id"].is_null());
    assert_eq!(archive_res["drafts"].as_array().unwrap().len(), 2);

    let db_batch = ConfluenceImportBatch::find_or_fail(batch_id).await?;
    assert_eq!(db_batch.storage_disk, "s3");

    // Valid PNG staged on S3 and served 200; SVG blocked and 404
    let staged_png_path = format!("confluence-imports/{}/{}/100-0-arch.png", f.project.id, batch_id);
    s3_disk.assert_exists(&staged_png_path).await;
    s3_disk
        .assert_missing(&format!(
            "confluence-imports/{}/{}/100-1-evil.svg",
            f.project.id, batch_id
        ))
        .await;

    app.get(format!(
        "/projects/{}/confluence/imports/{}/assets/100-0-arch.png",
        f.project.id, batch_id
    ))
    .acting_as(&f.dev)
    .await
    .assert_ok();

    app.get(format!(
        "/projects/{}/confluence/imports/{}/assets/100-1-evil.svg",
        f.project.id, batch_id
    ))
    .acting_as(&f.dev)
    .await
    .assert_status(404);

    // 2. Promote batch -> Native Docs on S3, preserving macros, resolving <ri:page>, storing PageAsset on S3
    let promote_res: Value = app
        .post(format!(
            "/projects/{}/confluence/batches/{}/promote",
            f.project.id, batch_id
        ))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({}))
        .await
        .assert_status(201)
        .json();
    let promoted = promote_res["pages"].as_array().unwrap();
    assert_eq!(promoted.len(), 2);

    let parent_id = promoted.iter().find(|p| p["title"] == "Parent Guide").unwrap()["id"]
        .as_u64()
        .unwrap();
    let child_id = promoted.iter().find(|p| p["title"] == "Child Spec").unwrap()["id"]
        .as_u64()
        .unwrap();

    let parent_page = Page::find_or_fail(parent_id).await?;
    let child_page = Page::find_or_fail(child_id).await?;
    assert_eq!(child_page.parent_id, Some(parent_id));

    assert!(contains_node_type(&parent_page.content_json, "tocBlock"));
    assert!(contains_node_type(&parent_page.content_json, "callout"));
    assert!(contains_node_type(&parent_page.content_json, "toggleBlock"));
    assert!(contains_node_type(&parent_page.content_json, "statusBadge"));

    // <ri:page> link rewritten to /projects/{project}/docs/{child_id} and PageLog created
    let mut hrefs = Vec::new();
    collect_link_hrefs(&parent_page.content_json, &mut hrefs);
    let expected_child_url = format!("/projects/{}/docs/{}", f.project.id, child_id);
    assert!(
        hrefs.iter().any(|h| h == &expected_child_url),
        "expected rewritten <ri:page> link {expected_child_url}, got {hrefs:?}"
    );
    assert!(
        PageLog::query()
            .filter(
                PageLog::page_id.eq(parent_id)
                    & PageLog::entity_type.eq(PageLogEntityType::Page)
                    & PageLog::target_page_id.eq(child_id)
            )
            .exists()
            .await?
    );

    // PageAsset migrated via file_storage::store_validated_bytes onto S3 and serves 200
    let assets = PageAsset::query()
        .filter(PageAsset::page_id.eq(parent_id))
        .get()
        .await?;
    assert_eq!(assets.len(), 1);
    assert_eq!(assets[0].storage_disk, "s3");
    assert_eq!(assets[0].filename, "100-0-arch.png");
    s3_disk.assert_exists(&assets[0].storage_path).await;
    app.get(assets[0].url()).acting_as(&f.dev).await.assert_ok();

    // 3. Offline Confluence HTML .zip export fallback also works on S3
    let html_zip = build_zip(&[
        (
            "html-export/index.html",
            b"<html><body><h1>Index</h1></body></html>",
        ),
        (
            "html-export/architecture.html",
            b"<html><body><h1>HTML Space Page</h1><p><img src=\"images/pic.png\" alt=\"Pic\"></p><p><img src=\"images/bad.svg\" alt=\"Bad\"></p></body></html>",
        ),
        ("html-export/images/pic.png", VALID_PNG),
        ("html-export/images/bad.svg", svg_bytes),
    ]);
    let html_archive_res: Value = app
        .post(format!("/projects/{}/confluence/import-archive", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(html_zip, "confluence-html.zip"))
        .await
        .assert_status(201)
        .json();
    assert_eq!(html_archive_res["drafts"].as_array().unwrap().len(), 1);
    assert_eq!(html_archive_res["drafts"][0]["title"], "HTML Space Page");
    let html_batch_id = html_archive_res["batch"]["id"].as_u64().unwrap();
    app.get(format!(
        "/projects/{}/confluence/imports/{}/assets/html-0-0-pic.png",
        f.project.id, html_batch_id
    ))
    .acting_as(&f.dev)
    .await
    .assert_ok();

    // 4. Reject Confluence entities.xml exceeding MAX_XML_DEPTH = 64 -> 422
    let mut deep_open = String::new();
    let mut deep_close = String::new();
    for _ in 0..70 {
        deep_open.push_str("<nested>");
        deep_close.push_str("</nested>");
    }
    let deep_entities = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><hibernate-generic>{deep_open}<x/>{deep_close}</hibernate-generic>"#
    );
    let deep_zip = build_zip(&[("entities.xml", deep_entities.as_bytes())]);
    app.post(format!("/projects/{}/confluence/import-archive", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(deep_zip, "deep-confluence.zip"))
        .await
        .assert_status(422);

    Ok(())
}
