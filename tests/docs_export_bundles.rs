use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    OrgRole, Organization, OrganizationMember, Page, PageAccess, Project, ProjectRole, ProjectRoleAssignment,
    SubjectType, User,
};
use app::services::docs_archive_export::{self, ArchiveFormat};
use app::services::docs_export::{self, PdfLayoutBox, PdfSection};
use app::services::docs_macros::{
    ContentByLabelEntry, ExcerptResolution, InlineTaskReportEntry, MacroRenderContext, PagePropertiesReportEntry,
};
use app::services::docx_export;
use laravel::http::client::Attachment;
use laravel::model::create;
use laravel::testing::prelude::*;
use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::{Value, json};
use zip::ZipArchive;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn png_chunk(tag: &[u8; 4], data: &[u8], out: &mut Vec<u8>) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut crc_buf = Vec::with_capacity(4 + data.len());
    crc_buf.extend_from_slice(tag);
    crc_buf.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_buf).to_be_bytes());
}

fn make_test_png() -> Vec<u8> {
    let mut out = Vec::from(&b"\x89PNG\r\n\x1a\n"[..]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.extend_from_slice(&1u32.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    png_chunk(b"IHDR", &ihdr, &mut out);

    // Zlib-wrapped stored deflate block for 1x1 RGBA pixel (filter=0, R=255, G=0, B=0, A=255)
    let idat = [
        0x78, 0x01, 0x01, 0x05, 0x00, 0xFA, 0xFF, 0x00, 0xFF, 0x00, 0x00, 0xFF, 0x05, 0x01, 0x01, 0xFF,
    ];
    png_chunk(b"IDAT", &idat, &mut out);
    png_chunk(b"IEND", &[], &mut out);
    out
}

fn assert_layout_boxes_valid(boxes: &[PdfLayoutBox]) {
    assert!(!boxes.is_empty(), "expected at least one PDF layout box");
    let mut by_page: HashMap<usize, Vec<&PdfLayoutBox>> = HashMap::new();
    for b in boxes {
        assert!(b.width > 0.0 && b.height > 0.0, "box has non-positive size: {b:?}");
        if b.kind != "header" && b.kind != "footer" {
            assert!(
                b.x >= 52.0 - 0.05 && b.x + b.width <= 595.0 - 52.0 + 0.05,
                "horizontal margin overflow: {b:?}"
            );
            assert!(
                b.y >= 56.0 - 0.05 && b.y + b.height <= 786.0 + 0.05,
                "vertical margin overflow: {b:?}"
            );
        }
        by_page.entry(b.page).or_default().push(b);
    }

    for (page, page_boxes) in by_page {
        for i in 0..page_boxes.len() {
            for j in (i + 1)..page_boxes.len() {
                let a = page_boxes[i];
                let b = page_boxes[j];
                let eps = 0.05;
                let x_overlap = a.x < b.x + b.width - eps && a.x + a.width - eps > b.x;
                let y_overlap = a.y < b.y + b.height - eps && a.y + a.height - eps > b.y;
                assert!(
                    !(x_overlap && y_overlap),
                    "overlapping layout boxes on page {page}: {a:?} vs {b:?}"
                );
            }
        }
    }
}

fn sample_rich_doc(image_src: &str) -> Value {
    json!({
        "type": "doc",
        "content": [
            { "type": "tocBlock" },
            { "type": "heading", "attrs": { "level": 1 }, "content": [{ "type": "text", "text": "Tổng quan Kiến trúc Hệ thống" }] },
            { "type": "paragraph", "content": [
                { "type": "text", "text": "Tài liệu tiếng Việt với đầy đủ dấu: ă â đ ê ô ơ ư. " },
                { "type": "text", "text": "Chữ đậm", "marks": [{ "type": "bold" }] },
                { "type": "text", "text": ", " },
                { "type": "text", "text": "chữ nghiêng", "marks": [{ "type": "italic" }] },
                { "type": "text", "text": ", " },
                { "type": "text", "text": "gạch chân", "marks": [{ "type": "underline" }] },
                { "type": "text", "text": ", " },
                { "type": "text", "text": "mã nguồn", "marks": [{ "type": "code" }] },
                { "type": "text", "text": ", H" },
                { "type": "text", "text": "2", "marks": [{ "type": "subscript" }] },
                { "type": "text", "text": "O và x" },
                { "type": "text", "text": "2", "marks": [{ "type": "superscript" }] },
                { "type": "text", "text": " và " },
                { "type": "text", "text": "Liên kết đặc tả", "marks": [{ "type": "link", "attrs": { "href": "https://example.com/spec" } }] },
                { "type": "text", "text": " " },
                { "type": "statusBadge", "attrs": { "label": "Đang triển khai", "color": "blue" } },
                { "type": "text", "text": " " },
                { "type": "dateInline", "attrs": { "date": "2026-12-20" } },
                { "type": "text", "text": " " },
                { "type": "mathInline", "attrs": { "latex": "E=mc^2" } },
                { "type": "footnoteReference", "attrs": { "id": "fn1" } }
            ]},
            { "type": "callout", "attrs": { "tone": "warning", "icon": "⚠️" }, "content": [
                { "type": "paragraph", "content": [{ "type": "text", "text": "Cảnh báo quan trọng: kiểm tra quyền truy cập trước khi xuất dữ liệu." }] }
            ]},
            { "type": "table", "content": [
                { "type": "tableRow", "content": [
                    { "type": "tableHeader", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Hạng mục" }] }] },
                    { "type": "tableHeader", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Người phụ trách" }] }] },
                    { "type": "tableHeader", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Trạng thái" }] }] },
                    { "type": "tableHeader", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Ghi chú chi tiết" }] }] }
                ]},
                { "type": "tableRow", "content": [
                    { "type": "tableCell", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Xuất PDF Unicode" }] }] },
                    { "type": "tableCell", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Nguyễn Văn A" }] }] },
                    { "type": "tableCell", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Hoàn tất" }] }] },
                    { "type": "tableCell", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Hỗ trợ đầy đủ bảng biểu và xuống dòng trong ô." }] }] }
                ]}
            ]},
            { "type": "codeBlock", "attrs": { "language": "rust", "filename": "src/main.rs" }, "content": [
                { "type": "text", "text": "fn main() {\n    println!(\"Xin chào Việt Nam\");\n}" }
            ]},
            { "type": "mermaidBlock", "attrs": { "code": "graph TD;\n  Client-->API;\n  API-->Database;", "view_mode": "preview" } },
            { "type": "mathBlock", "attrs": { "latex": "\\sum_{i=1}^n x_i" } },
            { "type": "layoutColumns", "attrs": { "columns": 2 }, "content": [
                { "type": "layoutColumn", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Cột trái: kiến trúc lõi." }] }] },
                { "type": "layoutColumn", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Cột phải: kiểm thử tự động." }] }] }
            ]},
            { "type": "tabsBlock", "attrs": { "active_tab": 0 }, "content": [
                { "type": "tabPanel", "attrs": { "title": "Rust", "language": "rust" }, "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "cargo test" }] }] },
                { "type": "tabPanel", "attrs": { "title": "TypeScript", "language": "ts" }, "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "npx vp check" }] }] }
            ]},
            { "type": "image", "attrs": { "src": image_src, "alt": "Sơ đồ minh họa" } },
            { "type": "bulletList", "content": [{ "type": "listItem", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Mục danh sách một" }] }] }] },
            { "type": "orderedList", "attrs": { "start": 1 }, "content": [{ "type": "listItem", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Bước thứ nhất" }] }] }] },
            { "type": "taskList", "content": [
                { "type": "taskItem", "attrs": { "checked": true }, "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Đã kiểm tra PDF" }] }] },
                { "type": "taskItem", "attrs": { "checked": false }, "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Chưa ký phát hành" }] }] }
            ]},
            { "type": "excerptInclude", "attrs": { "page_id": 100, "excerpt_name": "intro", "show_panel": true } },
            { "type": "excerptInclude", "attrs": { "page_id": 999, "excerpt_name": "secret", "show_panel": true } },
            { "type": "contentByLabel", "attrs": { "labels": ["spec"], "scope": "space", "limit": 10, "show_excerpt": true } },
            { "type": "pagePropertiesReport", "attrs": { "labels": ["spec"], "columns": ["owner", "summary"], "limit": 10 } },
            { "type": "inlineTasksReport", "attrs": { "scope": "space", "status": "all", "limit": 20 } },
            { "type": "footnoteDefinition", "attrs": { "id": "fn1" }, "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Chú thích cuối trang." }] }] }
        ]
    })
}

fn sample_macros(doc: &Value) -> MacroRenderContext {
    let mut macros = MacroRenderContext::default();
    macros.excerpts.insert(
        MacroRenderContext::excerpt_key(100, Some("intro")),
        ExcerptResolution {
            restricted: false,
            page_id: 100,
            page_title: Some("Trang nguồn".to_owned()),
            page_url: Some("/docs/100".to_owned()),
            excerpt_name: Some("intro".to_owned()),
            content_doc: Some(json!({
                "type": "doc",
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Đoạn trích dẫn được phép xem." }] }]
            })),
        },
    );
    macros.excerpts.insert(
        MacroRenderContext::excerpt_key(999, Some("secret")),
        ExcerptResolution {
            restricted: true,
            page_id: 999,
            page_title: None,
            page_url: None,
            excerpt_name: Some("secret".to_owned()),
            content_doc: None,
        },
    );

    for node in doc["content"].as_array().unwrap() {
        match node["type"].as_str() {
            Some("contentByLabel") => {
                macros.content_by_label.insert(
                    MacroRenderContext::content_by_label_key(node),
                    vec![ContentByLabelEntry {
                        id: 100,
                        title: "Tài liệu Đặc tả".to_owned(),
                        icon_emoji: None,
                        url: "/docs/100".to_owned(),
                        excerpt_text: Some("Mô tả ngắn gọn".to_owned()),
                        updated_at: "2026-12-15".to_owned(),
                    }],
                );
            }
            Some("pagePropertiesReport") => {
                macros.page_properties_reports.insert(
                    MacroRenderContext::page_properties_report_key(node),
                    vec![PagePropertiesReportEntry {
                        id: 100,
                        title: "Tài liệu Đặc tả".to_owned(),
                        url: "/docs/100".to_owned(),
                        properties: json!({ "owner": "Lan Anh", "summary": "Tóm tắt hệ thống" }),
                        updated_at: "2026-12-15".to_owned(),
                    }],
                );
            }
            Some("inlineTasksReport") => {
                macros.inline_tasks_reports.insert(
                    MacroRenderContext::inline_tasks_report_key(node),
                    vec![InlineTaskReportEntry {
                        id: 1,
                        page_id: 100,
                        page_title: "Tài liệu Đặc tả".to_owned(),
                        page_url: "/docs/100".to_owned(),
                        task_key: "t-0".to_owned(),
                        body_text: "Hoàn thành kiểm thử xuất bản".to_owned(),
                        checked: false,
                        assignee_id: Some(1),
                        assignee_name: Some("Lan Anh".to_owned()),
                        due_date: Some("2026-12-22".to_owned()),
                    }],
                );
            }
            _ => {}
        }
    }
    macros
}

#[test]
fn pdf_renders_vietnamese_tables_callouts_code_images_mermaid_and_non_overlapping_boxes() {
    let png = make_test_png();
    let pdf_img = docs_export::pdf_image(png).expect("valid test PNG");
    let img_src = "/docs/1/assets/10";
    let mut images = HashMap::new();
    images.insert(img_src.to_owned(), pdf_img);

    let doc = sample_rich_doc(img_src);
    let macros = sample_macros(&doc);
    let summaries = HashMap::new();

    let (pdf, boxes) =
        docs_export::render_pdf_with_layout("Kế hoạch Kiến trúc Hệ thống", &doc, true, &summaries, &images, &macros)
            .expect("PDF render succeeds");

    let text = String::from_utf8_lossy(&pdf);
    assert!(text.starts_with("%PDF-"));
    assert!(text.trim_end().ends_with("%%EOF"));
    assert!(text.contains("/ToUnicode"));
    assert!(text.matches("/Subtype/Image").count() >= 1);

    let max_page = boxes.iter().map(|b| b.page).max().unwrap_or(0) + 1;
    assert!(max_page >= 1);
    assert_layout_boxes_valid(&boxes);

    let combined_diag_text: String = boxes
        .iter()
        .filter_map(|b| b.text.as_deref())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(combined_diag_text.contains("Tài liệu tiếng Việt với đầy đủ dấu: ă â đ ê ô ơ ư"));
    assert!(combined_diag_text.contains("Cảnh báo quan trọng"));
    assert!(combined_diag_text.contains("Xuất PDF Unicode"));
    assert!(combined_diag_text.contains("Mermaid Diagram"));
    assert!(combined_diag_text.contains("Đoạn trích dẫn được phép xem."));
    assert!(combined_diag_text.contains("[Restricted Page]"));
    assert!(combined_diag_text.contains("Hoàn thành kiểm thử xuất bản"));
}

#[test]
fn combined_subtree_pdf_generates_toc_and_non_overlapping_pages() {
    let doc1 = json!({
        "type": "doc",
        "content": [
            { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Giới thiệu chung" }] },
            { "type": "paragraph", "content": [{ "type": "text", "text": "Nội dung trang gốc tiếng Việt." }] }
        ]
    });
    let doc2 = json!({
        "type": "doc",
        "content": [
            { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Thiết kế chi tiết" }] },
            { "type": "paragraph", "content": [{ "type": "text", "text": "Nội dung trang con thứ hai." }] }
        ]
    });
    let empty_summaries = HashMap::new();
    let empty_images = HashMap::new();
    let empty_macros = MacroRenderContext::default();
    let sections = vec![
        PdfSection {
            title: "Trang gốc",
            doc: &doc1,
            issue_summaries: &empty_summaries,
            images: &empty_images,
            macros: &empty_macros,
        },
        PdfSection {
            title: "Trang con",
            doc: &doc2,
            issue_summaries: &empty_summaries,
            images: &empty_images,
            macros: &empty_macros,
        },
    ];

    let (pdf, boxes) = docs_export::render_combined_pdf_with_layout("Sổ tay Dự án", &sections, true)
        .expect("combined PDF render succeeds");
    let raw = String::from_utf8_lossy(&pdf);
    assert!(raw.starts_with("%PDF-"));
    assert!(raw.contains("/ToUnicode"));

    let max_page = boxes.iter().map(|b| b.page).max().unwrap_or(0) + 1;
    assert!(max_page >= 3, "expected TOC page + 2 section pages, got {max_page}");
    assert!(boxes.iter().any(|b| b.kind == "toc_entry"));
    assert_layout_boxes_valid(&boxes);
}

#[test]
fn docx_export_builds_valid_openxml_package_with_media_tables_and_rels() {
    let png = make_test_png();
    let img_src = "/docs/1/assets/10";
    let mut images = HashMap::new();
    images.insert(img_src.to_owned(), png);

    let doc = sample_rich_doc(img_src);
    let macros = sample_macros(&doc);
    let docx_bytes = docx_export::to_docx(
        "Kế hoạch Kiến trúc Hệ thống",
        &doc,
        true,
        &HashMap::new(),
        &images,
        &macros,
    )
    .expect("DOCX build succeeds");

    let mut archive = ZipArchive::new(Cursor::new(docx_bytes)).expect("valid DOCX ZIP");
    let names: HashSet<String> = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().to_owned())
        .collect();
    for expected in [
        "[Content_Types].xml",
        "_rels/.rels",
        "word/document.xml",
        "word/_rels/document.xml.rels",
        "word/styles.xml",
        "word/numbering.xml",
        "word/media/image1.png",
    ] {
        assert!(names.contains(expected), "missing DOCX entry: {expected}");
    }

    let mut doc_xml = String::new();
    let mut rels_xml = String::new();
    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx).unwrap();
        let name = entry.name().to_owned();
        if name.ends_with(".xml") || name.ends_with(".rels") {
            let mut xml = String::new();
            entry.read_to_string(&mut xml).expect("UTF-8 XML");
            validate_xml(&name, &xml);
            if name == "word/document.xml" {
                doc_xml = xml;
            } else if name == "word/_rels/document.xml.rels" {
                rels_xml = xml;
            }
        }
    }

    assert!(doc_xml.contains("Tài liệu tiếng Việt với đầy đủ dấu: ă â đ ê ô ơ ư."));
    assert!(doc_xml.contains("<w:tbl>"));
    assert!(doc_xml.contains("<w:drawing>"));
    assert!(doc_xml.contains("<wp:inline>"));
    assert!(doc_xml.contains("<w:hyperlink"));
    assert!(doc_xml.contains("<w:b/>"));
    assert!(doc_xml.contains("<w:i/>"));
    assert!(doc_xml.contains("<w:vertAlign w:val=\"subscript\"/>"));
    assert!(doc_xml.contains("[Restricted Page]"));
    assert!(rels_xml.contains("media/image1.png"));
    assert!(rels_xml.contains("https://example.com/spec"));
}

fn validate_xml(name: &str, xml: &str) {
    let mut reader = Reader::from_str(xml);
    let mut depth: i32 = 0;
    loop {
        match reader.read_event() {
            Ok(Event::Start(_)) => depth += 1,
            Ok(Event::End(_)) => {
                depth -= 1;
                assert!(depth >= 0, "unbalanced XML end tag in {name}");
            }
            Ok(Event::Eof) => break,
            Err(err) => panic!("invalid XML in {name}: {err:?}"),
            _ => {}
        }
    }
    assert_eq!(depth, 0, "unclosed XML tags in {name}");
}

struct Fixture {
    owner: User,
    dev: User,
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

async fn setup_fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let dev = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Export Org", Some("export-org")).await?;
    add_member(&org, &dev).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DOCEXP", "name": "Docs Export Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DOCEXP"))
        .await?
        .expect("project created");
    assign_role(&org, &project, &dev, "Developers").await?;
    Ok(Fixture {
        owner,
        dev,
        stranger,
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

fn extract_md_links(md: &str) -> Vec<String> {
    let mut links = Vec::new();
    let bytes = md.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b']' && bytes.get(i + 1) == Some(&b'(') {
            let start = i + 2;
            if let Some(end_rel) = md[start..].find(')') {
                let raw = md[start..start + end_rel].trim();
                let target = raw.split_whitespace().next().unwrap_or("");
                if !target.is_empty() {
                    links.push(target.to_owned());
                }
                i = start + end_rel + 1;
                continue;
            }
        }
        i += 1;
    }
    links
}

fn extract_html_links(html: &str) -> Vec<String> {
    let mut links = Vec::new();
    for attr in ["href=\"", "src=\""] {
        let mut rest = html;
        while let Some(pos) = rest.find(attr) {
            let after = &rest[pos + attr.len()..];
            if let Some(end) = after.find('"') {
                links.push(after[..end].to_owned());
                rest = &after[end + 1..];
            } else {
                break;
            }
        }
    }
    links
}

fn resolve_zip_relative(from_file: &str, target: &str) -> String {
    let target_path = target.split(['?', '#']).next().unwrap_or("");
    let mut stack: Vec<&str> = from_file
        .rsplit_once('/')
        .map(|(dir, _)| dir.split('/').filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    for seg in target_path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    stack.join("/")
}

#[laravel::test]
async fn subtree_zip_and_http_export_endpoints_enforce_privacy_and_rewrite_links(
    app: Application,
) -> laravel::Result<()> {
    let f = setup_fixture(&app).await?;
    let root_id = create_page(&app, &f.owner, "/docs", json!({ "title": "Cẩm nang Kỹ thuật" })).await;
    let child_a_id = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Kiến trúc", "parent_id": root_id }),
    )
    .await;
    let grandchild_b_id = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "API Đặc tả", "parent_id": child_a_id }),
    )
    .await;
    let private_c_id = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Bí mật nội bộ", "parent_id": root_id, "access": PageAccess::Private }),
    )
    .await;
    let private_descendant_d_id = create_page(
        &app,
        &f.owner,
        "/docs",
        json!({ "title": "Chi tiết bí mật", "parent_id": private_c_id }),
    )
    .await;

    let root_asset = app
        .post(format!("/docs/{root_id}/assets"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::fake_image("root-diagram.png", 8, 8))
        .await
        .assert_status(201)
        .json();
    let child_asset = app
        .post(format!("/docs/{child_a_id}/assets"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .attach("file", Attachment::fake_image("arch.png", 8, 8))
        .await
        .assert_status(201)
        .json();

    app.patch(format!("/docs/{root_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "heading", "attrs": { "level": 2 }, "content": [{ "type": "text", "text": "Tổng quan" }] },
                    { "type": "image", "attrs": { "src": root_asset["url"], "alt": "Root diagram" } },
                    { "type": "paragraph", "content": [
                        { "type": "text", "text": "Xem " },
                        { "type": "text", "text": "Kiến trúc", "marks": [{ "type": "link", "attrs": { "href": format!("/docs/{child_a_id}") } }] }
                    ]}
                ]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    app.patch(format!("/docs/{child_a_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "image", "attrs": { "src": child_asset["url"], "alt": "Arch diagram" } },
                    { "type": "paragraph", "content": [
                        { "type": "text", "text": "Chi tiết " },
                        { "type": "text", "text": "API Đặc tả", "marks": [{ "type": "link", "attrs": { "href": format!("/docs/{grandchild_b_id}") } }] },
                        { "type": "text", "text": " và quay lại " },
                        { "type": "text", "text": "Trang chủ", "marks": [{ "type": "link", "attrs": { "href": format!("/docs/{root_id}") } }] }
                    ]}
                ]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    app.patch(format!("/docs/{grandchild_b_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [
                    { "type": "paragraph", "content": [
                        { "type": "text", "text": "Quay về " },
                        { "type": "text", "text": "Kiến trúc", "marks": [{ "type": "link", "attrs": { "href": format!("/projects/{}/docs/{child_a_id}#sec", f.project.id) } }] }
                    ]}
                ]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    app.patch(format!("/docs/{private_c_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "SECRET_TOKEN_SHOULD_NOT_LEAK" }] }]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    app.patch(format!("/docs/{private_descendant_d_id}/content"))
        .acting_as(&f.owner)
        .header("accept", "application/json")
        .json(json!({
            "content_json": {
                "type": "doc",
                "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "NESTED_SECRET_SHOULD_NOT_LEAK" }] }]
            },
            "expected_version": 1
        }))
        .await
        .assert_ok();

    // 1. Subtree Markdown ZIP as `dev` (cannot view Private child C or D)
    let zip_md_res = app
        .get(format!(
            "/docs/{root_id}/export?format=zip&scope=subtree&bundle_format=md&include_assets=true"
        ))
        .acting_as(&f.dev)
        .await;
    zip_md_res
        .assert_ok()
        .assert_header("content-type", "application/zip")
        .assert_download("cam-nang-ky-thuat.zip");
    assert!(zip_md_res.text().starts_with("PK\x03\x04"));

    let root_page = Page::find_or_fail(root_id).await?;
    let zip_md_bytes =
        docs_archive_export::export_subtree_zip(&f.dev, &root_page, ArchiveFormat::Markdown, true).await?;
    let mut zip_md = ZipArchive::new(Cursor::new(zip_md_bytes)).expect("valid MD ZIP");
    let md_names: HashSet<String> = (0..zip_md.len())
        .map(|i| zip_md.by_index(i).unwrap().name().to_owned())
        .collect();
    assert!(md_names.contains("cam-nang-ky-thuat.md"), "{md_names:?}");
    assert!(md_names.contains("cam-nang-ky-thuat/kien-truc.md"), "{md_names:?}");
    assert!(
        md_names.contains("cam-nang-ky-thuat/kien-truc/api-dac-ta.md"),
        "{md_names:?}"
    );
    assert!(!md_names.iter().any(|n| n.contains("bi-mat")), "{md_names:?}");
    assert!(md_names.iter().any(|n| n.starts_with("assets/") && n.ends_with(".png")));

    for idx in 0..zip_md.len() {
        let mut entry = zip_md.by_index(idx).unwrap();
        let name = entry.name().to_owned();
        if name.ends_with(".md") {
            let mut text = String::new();
            entry.read_to_string(&mut text).unwrap();
            assert!(!text.contains("SECRET_TOKEN_SHOULD_NOT_LEAK"));
            assert!(!text.contains("NESTED_SECRET_SHOULD_NOT_LEAK"));
            for link in extract_md_links(&text) {
                if !link.starts_with("http://") && !link.starts_with("https://") && !link.starts_with('#') {
                    assert!(!link.starts_with('/'), "unrewritten root link {link} in {name}");
                    let resolved = resolve_zip_relative(&name, &link);
                    assert!(
                        md_names.contains(&resolved),
                        "broken relative MD link '{link}' -> '{resolved}' in {name}"
                    );
                }
            }
        }
    }

    // 2. Subtree HTML ZIP as `dev`
    let zip_html_res = app
        .get(format!(
            "/docs/{root_id}/export?format=zip&scope=subtree&bundle_format=html&include_assets=true"
        ))
        .acting_as(&f.dev)
        .await;
    zip_html_res
        .assert_ok()
        .assert_header("content-type", "application/zip")
        .assert_download("cam-nang-ky-thuat.zip");
    assert!(zip_html_res.text().starts_with("PK\x03\x04"));

    let zip_html_bytes = docs_archive_export::export_subtree_zip(&f.dev, &root_page, ArchiveFormat::Html, true).await?;
    let mut zip_html = ZipArchive::new(Cursor::new(zip_html_bytes)).expect("valid HTML ZIP");
    let html_names: HashSet<String> = (0..zip_html.len())
        .map(|i| zip_html.by_index(i).unwrap().name().to_owned())
        .collect();
    assert!(html_names.contains("cam-nang-ky-thuat.html"));
    assert!(html_names.contains("cam-nang-ky-thuat/kien-truc.html"));
    assert!(html_names.contains("cam-nang-ky-thuat/kien-truc/api-dac-ta.html"));
    assert!(!html_names.iter().any(|n| n.contains("bi-mat")));

    for idx in 0..zip_html.len() {
        let mut entry = zip_html.by_index(idx).unwrap();
        let name = entry.name().to_owned();
        if name.ends_with(".html") {
            let mut text = String::new();
            entry.read_to_string(&mut text).unwrap();
            assert!(!text.contains("SECRET_TOKEN_SHOULD_NOT_LEAK"));
            for link in extract_html_links(&text) {
                if !link.starts_with("http://") && !link.starts_with("https://") && !link.starts_with('#') {
                    assert!(!link.starts_with('/'), "unrewritten root link {link} in {name}");
                    let resolved = resolve_zip_relative(&name, &link);
                    assert!(
                        html_names.contains(&resolved),
                        "broken relative HTML link '{link}' -> '{resolved}' in {name}"
                    );
                }
            }
        }
    }

    // 3. Combined Subtree PDF via HTTP
    let sub_pdf = app
        .get(format!(
            "/docs/{root_id}/export?format=pdf&scope=subtree&include_assets=true"
        ))
        .acting_as(&f.dev)
        .await;
    sub_pdf
        .assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_download("cam-nang-ky-thuat.pdf");
    let sub_pdf_text = sub_pdf.text();
    assert!(sub_pdf_text.starts_with("%PDF-"));
    assert!(sub_pdf_text.contains("/Subtype/Image"));

    // 4. DOCX via HTTP
    let docx_res = app
        .get(format!("/docs/{root_id}/export?format=docx&include_assets=true"))
        .acting_as(&f.dev)
        .await;
    docx_res
        .assert_ok()
        .assert_header(
            "content-type",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        )
        .assert_download("cam-nang-ky-thuat.docx");
    let docx_text = docx_res.text();
    assert!(docx_text.starts_with("PK\x03\x04"));
    assert!(docx_text.contains("word/document.xml"));
    assert!(docx_text.contains("word/media/image1.png"));

    // 5. Unauthorized access to Private page & non-member access denied
    app.get(format!("/docs/{private_c_id}/export?format=zip"))
        .acting_as(&f.dev)
        .await
        .assert_status(404);
    app.get(format!("/docs/{root_id}/export?format=zip"))
        .acting_as(&f.stranger)
        .await
        .assert_status(404);

    Ok(())
}
