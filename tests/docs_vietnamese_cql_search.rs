#![recursion_limit = "256"]

use std::io::Write;

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::jobs::ExtractPageAssetTextJob;
use app::models::{
    AssetExtractionStatus, OrgRole, Organization, OrganizationMember, PageAssetSearchText, PageLabel,
    PageLabelAssignment, PersonalApiToken, User,
};
use app::services::page_search::PageSearchService;
use laravel::db::Json as DbJson;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, Stream, dictionary};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zip::CompressionMethod;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

struct Fixture {
    org: Organization,
    owner: User,
    author: User,
    reader: User,
    author_token: String,
    reader_token: String,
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
    let author = User::factory().create().await?;
    let reader = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "VN Search Org", Some("vn-search-org")).await?;
    for user in [&author, &reader] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: user.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }
    let author_token = create_api_token(&author, "author-tok").await?;
    let reader_token = create_api_token(&reader, "reader-tok").await?;

    Ok(Fixture {
        org,
        owner,
        author,
        reader,
        author_token,
        reader_token,
    })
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

fn build_minimal_pdf(text: &str) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
        },
    });
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 12.into()]),
            Operation::new("Td", vec![50.into(), 700.into()]),
            Operation::new("Tj", vec![Object::string_literal(text)]),
            Operation::new("ET", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => pages_id,
        "Contents" => content_id,
        "Resources" => resources_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![page_id.into()],
            "Count" => 1,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);

    let mut buf = Vec::new();
    doc.save_to(&mut buf).unwrap();
    buf
}

fn build_minimal_docx(paragraph_text: &str) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("[Content_Types].xml", opts).unwrap();
        zip.write_all(b"<Types/>").unwrap();
        zip.start_file("word/document.xml", opts).unwrap();
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>{paragraph_text}</w:t></w:r></w:p>
  </w:body>
</w:document>"#
        );
        zip.write_all(xml.as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    cursor.into_inner()
}

#[laravel::test]
async fn vietnamese_fts_unaccent_ranking_title_over_body_over_comment(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;

    let title_page_id = create_page(
        &app,
        &f.author,
        json!({
            "title": "Kiến trúc hệ thống",
            "content_markdown": "Tổng quan các thành phần cốt lõi."
        }),
    )
    .await;

    let body_page_id = create_page(
        &app,
        &f.author,
        json!({
            "title": "Tài liệu vận hành",
            "content_markdown": "Hướng dẫn triển khai kiến trúc hệ thống phân tán và cân bằng tải."
        }),
    )
    .await;

    let comment_page_id = create_page(
        &app,
        &f.author,
        json!({
            "title": "Biên bản họp tuần",
            "content_markdown": "Chốt kế hoạch phát hành tháng 12."
        }),
    )
    .await;
    app.post(format!("/docs/{comment_page_id}/comments"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .json(json!({ "body_text": "Cần rà soát lại kiến trúc hệ thống trước khi golive." }))
        .await
        .assert_status(201);

    // Unaccented query matches accented Vietnamese across title, body, and comment, ranked title > body > comment
    let hits = PageSearchService::search(&f.reader, f.org.id, "kien truc he thong", 10, false).await?;
    let hit_ids: Vec<u64> = hits.iter().map(|h| h.id).collect();
    assert_eq!(hit_ids, vec![title_page_id, body_page_id, comment_page_id]);
    assert_eq!(hits[0].match_source, "title");
    assert_eq!(hits[1].match_source, "body");
    assert_eq!(hits[2].match_source, "comment");
    assert!(hits[1].snippet.as_deref().unwrap_or("").contains("kiến trúc hệ thống"));

    let http_res: Value = app
        .get("/docs/page-search?q=kien+truc+he+thong")
        .acting_as(&f.reader)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let http_ids: Vec<u64> = http_res["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect();
    assert_eq!(http_ids, vec![title_page_id, body_page_id, comment_page_id]);

    Ok(())
}

#[laravel::test]
async fn attachment_text_extraction_pdf_docx_md_txt_and_permission_filtering(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = fixture().await?;

    let pdf_page_id = create_page(&app, &f.author, json!({ "title": "PDF Compliance Page" })).await;
    let docx_page_id = create_page(&app, &f.author, json!({ "title": "DOCX Compliance Page" })).await;
    let md_page_id = create_page(&app, &f.author, json!({ "title": "Markdown Compliance Page" })).await;
    let txt_page_id = create_page(&app, &f.author, json!({ "title": "Text Compliance Page" })).await;
    let secret_page_id = create_page(
        &app,
        &f.owner,
        json!({ "title": "Restricted ISO Audit", "access": "private" }),
    )
    .await;

    let pdf_bytes = build_minimal_pdf("Chung chi ISO 27001 Enterprise");
    let docx_bytes = build_minimal_docx("Tài liệu đạt Chứng chỉ ISO 27001 toàn cầu");
    let md_bytes = "# Compliance\n\nĐạt Chứng chỉ ISO 27001 năm 2026.\n"
        .as_bytes()
        .to_vec();
    let txt_bytes = "Hồ sơ Chứng chỉ ISO 27001 bản gốc.\n".as_bytes().to_vec();

    let uploads = [
        (pdf_page_id, &f.author, pdf_bytes, "iso-policy.pdf", "application/pdf"),
        (
            docx_page_id,
            &f.author,
            docx_bytes,
            "iso-guide.docx",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ),
        (md_page_id, &f.author, md_bytes, "iso-notes.md", "text/markdown"),
        (txt_page_id, &f.author, txt_bytes.clone(), "iso-plain.txt", "text/plain"),
        (secret_page_id, &f.owner, txt_bytes, "secret-iso.txt", "text/plain"),
    ];

    for (page_id, uploader, bytes, filename, mime) in uploads {
        let asset_res: Value = app
            .post(format!("/docs/{page_id}/assets"))
            .acting_as(uploader)
            .header("accept", "application/json")
            .attach("file", Attachment::from_data(bytes, filename).mime(mime))
            .await
            .assert_status(201)
            .json();
        let asset_id = asset_res["id"].as_u64().unwrap();

        ExtractPageAssetTextJob {
            page_asset_id: asset_id,
        }
        .handle()
        .await?;

        let extracted = PageAssetSearchText::first_where(PageAssetSearchText::page_asset_id.eq(asset_id))
            .await?
            .expect("extracted row stored");
        assert_eq!(extracted.extraction_status, AssetExtractionStatus::Completed);
        assert!(extracted.extracted_text.contains("ISO 27001"));
    }

    // Authorized reader finds all 4 public attachment pages with attachment snippets, NEVER secret_page
    let reader_hits = PageSearchService::search(&f.reader, f.org.id, "Chung chi ISO 27001", 20, false).await?;
    let reader_ids: Vec<u64> = reader_hits.iter().map(|h| h.id).collect();
    for expected in [pdf_page_id, docx_page_id, md_page_id, txt_page_id] {
        assert!(reader_ids.contains(&expected), "missing attachment page {expected}");
    }
    assert!(!reader_ids.contains(&secret_page_id), "private attachment page leaked");
    assert!(
        reader_hits
            .iter()
            .all(|h| h.match_source == "attachment" && h.snippet.as_deref().unwrap_or("").contains("[Attachment:"))
    );

    // Accented query matches DOCX/MD/TXT and excludes secret_page for reader
    let accented_res: Value = app
        .get("/docs/page-search?q=Ch%E1%BB%A9ng%20ch%E1%BB%89%20ISO%2027001")
        .acting_as(&f.reader)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let accented_ids: Vec<u64> = accented_res["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect();
    assert!(accented_ids.contains(&docx_page_id));
    assert!(accented_ids.contains(&md_page_id));
    assert!(accented_ids.contains(&txt_page_id));
    assert!(!accented_ids.contains(&secret_page_id));

    // Owner sees secret_page too
    let owner_hits = PageSearchService::search(&f.owner, f.org.id, "Chứng chỉ ISO 27001", 20, false).await?;
    assert!(owner_hits.iter().any(|h| h.id == secret_page_id));

    Ok(())
}

#[laravel::test]
async fn compound_cql_queries_respect_visibility_and_reject_invalid_syntax(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;

    // Create ENG and HR spaces
    for (key, name) in [("ENG", "Engineering"), ("HR", "Human Resources")] {
        app.post("/docs/spaces")
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({ "key": key, "name": name, "kind": "workspace" }))
            .await
            .assert_status(201);
        app.put(format!("/docs/spaces/{key}/permissions"))
            .acting_as(&f.owner)
            .header("accept", "application/json")
            .json(json!({
                "grants": [
                    { "subject_type": "org_members", "subject_id": 0, "permission": "view_space" },
                    { "subject_type": "org_members", "subject_id": 0, "permission": "create_edit_pages" }
                ]
            }))
            .await
            .assert_ok();
    }

    let rfc_label = create!(PageLabel {
        organization_id: f.org.id,
        name: "rfc",
        color: "#0C66E4",
    })
    .await?;
    let sec_label = create!(PageLabel {
        organization_id: f.org.id,
        name: "security",
        color: "#D93F0B",
    })
    .await?;

    let eng_root_id = create_page(&app, &f.author, json!({ "space_key": "ENG", "title": "ENG Root" })).await;

    let matching_child_id = create_page(
        &app,
        &f.author,
        json!({
            "space_key": "ENG",
            "parent_id": eng_root_id,
            "title": "RFC-101 Kiến trúc zero-trust",
            "content_markdown": "Thiết kế kiến trúc bảo mật nhiều lớp."
        }),
    )
    .await;

    // Private sibling under eng_root owned by owner (should be hidden from author & reader)
    let private_sibling_id = create_page(
        &app,
        &f.owner,
        json!({
            "space_key": "ENG",
            "parent_id": eng_root_id,
            "title": "Secret Kiến trúc nội bộ",
            "access": "private",
            "content_markdown": "Kiến trúc tuyệt mật."
        }),
    )
    .await;

    // Page in HR space with matching label & text (excluded by space = ENG)
    let hr_page_id = create_page(
        &app,
        &f.author,
        json!({
            "space_key": "HR",
            "title": "HR Kiến trúc nhân sự",
            "content_markdown": "Kiến trúc tổ chức."
        }),
    )
    .await;

    for (pid, lid) in [
        (matching_child_id, rfc_label.id),
        (private_sibling_id, sec_label.id),
        (hr_page_id, rfc_label.id),
    ] {
        create!(PageLabelAssignment {
            organization_id: f.org.id,
            page_id: pid,
            page_label_id: lid,
            created_at: laravel::now(),
        })
        .await?;
    }

    // Compound CQL query via Web & API v1
    let cql = format!(
        "space = ENG AND label IN (\"rfc\", \"security\") AND creator = @me AND updated >= -30d AND ancestor = {eng_root_id} AND text ~ \"kiến trúc\""
    );
    let encoded: String = url::form_urlencoded::byte_serialize(cql.as_bytes()).collect();

    let web_cql: Value = app
        .get(format!("/docs/page-search?cql={encoded}"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let web_ids: Vec<u64> = web_cql["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect();
    assert_eq!(web_ids, vec![matching_child_id]);

    let api_cql: Value = app
        .get(format!("/api/v1/docs/search?cql={encoded}"))
        .token(&f.author_token)
        .await
        .assert_ok()
        .json();
    let api_ids: Vec<u64> = api_cql["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect();
    assert_eq!(api_ids, vec![matching_child_id]);

    // Reader searching without creator=@me still NEVER sees private_sibling_id
    let reader_cql = format!("space = ENG AND ancestor = {eng_root_id} AND text ~ \"kiến trúc\"");
    let reader_encoded: String = url::form_urlencoded::byte_serialize(reader_cql.as_bytes()).collect();
    let reader_hits: Value = app
        .get(format!("/api/v1/docs/search?cql={reader_encoded}"))
        .token(&f.reader_token)
        .await
        .assert_ok()
        .json();
    let reader_ids: Vec<u64> = reader_hits["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect();
    assert_eq!(reader_ids, vec![matching_child_id]);

    // Invalid CQL syntax / unknown field / disallowed ORDER BY -> 422 with cql_error
    for bad_cql in [
        "bogus_field = 123",
        "space = ENG AND",
        "space = ENG ORDER BY password_hash",
    ] {
        let enc: String = url::form_urlencoded::byte_serialize(bad_cql.as_bytes()).collect();
        let err_res: Value = app
            .get(format!("/docs/page-search?cql={enc}"))
            .acting_as(&f.author)
            .header("accept", "application/json")
            .await
            .assert_status(422)
            .json();
        assert!(err_res["cql_error"]["message"].is_string());
    }

    // Labels directory returns permission-safe counts (sec_label has 0 visible pages for reader, 1 for owner)
    let labels_reader: Value = app
        .get("/docs/labels")
        .acting_as(&f.reader)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let sec_entry_reader = labels_reader["labels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == "security")
        .unwrap();
    assert_eq!(sec_entry_reader["page_count"], 0);

    let labels_owner: Value = app
        .get("/docs/labels")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let sec_entry_owner = labels_owner["labels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == "security")
        .unwrap();
    assert_eq!(sec_entry_owner["page_count"], 1);

    Ok(())
}

#[laravel::test]
async fn cql_utf8_invalid_query_and_not_null_trap_and_space_import(app: Application) -> laravel::Result<()> {
    let _local = storage::fake("local")?;
    let f = fixture().await?;

    app.post("/docs/spaces")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({ "key": "ENG", "name": "Engineering", "kind": "workspace" }))
        .await
        .assert_status(201);
    app.put("/docs/spaces/ENG/permissions")
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "grants": [
                { "subject_type": "org_members", "subject_id": 0, "permission": "view_space" },
                { "subject_type": "org_members", "subject_id": 0, "permission": "create_edit_pages" }
            ]
        }))
        .await
        .assert_ok();

    let root_id = create_page(&app, &f.author, json!({ "space_key": "ENG", "title": "Root Page" })).await;
    let child_id = create_page(
        &app,
        &f.author,
        json!({ "space_key": "ENG", "parent_id": root_id, "title": "Child Under Root" }),
    )
    .await;

    // 1. UTF-8 multi-byte character inside relative date (`-30đ`) returns 422 instead of panicking
    let bad_utf8_cql: String = url::form_urlencoded::byte_serialize("updated >= -30đ".as_bytes()).collect();
    let err_res: Value = app
        .get(format!("/docs/page-search?cql={bad_utf8_cql}"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_status(422)
        .json();
    assert!(err_res["cql_error"]["message"].is_string());

    // 2. NOT (parent = {root_id}) matches root pages with parent_id IS NULL (SQL 3-valued NULL trap)
    let not_cql = format!("space = ENG AND NOT (parent = {root_id})");
    let not_encoded: String = url::form_urlencoded::byte_serialize(not_cql.as_bytes()).collect();
    let not_res: Value = app
        .get(format!("/docs/page-search?cql={not_encoded}"))
        .acting_as(&f.author)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    let not_ids: Vec<u64> = not_res["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_u64().unwrap())
        .collect();
    assert!(
        not_ids.contains(&root_id),
        "NOT (parent = X) must include parent_id IS NULL"
    );
    assert!(!not_ids.contains(&child_id));

    // 3. Non-default space Docs import: POST /docs/import with space_key=ENG places page in ENG
    let import_res: Value = app
        .post("/docs/import")
        .acting_as(&f.author)
        .header("accept", "application/json")
        .form([("space_key", "ENG")])
        .attach(
            "file",
            Attachment::from_data(b"# Imported Into ENG\n\nSpace scoped content.\n".to_vec(), "eng.md"),
        )
        .await
        .assert_status(201)
        .json();
    let imported_id = import_res["pages"][0]["id"].as_u64().unwrap();
    let eng_space = app::models::PageSpace::first_where(
        app::models::PageSpace::organization_id.eq(f.org.id) & app::models::PageSpace::key.eq("ENG"),
    )
    .await?
    .unwrap();
    let imported_page = app::models::Page::find_or_fail(imported_id).await?;
    assert_eq!(imported_page.space_id, Some(eng_space.id));

    Ok(())
}
