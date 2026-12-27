use std::io::Write;

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::jobs::ImportDocsJob;
use app::models::{
    Issue, IssueType, OrgRole, Organization, OrganizationMember, Page, PageAsset, PageLog, PageLogEntityType,
    PageVersion, Project, ProjectRole, ProjectRoleAssignment, SubjectType, SystemSetting, User,
};
use laravel::http::client::Attachment;
use laravel::model::{create, update};
use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

const VALID_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

const VALID_JPEG: &[u8] = &[
    0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00,
    0x00, 0xFF, 0xD9,
];

struct Fixture {
    org: Organization,
    owner: User,
    dev: User,
    viewer: User,
    outsider: User,
    stranger: User,
    project: Project,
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

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let dev = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let outsider = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Import Docs Org", Some("import-docs-org")).await?;
    create_organization_with_defaults(&stranger, "Stranger Docs Org", Some("stranger-docs-org")).await?;

    for user in [&dev, &viewer, &outsider] {
        add_member(&org, user).await?;
    }

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DOCS", "name": "Docs Import Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DOCS"))
        .await?
        .expect("project created");
    assign_role(&org, &project, &dev, "Developers").await?;
    assign_role(&org, &project, &viewer, "Viewers").await?;

    Ok(Fixture {
        org,
        owner,
        dev,
        viewer,
        outsider,
        stranger,
        project,
    })
}

async fn make_issue(f: &Fixture, summary: &str) -> laravel::Result<Issue> {
    let task = IssueType::first_where(IssueType::organization_id.eq(f.org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    create_issue(CreateIssueParams {
        project: f.project.clone(),
        reporter: f.owner.clone(),
        issue_type_id: task.id,
        status_id: None,
        priority_id: None,
        summary: summary.to_owned(),
        description_json: None,
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec![],
        component_ids: vec![],
        fix_version_ids: vec![],
        affects_version_ids: vec![],
        automation_depth: 0,
    })
    .await
}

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

fn build_minimal_docx(document_xml: &str, media: &[(&str, &[u8])]) -> Vec<u8> {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;

    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdImg1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/sample.png"/>
  <Relationship Id="rIdLink1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/spec" TargetMode="External"/>
</Relationships>"#;

    let numbering = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
</w:numbering>"#;

    let mut entries: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".to_owned(), content_types.as_bytes().to_vec()),
        ("word/document.xml".to_owned(), document_xml.as_bytes().to_vec()),
        ("word/_rels/document.xml.rels".to_owned(), rels.as_bytes().to_vec()),
        ("word/numbering.xml".to_owned(), numbering.as_bytes().to_vec()),
    ];
    for (name, bytes) in media {
        entries.push((format!("word/media/{name}"), bytes.to_vec()));
    }

    let refs: Vec<(&str, &[u8])> = entries.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    build_zip(&refs, CompressionMethod::Deflated)
}

fn sample_docx_bytes() -> Vec<u8> {
    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
            xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>DOCX Spec Title</w:t></w:r></w:p>
    <w:p>
      <w:r><w:rPr><w:b/></w:rPr><w:t>Bold</w:t></w:r>
      <w:r><w:t> and </w:t></w:r>
      <w:r><w:rPr><w:i/></w:rPr><w:t>Italic</w:t></w:r>
    </w:p>
    <w:p><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Bullet one</w:t></w:r></w:p>
    <w:p><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Bullet two</w:t></w:r></w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Col A</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Col B</w:t></w:r></w:p></w:tc>
      </w:tr>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Val 1</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Val 2</w:t></w:r></w:p></w:p></w:tc>
      </w:tr>
    </w:tbl>
    <w:p><w:r><a:blip r:embed="rIdImg1"/></w:r></w:p>
  </w:body>
</w:document>"#;
    // Fix accidental extra </w:p> above in table cell cleanly:
    let clean_xml = doc_xml.replace("</w:p></w:p>", "</w:p>");
    build_minimal_docx(&clean_xml, &[("sample.png", VALID_PNG)])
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

fn collect_image_srcs(node: &Value, out: &mut Vec<String>) {
    if node.get("type").and_then(Value::as_str) == Some("image")
        && let Some(src) = node.pointer("/attrs/src").and_then(Value::as_str)
    {
        out.push(src.to_owned());
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            collect_image_srcs(child, out);
        }
    }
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
async fn import_md_html_docx_and_multilevel_zip_on_local_and_s3(app: Application) -> laravel::Result<()> {
    let local_disk = storage::fake("local")?;
    let s3_disk = storage::fake("s3")?;
    let f = fixture(&app).await?;
    let issue = make_issue(&f, "Import linked issue").await?;

    // 1. Import .md on Local storage (frontmatter, callout, task list, issue ref)
    let md_bytes = format!(
        "---\ntitle: Imported Runbook\nicon: 📘\n---\n\n# Ignored H1\n\n> [!WARNING]\n> Rotate credentials before deploy.\n\n- [x] Verify #{}\n",
        issue.key
    );
    let md_res: Value = app
        .post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(md_bytes.into_bytes(), "runbook.md"))
        .await
        .assert_status(201)
        .json();
    assert_eq!(md_res["status"], "completed");
    assert_eq!(md_res["created"], 1);
    let md_page_id = md_res["pages"][0]["id"].as_u64().unwrap();
    let md_page = Page::find_or_fail(md_page_id).await?;
    assert_eq!(md_page.title, "Imported Runbook");
    assert_eq!(md_page.icon_emoji.as_deref(), Some("📘"));
    assert!(contains_node_type(&md_page.content_json, "callout"));
    assert!(contains_node_type(&md_page.content_json, "taskList"));
    assert!(contains_node_type(&md_page.content_json, "issueEmbed"));

    // 2. Import .html on Local storage (strips XSS <script> and onerror)
    let html_bytes = br#"<h1>HTML Guide</h1><p>Safe <strong>body</strong></p><script>alert(1)</script><img src="https://example.com/a.png" onerror="alert(2)">"#;
    let html_res: Value = app
        .post(format!("/projects/{}/docs/import", f.project.id))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(html_bytes.to_vec(), "guide.html"))
        .await
        .assert_status(201)
        .json();
    let html_page_id = html_res["pages"][0]["id"].as_u64().unwrap();
    let html_page = Page::find_or_fail(html_page_id).await?;
    assert_eq!(html_page.title, "HTML Guide");
    assert!(!html_page.content_html.contains("<script"));
    assert!(!html_page.content_html.contains("onerror"));

    // 3. Import .docx on Local storage (Heading1, bold/italic, list, table, word/media/sample.png)
    let docx_bytes = sample_docx_bytes();
    let docx_res: Value = app
        .post(format!("/projects/{}/docs/import", f.project.id))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(docx_bytes, "architecture.docx"))
        .await
        .assert_status(201)
        .json();
    assert_eq!(docx_res["assets_stored"], 1);
    let docx_page_id = docx_res["pages"][0]["id"].as_u64().unwrap();
    let docx_page = Page::find_or_fail(docx_page_id).await?;
    assert_eq!(docx_page.title, "DOCX Spec Title");
    assert!(contains_node_type(&docx_page.content_json, "heading"));
    assert!(contains_node_type(&docx_page.content_json, "bulletList"));
    assert!(contains_node_type(&docx_page.content_json, "table"));
    assert!(contains_mark_type(&docx_page.content_json, "bold"));
    assert!(contains_mark_type(&docx_page.content_json, "italic"));
    assert!(contains_node_type(&docx_page.content_json, "image"));

    let docx_asset = PageAsset::first_where(PageAsset::page_id.eq(docx_page_id))
        .await?
        .expect("docx asset persisted");
    assert_eq!(docx_asset.storage_disk, "local");
    local_disk.assert_exists(&docx_asset.storage_path).await;
    app.get(docx_asset.url()).acting_as(&f.viewer).await.assert_ok();

    // 4. Switch active storage driver to S3 and verify preview + sync multi-level .zip
    let mut sys = SystemSetting::current().await?;
    update!(sys { storage_driver: "s3" }).await?;

    let sync_zip = build_zip(
        &[
            (
                "docs-bundle/platform/README.md",
                b"# Platform Home\n\nSee [Sub Guide](./sub/deep.md) and ![Diagram](./diagram.png)\n",
            ),
            ("docs-bundle/platform/diagram.png", VALID_PNG),
            (
                "docs-bundle/platform/sub/index.md",
                b"# Sub Section\n\nBack to [Platform Home](../README.md)\n",
            ),
            (
                "docs-bundle/platform/sub/deep.md",
                b"# Deep Doc\n\nPhoto: ![Photo](../assets/photo.jpg)\n",
            ),
            ("docs-bundle/platform/assets/photo.jpg", VALID_JPEG),
        ],
        CompressionMethod::Deflated,
    );

    // Preview stages on S3
    let preview: Value = app
        .post(format!("/projects/{}/docs/import/preview", f.project.id))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(sync_zip, "sync-bundle.zip"))
        .await
        .assert_ok()
        .json();
    let sync_batch_id = preview["batch_id"].as_u64().unwrap();
    assert_eq!(preview["total_pages"], 3);
    assert_eq!(preview["assets_count"], 2);

    let sync_exec: Value = app
        .post(format!("/projects/{}/docs/import", f.project.id))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "batch_id": sync_batch_id, "conflict_strategy": "create_copy" }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(sync_exec["created"], 3);
    assert_eq!(sync_exec["assets_stored"], 2);

    let sync_assets = PageAsset::query()
        .filter(
            PageAsset::page_id.is_in(
                sync_exec["pages"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p["id"].as_u64().unwrap())
                    .collect::<Vec<_>>(),
            ),
        )
        .get()
        .await?;
    assert_eq!(sync_assets.len(), 2);
    for asset in &sync_assets {
        assert_eq!(asset.storage_disk, "s3");
        s3_disk.assert_exists(&asset.storage_path).await;
        app.get(asset.url()).acting_as(&f.viewer).await.assert_ok();
    }

    // 5. Async 15+ page multi-level .zip (3 directory levels, README/index folding, 10+ PNG/JPEG assets, relative links)
    let queue = queue::fake();

    let mut owned_files: Vec<(String, Vec<u8>)> = vec![
        (
            "handbook/engineering/README.md".to_owned(),
            b"# Engineering\n\nOverview with ![EngLogo](./eng-logo.png) and [Backend](./backend/index.md)\n".to_vec(),
        ),
        ("handbook/engineering/eng-logo.png".to_owned(), VALID_PNG.to_vec()),
        (
            "handbook/engineering/backend/index.md".to_owned(),
            b"# Backend\n\nSee [Runbook](./runbooks/deploy.md) and ![BackendImg](./backend.jpg)\n".to_vec(),
        ),
        (
            "handbook/engineering/backend/backend.jpg".to_owned(),
            VALID_JPEG.to_vec(),
        ),
        (
            "handbook/engineering/backend/runbooks/README.md".to_owned(),
            b"# Runbooks\n\nUp to [Backend](../index.md)\n".to_vec(),
        ),
        (
            "handbook/engineering/backend/runbooks/deploy.md".to_owned(),
            b"# Deploy Runbook\n\n![DeployPic](./deploy.png) and [Rollback](./rollback.md)\n".to_vec(),
        ),
        (
            "handbook/engineering/backend/runbooks/deploy.png".to_owned(),
            VALID_PNG.to_vec(),
        ),
        (
            "handbook/engineering/backend/runbooks/rollback.md".to_owned(),
            b"# Rollback Runbook\n\n![RollbackPic](./rollback.jpg)\n".to_vec(),
        ),
        (
            "handbook/engineering/backend/runbooks/rollback.jpg".to_owned(),
            VALID_JPEG.to_vec(),
        ),
    ];

    // Add 11 more pages + 8 more PNG/JPEG assets across levels to reach 16 pages & 12 assets
    for idx in 1..=8 {
        let img_name = if idx % 2 == 0 {
            format!("asset-{idx}.png")
        } else {
            format!("asset-{idx}.jpg")
        };
        let img_bytes = if idx % 2 == 0 { VALID_PNG } else { VALID_JPEG };
        owned_files.push((
            format!("handbook/engineering/backend/runbooks/leaf-{idx}.md"),
            format!("# Leaf Doc {idx}\n\n![Asset {idx}](./{img_name}) and link to [Deploy Runbook](./deploy.md)\n")
                .into_bytes(),
        ));
        owned_files.push((
            format!("handbook/engineering/backend/runbooks/{img_name}"),
            img_bytes.to_vec(),
        ));
    }
    for idx in 1..=3 {
        owned_files.push((
            format!("handbook/product/spec-{idx}.md"),
            format!("# Product Spec {idx}\n\nCross-link [Engineering](../engineering/README.md)\n").into_bytes(),
        ));
    }
    // Total pages: engineering(1) + backend(1) + runbooks(1) + deploy(1) + rollback(1) + 8 leaf(8) + product folder(1) + 3 specs(3) = 17 pages!
    // Total referenced assets: eng-logo.png, backend.jpg, deploy.png, rollback.jpg, + 8 asset-{1..8} = 12 valid PNG/JPEG assets!

    let zip_refs: Vec<(&str, &[u8])> = owned_files.iter().map(|(k, v)| (k.as_str(), v.as_slice())).collect();
    let large_zip = build_zip(&zip_refs, CompressionMethod::Deflated);

    let accepted: Value = app
        .post(format!("/projects/{}/docs/import", f.project.id))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(large_zip, "handbook-17.zip"))
        .await
        .assert_status(202)
        .json();
    let async_batch_id = accepted["batch_id"].as_u64().unwrap();
    assert_eq!(accepted["status"], "pending");
    assert!(accepted["total_pages"].as_u64().unwrap() >= 15);
    assert_eq!(accepted["channel"], format!("doc-imports.{async_batch_id}"));

    queue.assert_pushed_where::<ImportDocsJob>(|job| job.batch_id == async_batch_id && job.actor_id == f.dev.id);

    // Execute queued ImportDocsJob
    ImportDocsJob {
        batch_id: async_batch_id,
        actor_id: f.dev.id,
    }
    .handle()
    .await?;

    let status_res: Value = app
        .get(format!("/docs/import/{async_batch_id}"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(status_res["status"], "completed");
    assert!(status_res["created_count"].as_i64().unwrap() >= 15);
    assert!(status_res["assets_count"].as_i64().unwrap() >= 10);

    let imported_pages = status_res["summary"]["pages"].as_array().unwrap();
    assert!(imported_pages.len() >= 15);
    let imported_ids: Vec<u64> = imported_pages.iter().map(|p| p["id"].as_u64().unwrap()).collect();

    // Verify 3-level hierarchy & folder folding (Engineering -> Backend -> Runbooks -> Deploy Runbook)
    let db_pages = Page::query().filter(Page::id.is_in(&imported_ids)).get().await?;
    let eng_page = db_pages
        .iter()
        .find(|p| p.title == "Engineering")
        .expect("Engineering folder page");
    let backend_page = db_pages
        .iter()
        .find(|p| p.title == "Backend")
        .expect("Backend folder page");
    let runbooks_page = db_pages
        .iter()
        .find(|p| p.title == "Runbooks")
        .expect("Runbooks folder page");
    let deploy_page = db_pages
        .iter()
        .find(|p| p.title == "Deploy Runbook")
        .expect("Deploy Runbook leaf");
    assert_eq!(backend_page.parent_id, Some(eng_page.id));
    assert_eq!(runbooks_page.parent_id, Some(backend_page.id));
    assert_eq!(deploy_page.parent_id, Some(runbooks_page.id));

    // Verify LexoRank ordering among siblings under Runbooks
    let mut runbook_children: Vec<&Page> = db_pages
        .iter()
        .filter(|p| p.parent_id == Some(runbooks_page.id))
        .collect();
    runbook_children.sort_by_key(|p| p.id);
    for pair in runbook_children.windows(2) {
        assert!(
            pair[0].sort_order < pair[1].sort_order,
            "LexoRank sort_order should strictly increase: {} vs {}",
            pair[0].sort_order,
            pair[1].sort_order
        );
    }

    // Verify all 12 assets stored on S3 and serve HTTP 200
    let batch_assets = PageAsset::query()
        .filter(PageAsset::page_id.is_in(&imported_ids))
        .get()
        .await?;
    assert!(batch_assets.len() >= 10);
    for asset in &batch_assets {
        assert_eq!(asset.storage_disk, "s3");
        s3_disk.assert_exists(&asset.storage_path).await;
        app.get(asset.url()).acting_as(&f.viewer).await.assert_ok();
    }

    // Verify resolved asset URLs & cross-page links inside TipTap JSON return HTTP 200
    let mut img_urls = Vec::new();
    collect_image_srcs(&deploy_page.content_json, &mut img_urls);
    assert_eq!(img_urls.len(), 1);
    assert!(img_urls[0].starts_with(&format!("/docs/{}/assets/", deploy_page.id)));
    app.get(&img_urls[0]).acting_as(&f.viewer).await.assert_ok();

    let mut link_hrefs = Vec::new();
    collect_link_hrefs(&deploy_page.content_json, &mut link_hrefs);
    assert_eq!(link_hrefs.len(), 1);
    assert!(link_hrefs[0].starts_with(&format!("/projects/{}/docs/", f.project.id)));
    app.get(&link_hrefs[0]).acting_as(&f.viewer).await.assert_ok();

    // Verify PageLog backlinks were created for cross-page links
    let backlink_exists = PageLog::query()
        .filter(
            PageLog::page_id.eq(deploy_page.id)
                & PageLog::entity_type.eq(PageLogEntityType::Page)
                & PageLog::target_page_id.is_not_null(),
        )
        .exists()
        .await?;
    assert!(backlink_exists, "cross-page relative link must record PageLog backlink");

    Ok(())
}

#[laravel::test]
async fn import_security_rejections_and_asset_policy(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let _s3 = storage::fake("s3")?;
    let f = fixture(&app).await?;

    // Create a page to test direct PageAsset uploads
    let page_res: Value = app
        .post("/docs")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({ "title": "Asset Guard Page" }))
        .await
        .assert_status(201)
        .json();
    let page_id = page_res["id"].as_u64().unwrap();

    // 1. Direct raw .html / .svg / fake .png PageAsset uploads -> 422, 0 bypasses
    app.post(format!("/docs/{page_id}/assets"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(
                b"<html><body><script>alert(1)</script></body></html>".to_vec(),
                "evil.html",
            )
            .mime("text/html"),
        )
        .await
        .assert_status(422);

    let clean_svg =
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg>"#;
    app.post(format!("/docs/{page_id}/assets"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(clean_svg.to_vec(), "diagram.svg").mime("image/svg+xml"),
        )
        .await
        .assert_status(422);

    app.post(format!("/docs/{page_id}/assets"))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"not-a-real-png-header".to_vec(), "spoof.png").mime("image/png"),
        )
        .await
        .assert_status(422);

    assert_eq!(
        PageAsset::query()
            .filter(PageAsset::page_id.eq(page_id))
            .count()
            .await?,
        0
    );

    // 2. ZIP path traversal (../evil.md and /abs.md) -> 422
    let traversal_zip = build_zip(&[("../evil.md", b"# Evil")], CompressionMethod::Deflated);
    app.post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(traversal_zip, "traversal.zip"))
        .await
        .assert_status(422);

    let abs_zip = build_zip(&[("/abs.md", b"# Abs")], CompressionMethod::Deflated);
    app.post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(abs_zip, "abs.zip"))
        .await
        .assert_status(422);

    // 3. Zip-bomb (compression ratio > 100:1) -> 422
    let highly_compressible = vec![b'A'; 300_000];
    let bomb_zip = build_zip(&[("bomb.md", &highly_compressible)], CompressionMethod::Deflated);
    assert!(
        300_000 / bomb_zip.len().max(1) > 100,
        "test fixture must exceed 100:1 ratio"
    );
    app.post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(bomb_zip, "bomb.zip"))
        .await
        .assert_status(422);

    // 4. XML nesting > 64 in .docx -> 422
    let mut deep_open = String::new();
    let mut deep_close = String::new();
    for _ in 0..70 {
        deep_open.push_str("<w:sdt><w:sdtContent>");
        deep_close.push_str("</w:sdtContent></w:sdt>");
    }
    let deep_docx_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>{deep_open}<w:p><w:r><w:t>Too deep</w:t></w:r></w:p>{deep_close}</w:body>
</w:document>"#
    );
    let deep_docx = build_minimal_docx(&deep_docx_xml, &[]);
    app.post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(deep_docx, "deep.docx"))
        .await
        .assert_status(422);

    // 5. Fake .png and .svg/.html inside .zip are blocked (emits warnings, stores 0 PageAssets)
    let bad_asset_zip = build_zip(
        &[
            (
                "note.md",
                b"# Safe Page\n\n![Fake](./fake.png)\n![Svg](./vector.svg)\n![Html](./active.html)\n",
            ),
            ("fake.png", b"<html><script>alert(1)</script></html>"),
            ("vector.svg", clean_svg),
            ("active.html", b"<script>alert(1)</script>"),
        ],
        CompressionMethod::Deflated,
    );
    let bad_res: Value = app
        .post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(bad_asset_zip, "bad-assets.zip"))
        .await
        .assert_status(201)
        .json();
    assert_eq!(bad_res["assets_stored"], 0);
    let warnings = bad_res["warnings"].as_array().unwrap();
    assert!(!warnings.is_empty());
    assert!(warnings.iter().any(|w| w["code"] == "blocked_asset"));
    let created_id = bad_res["pages"][0]["id"].as_u64().unwrap();
    assert_eq!(
        PageAsset::query()
            .filter(PageAsset::page_id.eq(created_id))
            .count()
            .await?,
        0
    );

    // 6. draw.io files become diagram blocks; missing, unreadable and unused ones are reported
    let xml = r#"<mxfile><diagram name="Net"><mxGraphModel><root/></mxGraphModel></diagram></mxfile>"#;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" content="{}"><script>alert(1)</script></svg>"#,
        xml.replace('"', "&quot;").replace('<', "&lt;")
    );
    let diagrams_zip = build_zip(
        &[
            (
                "net.md",
                b"# Net\n\n![Plan](./img/my%20net.drawio)\n\n![](b.drawio.svg)\n\n![Gone](gone.png)\n\n![Bad](bad.drawio)\n",
            ),
            ("my net.drawio", xml.as_bytes()),
            ("b.drawio.svg", svg.as_bytes()),
            ("bad.drawio", b"nothing here"),
            ("spare.drawio", xml.as_bytes()),
        ],
        CompressionMethod::Deflated,
    );
    let res: Value = app
        .post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(diagrams_zip, "net.zip"))
        .await
        .assert_status(201)
        .json();
    assert_eq!(res["assets_stored"], 0);
    let codes: Vec<(&str, &str)> = res["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| (w["code"].as_str().unwrap(), w["path"].as_str().unwrap()))
        .collect();
    for expected in [
        ("missing_asset", "gone.png"),
        ("unreadable_diagram", "bad.drawio"),
        ("unused_diagram", "spare.drawio"),
    ] {
        assert!(codes.contains(&expected), "{codes:?}");
    }
    assert_eq!(codes.len(), 3, "{codes:?}");
    let page = Page::find_or_fail(res["pages"][0]["id"].as_u64().unwrap()).await?;
    let diagrams: Vec<&Value> = page.content_json["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["type"] == "drawioBlock")
        .collect();
    assert_eq!(diagrams.len(), 2);
    assert_eq!(diagrams[0]["attrs"], json!({ "title": "Plan", "xml": xml }));
    assert_eq!(diagrams[1]["attrs"], json!({ "title": "b", "xml": xml }));

    let solo: Value = app
        .post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(xml.as_bytes().to_vec(), "Topology.drawio"),
        )
        .await
        .assert_status(201)
        .json();
    assert_eq!(solo["pages"][0]["title"], "Topology");

    // 7. SSRF mirror URLs (metadata IP and loopback) -> 422 when mirror_remote_images = true
    for ssrf_url in ["http://169.254.169.254/latest/meta-data", "http://127.0.0.1/secret.png"] {
        let md = format!("# Remote\n\n![Probe]({ssrf_url})\n");
        app.post("/docs/import")
            .acting_as(&f.dev)
            .header("accept", "application/json")
            .form([("mirror_remote_images", "true")])
            .attach("file", Attachment::from_data(md.into_bytes(), "ssrf.md"))
            .await
            .assert_status(422);
    }

    Ok(())
}

#[laravel::test]
async fn import_authorization_and_conflict_strategies(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = fixture(&app).await?;

    // 1. Unauthorized users cannot import into a project
    let md = b"# Unauthorized\n\nBody\n".to_vec();
    app.post(format!("/projects/{}/docs/import", f.project.id))
        .acting_as(&f.outsider)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(md.clone(), "unauth.md"))
        .await
        .assert_status(404);

    app.post(format!("/projects/{}/docs/import", f.project.id))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(md.clone(), "viewer.md"))
        .await
        .assert_status(403);

    // 2. Overwrite targeting a Private page owned by another user -> 404/403 without leaking or mutating
    let priv_page: Value = app
        .post("/docs")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "title": "Confidential Strategy",
            "access": "private",
            "content_markdown": "Original confidential content"
        }))
        .await
        .assert_status(201)
        .json();
    let priv_id = priv_page["id"].as_u64().unwrap();

    let overwrite_priv = b"# Confidential Strategy\n\nAttempted hijack\n".to_vec();
    let status = app
        .post("/docs/import")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .form([("conflict_strategy", "overwrite")])
        .attach(
            "file",
            Attachment::from_data(overwrite_priv, "Confidential Strategy.md"),
        )
        .await
        .status();
    assert!(
        status == 403 || status == 404,
        "expected 403 or 404 when overwriting another user's private page, got {status}"
    );
    let unchanged = Page::find_or_fail(priv_id).await?;
    assert_eq!(unchanged.content_version, 1);
    assert!(
        unchanged
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("Original confidential content")
    );

    // 3. Stranger cannot inspect another org's import batch
    let preview: Value = app
        .post("/docs/import/preview")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .attach(
            "file",
            Attachment::from_data(b"# Public Note\n\nHi\n".to_vec(), "note.md"),
        )
        .await
        .assert_ok()
        .json();
    let batch_id = preview["batch_id"].as_u64().unwrap();
    app.get(format!("/docs/import/{batch_id}"))
        .acting_as(&f.stranger)
        .header("accept", "application/json")
        .await
        .assert_status(404);
    app.get(format!("/docs/import/{batch_id}"))
        .acting_as(&f.viewer)
        .header("accept", "application/json")
        .await
        .assert_status(403);

    // 4. Conflict strategies: skip, create_copy, overwrite (on owned/editable public page)
    let orig: Value = app
        .post("/docs")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "title": "Architecture",
            "access": "public",
            "content_markdown": "Version one"
        }))
        .await
        .assert_status(201)
        .json();
    let orig_id = orig["id"].as_u64().unwrap();

    // skip
    let skip_res: Value = app
        .post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .form([("conflict_strategy", "skip")])
        .attach(
            "file",
            Attachment::from_data(b"# Architecture\n\nSkipped update\n".to_vec(), "Architecture.md"),
        )
        .await
        .assert_status(201)
        .json();
    assert_eq!(skip_res["skipped"], 1);
    assert_eq!(skip_res["created"], 0);
    let after_skip = Page::find_or_fail(orig_id).await?;
    assert!(
        after_skip
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("Version one")
    );

    // create_copy
    let copy_res: Value = app
        .post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .form([("conflict_strategy", "create_copy")])
        .attach(
            "file",
            Attachment::from_data(b"# Architecture\n\nCopied page\n".to_vec(), "Architecture.md"),
        )
        .await
        .assert_status(201)
        .json();
    assert_eq!(copy_res["created"], 1);
    let copy_id = copy_res["pages"][0]["id"].as_u64().unwrap();
    assert_ne!(copy_id, orig_id);
    assert_eq!(copy_res["pages"][0]["title"], "Architecture (2)");

    // overwrite (authorized)
    let overwrite_res: Value = app
        .post("/docs/import")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .form([("conflict_strategy", "overwrite")])
        .attach(
            "file",
            Attachment::from_data(b"# Architecture\n\nOverwritten body\n".to_vec(), "Architecture.md"),
        )
        .await
        .assert_status(201)
        .json();
    assert_eq!(overwrite_res["updated"], 1);
    let after_overwrite = Page::find_or_fail(orig_id).await?;
    assert_eq!(after_overwrite.content_version, 2);
    assert!(
        after_overwrite
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("Overwritten body")
    );
    assert!(
        PageVersion::query()
            .filter(PageVersion::page_id.eq(orig_id))
            .count()
            .await?
            >= 1
    );

    Ok(())
}

#[laravel::test]
async fn private_sibling_pages_are_never_leaked_in_preview_skip_create_copy_or_overwrite(
    app: Application,
) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = fixture(&app).await?;

    // User A (f.dev) creates Private "Secret Roadmap" in Workspace and in Project.
    let ws_priv: Value = app
        .post("/docs")
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "title": "Secret Roadmap",
            "access": "private",
            "content_markdown": "User A Private Workspace Body"
        }))
        .await
        .assert_status(201)
        .json();
    let ws_priv_id = ws_priv["id"].as_u64().unwrap();

    let proj_priv: Value = app
        .post(format!("/projects/{}/docs", f.project.id))
        .acting_as(&f.dev)
        .header("accept", "application/json")
        .json(json!({
            "title": "Secret Roadmap",
            "access": "private",
            "content_markdown": "User A Private Project Body"
        }))
        .await
        .assert_status(201)
        .json();
    let proj_priv_id = proj_priv["id"].as_u64().unwrap();

    let md_bytes = b"# Secret Roadmap\n\nUser B imported body\n".to_vec();

    // 1. User B (f.owner) previews Workspace import -> conflict must be "none" and existing_page_id null
    let ws_preview: Value = app
        .post("/docs/import/preview")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(md_bytes.clone(), "Secret Roadmap.md"))
        .await
        .assert_ok()
        .json();
    assert_eq!(ws_preview["tree"][0]["conflict"], "none");
    assert!(ws_preview["tree"][0]["existing_page_id"].is_null());

    // 2. User B attempts overwrite in Workspace -> 404 without mutating or leaking User A's Private page
    let overwrite_resp = app
        .post("/docs/import")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .form([("conflict_strategy", "overwrite")])
        .attach("file", Attachment::from_data(md_bytes.clone(), "Secret Roadmap.md"))
        .await;
    overwrite_resp.assert_status(404);
    assert!(!overwrite_resp.text().contains(&ws_priv_id.to_string()));
    let ws_priv_after_ow = Page::find_or_fail(ws_priv_id).await?;
    assert_eq!(ws_priv_after_ow.content_version, 1);
    assert!(
        ws_priv_after_ow
            .content_stripped
            .as_deref()
            .unwrap_or("")
            .contains("User A Private Workspace Body")
    );

    // 3. User B imports with "skip" in Workspace -> creates User B's page cleanly as "Secret Roadmap"
    let skip_res: Value = app
        .post("/docs/import")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .form([("conflict_strategy", "skip")])
        .attach("file", Attachment::from_data(md_bytes.clone(), "Secret Roadmap.md"))
        .await
        .assert_status(201)
        .json();
    assert_eq!(skip_res["created"], 1);
    assert_eq!(skip_res["skipped"], 0);
    assert_eq!(skip_res["pages"].as_array().unwrap().len(), 1);
    let user_b_ws_id = skip_res["pages"][0]["id"].as_u64().unwrap();
    assert_ne!(user_b_ws_id, ws_priv_id);
    assert_eq!(skip_res["pages"][0]["title"], "Secret Roadmap");
    assert!(
        !PageLog::query()
            .filter(PageLog::page_id.eq(user_b_ws_id) & PageLog::target_page_id.eq(ws_priv_id))
            .exists()
            .await?
    );

    // 4. User B previews Project import -> conflict must be "none" and existing_page_id null
    let proj_preview: Value = app
        .post(format!("/projects/{}/docs/import/preview", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(md_bytes.clone(), "Secret Roadmap.md"))
        .await
        .assert_ok()
        .json();
    assert_eq!(proj_preview["tree"][0]["conflict"], "none");
    assert!(proj_preview["tree"][0]["existing_page_id"].is_null());

    // 5. User B imports with "create_copy" in Project -> creates cleanly as "Secret Roadmap" (no " (2)" suffix)
    let copy_res: Value = app
        .post(format!("/projects/{}/docs/import", f.project.id))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .form([("conflict_strategy", "create_copy")])
        .attach("file", Attachment::from_data(md_bytes, "Secret Roadmap.md"))
        .await
        .assert_status(201)
        .json();
    assert_eq!(copy_res["created"], 1);
    assert_eq!(copy_res["skipped"], 0);
    assert_eq!(copy_res["pages"].as_array().unwrap().len(), 1);
    let user_b_proj_id = copy_res["pages"][0]["id"].as_u64().unwrap();
    assert_ne!(user_b_proj_id, proj_priv_id);
    assert_eq!(copy_res["pages"][0]["title"], "Secret Roadmap");
    assert!(
        !PageLog::query()
            .filter(PageLog::page_id.eq(user_b_proj_id) & PageLog::target_page_id.eq(proj_priv_id))
            .exists()
            .await?
    );

    Ok(())
}
