use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    ConfluenceImportBatch, ConfluencePageSource, ImportedDocDraft, OrgRole, OrganizationMember, Page, PageAccess,
    PageAsset, PageComment, PageLabel, PageShare, PageShareSubjectType, PageVersion, Project, ProjectPage, ProjectRole,
    ProjectRoleAssignment, SubjectType, User,
};
use app::services::docs::save_content;
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const PDF: &[u8] = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n";
const VALID_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49,
    0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00,
    0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// A space with a home page, a child with files, and a page only one person may view.
struct Wiki {
    home_text: String,
    /// Email of the only person allowed on the restricted page.
    reader_email: String,
    is_listing_broken: bool,
}

fn page_json(id: &str, title: &str, parent: Option<&str>, storage: &str) -> Value {
    json!({
        "id": id,
        "title": title,
        "space": { "key": "ENG" },
        "version": { "number": 2, "when": "2025-03-02T10:00:00.000+07:00" },
        "history": {
            "createdDate": "2024-01-15T08:30:00.000+07:00",
            "createdBy": { "username": "former.colleague", "displayName": "Former Colleague" }
        },
        "metadata": { "labels": { "results": [{ "name": "runbook" }] } },
        "ancestors": parent.map(|p| vec![json!({ "id": p })]).unwrap_or_default(),
        "body": { "storage": { "value": storage } },
        "_links": { "webui": format!("/pages/viewpage.action?pageId={id}") }
    })
}

fn respond(wiki: &Wiki, path: &str, query: &str) -> Option<Vec<u8>> {
    let body = match path {
        "/rest/api/content/search" => json!({ "results": [], "totalSize": 3 }),
        "/rest/api/content" => {
            // The small check before an import still works, so the failure happens in the background.
            if wiki.is_listing_broken && !query.split('&').any(|p| p == "limit=1") {
                return None;
            }
            json!({ "results": [
                page_json("1", "Home", None, &wiki.home_text),
                page_json(
                    "2",
                    "Handbook",
                    Some("1"),
                    r#"<p>Read <ac:link><ri:attachment ri:filename="Plan Q1.pdf"/></ac:link></p>
                       <p><ac:image><ri:attachment ri:filename="chart.png"/></ac:image></p>
                       <p><ac:image><ri:attachment ri:filename="lost.png"/></ac:image></p>
                       <ac:structured-macro ac:name="unknown-widget"><ac:rich-text-body><p>Inside</p></ac:rich-text-body></ac:structured-macro>"#
                ),
                page_json(
                    "3",
                    "Salaries",
                    Some("1"),
                    r#"<p>Secret <ac:link><ri:attachment ri:filename="pay.pdf"/></ac:link></p>"#
                ),
            ] })
        }
        "/rest/api/content/2/child/attachment" => json!({ "results": [
            { "title": "Plan Q1.pdf", "_links": { "download": "/download/attachments/2/plan.pdf" } },
            { "title": "chart.png", "_links": { "download": "/download/attachments/2/chart.png" } },
            { "title": "lost.png", "_links": { "download": "/download/attachments/2/lost.png" } },
        ] }),
        "/rest/api/content/3/child/attachment" => json!({ "results": [
            { "title": "pay.pdf", "_links": { "download": "/download/attachments/3/pay.pdf" } },
        ] }),
        "/rest/api/content/2/child/comment" => json!({ "results": [
            {
                "id": "70",
                "history": {
                    "createdDate": "2024-02-01T09:00:00.000+07:00",
                    "createdBy": { "username": "former.colleague", "displayName": "Former Colleague" }
                },
                "body": { "storage": { "value": "<p>Please review</p>" } }
            },
            {
                "id": "71",
                "ancestors": [{ "id": "70" }],
                "history": {
                    "createdDate": "2024-02-02T09:00:00.000+07:00",
                    "createdBy": { "username": "reader", "email": wiki.reader_email }
                },
                "body": { "storage": { "value": "<p>Done</p>" } }
            },
        ] }),
        "/rest/api/content/3/restriction/byOperation/read" => json!({ "restrictions": {
            "user": { "results": [{ "username": "reader", "email": wiki.reader_email }] },
            "group": { "results": [{ "name": "group-not-known-here" }] }
        } }),
        _ if path.ends_with("/restriction/byOperation/read") => json!({ "restrictions": {
            "user": { "results": [] }, "group": { "results": [] }
        } }),
        _ if path.ends_with("/child/attachment") || path.ends_with("/child/comment") => json!({ "results": [] }),
        "/download/attachments/2/plan.pdf" | "/download/attachments/3/pay.pdf" => return Some(PDF.to_vec()),
        "/download/attachments/2/chart.png" => return Some(VALID_PNG.to_vec()),
        _ => return None,
    };
    Some(body.to_string().into_bytes())
}

async fn spawn_wiki(wiki: Arc<Mutex<Wiki>>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock wiki");
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let wiki = Arc::clone(&wiki);
            tokio::spawn(async move {
                let mut raw = Vec::new();
                let mut chunk = [0_u8; 4096];
                while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    raw.extend_from_slice(&chunk[..n]);
                }
                let head = String::from_utf8_lossy(&raw).to_string();
                let target = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let (path, query) = target.split_once('?').unwrap_or((&target, ""));
                let reply = respond(&wiki.lock().unwrap(), path, query);
                let (status, body) = match reply {
                    Some(body) => ("200 OK", body),
                    None => ("404 Not Found", b"{}".to_vec()),
                };
                let content_type = if path.starts_with("/download") {
                    "application/octet-stream"
                } else {
                    "application/json"
                };
                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes()).await;
                let _ = stream.write_all(&body).await;
            });
        }
    });
    addr
}

struct Fixture {
    owner: User,
    reader: User,
    colleague: User,
    first: Project,
    second: Project,
    instance_id: u64,
    wiki: Arc<Mutex<Wiki>>,
}

async fn create_project(app: &Application, owner: &User, org_id: u64, key: &str) -> laravel::Result<Project> {
    app.post("/projects")
        .acting_as(owner)
        .json(json!({ "key": key, "name": format!("Project {key}"), "template": "kanban" }))
        .await
        .assert_redirect();
    Ok(
        Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq(key))
            .await?
            .unwrap(),
    )
}

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let owner = User::factory().super_admin().create().await?;
    let reader = User::factory().create().await?;
    let colleague = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Wiki Org", Some("wiki-org")).await?;
    for user in [&reader, &colleague] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: user.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }
    let first = create_project(app, &owner, org.id, "ONE").await?;
    let second = create_project(app, &owner, org.id, "TWO").await?;
    let role = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
        .first()
        .await?
        .unwrap();
    for user in [&reader, &colleague] {
        create!(ProjectRoleAssignment {
            project_id: first.id,
            project_role_id: role.id,
            subject_type: SubjectType::User,
            subject_id: user.id,
        })
        .await?;
    }

    let wiki = Arc::new(Mutex::new(Wiki {
        home_text: "<p>Welcome</p>".to_owned(),
        reader_email: reader.email.clone(),
        is_listing_broken: false,
    }));
    let addr = spawn_wiki(Arc::clone(&wiki)).await;
    let instance: Value = app
        .post("/admin/confluence-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Wiki",
            "base_url": format!("http://127.0.0.1:{}", addr.port()),
            "auth_mode": "pat",
            "token": "wiki-token",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    Ok(Fixture {
        owner,
        reader,
        colleague,
        first,
        second,
        instance_id: instance["id"].as_u64().unwrap(),
        wiki,
    })
}

/// Runs an import that adds its pages to Docs and returns the batch as the importer sees it.
async fn import(app: &Application, f: &Fixture, project: &Project, update_mode: &str) -> laravel::Result<Value> {
    let started: Value = app
        .post(format!("/projects/{}/confluence/import", project.id))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .json(json!({
            "confluence_instance_id": f.instance_id,
            "space_key": "ENG",
            "auto_promote": true,
            "update_mode": update_mode,
        }))
        .await
        .assert_status(201)
        .json();
    let status: Value = app
        .get(format!(
            "/projects/{}/confluence/imports/{}",
            project.id, started["batch"]["id"]
        ))
        .acting_as(&f.owner)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    Ok(status["batch"].clone())
}

async fn imported_page(project: &Project, external_id: &str) -> laravel::Result<Page> {
    let page_ids: Vec<u64> = ProjectPage::query()
        .filter(ProjectPage::project_id.eq(project.id))
        .pluck(ProjectPage::page_id)
        .await?;
    Ok(
        Page::first_where(Page::id.is_in(&page_ids) & Page::external_id.eq(external_id))
            .await?
            .expect("page was imported"),
    )
}

#[laravel::test]
async fn brings_over_files_history_labels_and_comments(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let f = fixture(&app).await?;
    let batch = import(&app, &f, &f.first, "skip").await?;
    assert_eq!(batch["status"], "completed", "{batch}");
    assert_eq!(batch["pages_imported"], 3);
    assert_eq!(batch["report"]["pages_created"], 3);

    let home = imported_page(&f.first, "1").await?;
    let handbook = imported_page(&f.first, "2").await?;
    assert_eq!(handbook.parent_id, Some(home.id));

    let assets = PageAsset::query()
        .filter(PageAsset::page_id.eq(handbook.id))
        .order_by(PageAsset::id.asc())
        .get()
        .await?;
    let names: Vec<&str> = assets.iter().map(|a| a.filename.as_str()).collect();
    assert_eq!(names, ["Plan Q1.pdf", "chart.png"]);
    let content = handbook.content_json.to_string();
    assert!(content.contains(&assets[0].url()), "{content}");
    assert!(content.contains(&assets[1].url()), "{content}");
    assert!(!content.contains("confluence/imports"), "{content}");

    // A file that did not arrive is named on the page and in the report, never a broken image.
    assert!(content.contains("lost.png"), "{content}");
    assert_eq!(batch["report"]["files_not_imported"], 1);
    assert_eq!(batch["report"]["files"][0]["file"], "lost.png");
    assert_eq!(batch["report"]["unsupported_macros"]["unknown-widget"], 1);
    assert!(content.contains("Inside"));

    // The author has no account here, so the name is kept instead.
    assert!(handbook.properties.to_string().contains("Former Colleague"));
    assert!(handbook.created_at.to_string().starts_with("2024-01-15"));
    assert!(
        PageLabel::query()
            .filter(PageLabel::organization_id.eq(f.first.organization_id) & PageLabel::name.eq("runbook"))
            .exists()
            .await?
    );

    let comments = PageComment::query()
        .filter(PageComment::page_id.eq(handbook.id))
        .order_by(PageComment::id.asc())
        .get()
        .await?;
    assert_eq!(comments.len(), 2);
    assert!(comments[0].body_text.contains("Former Colleague"));
    assert_eq!(comments[1].parent_comment_id, Some(comments[0].id));
    assert_eq!(comments[1].author_id, f.reader.id);
    Ok(())
}

#[laravel::test]
async fn keeps_restricted_pages_away_from_other_project_members(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let f = fixture(&app).await?;
    let batch = import(&app, &f, &f.first, "skip").await?;
    assert_eq!(batch["report"]["restricted_pages"], 1);

    let salaries = imported_page(&f.first, "3").await?;
    assert_eq!(salaries.access, PageAccess::Private);
    let shares = PageShare::query()
        .filter(PageShare::page_id.eq(salaries.id))
        .get()
        .await?;
    assert_eq!(shares.len(), 1);
    assert_eq!(shares[0].subject_type, PageShareSubjectType::User);
    assert_eq!(shares[0].subject_id, f.reader.id);

    let page_url = salaries.url_for(Some(f.first.id));
    app.get(page_url.clone()).acting_as(&f.reader).await.assert_ok();
    app.get(page_url).acting_as(&f.colleague).await.assert_not_found();

    // The draft and its staged file are only for the person who ran the import.
    let draft = ImportedDocDraft::first_where(
        ImportedDocDraft::project_id.eq(f.first.id) & ImportedDocDraft::external_page_id.eq("3"),
    )
    .await?
    .unwrap();
    assert!(draft.is_restricted);
    let draft_url = format!("/projects/{}/confluence/drafts/{}", f.first.id, draft.id);
    let staged = draft.attachments_json[0]["staged"].as_str().unwrap().to_owned();
    let file_url = format!(
        "/projects/{}/confluence/imports/{}/assets/{staged}",
        f.first.id, draft.batch_id
    );
    for url in [&draft_url, &file_url] {
        app.get(url.clone()).acting_as(&f.owner).await.assert_ok();
        app.get(url.clone()).acting_as(&f.colleague).await.assert_not_found();
    }

    let seen_by_colleague: Value = app
        .get(format!(
            "/projects/{}/confluence/imports/{}",
            f.first.id, draft.batch_id
        ))
        .acting_as(&f.colleague)
        .header("Accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(seen_by_colleague["batch"]["report"]["restricted_pages"], 1);
    assert!(!seen_by_colleague.to_string().contains("Salaries"));
    Ok(())
}

#[laravel::test]
async fn imports_the_same_space_into_two_projects_independently(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let f = fixture(&app).await?;
    import(&app, &f, &f.first, "skip").await?;
    let second = import(&app, &f, &f.second, "overwrite").await?;
    assert_eq!(second["report"]["pages_created"], 3, "{second}");

    let in_first = imported_page(&f.first, "1").await?;
    let in_second = imported_page(&f.second, "1").await?;
    assert_ne!(in_first.id, in_second.id);
    assert_eq!(in_first.content_version, 1);
    Ok(())
}

#[laravel::test]
async fn updates_imported_pages_without_losing_local_edits(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let f = fixture(&app).await?;
    import(&app, &f, &f.first, "skip").await?;
    let home = imported_page(&f.first, "1").await?;

    f.wiki.lock().unwrap().home_text = "<p>Second edition</p>".to_owned();
    let kept = import(&app, &f, &f.first, "skip").await?;
    assert_eq!(kept["report"]["pages_already_imported"], 3);
    assert!(
        !Page::find_or_fail(home.id)
            .await?
            .content_json
            .to_string()
            .contains("Second")
    );

    let updated = import(&app, &f, &f.first, "unedited").await?;
    assert_eq!(updated["report"]["pages_updated"], 1, "{updated}");
    let page = Page::find_or_fail(home.id).await?;
    assert!(page.content_json.to_string().contains("Second edition"));
    assert_eq!(
        PageComment::query()
            .filter(PageComment::page_id.eq(imported_page(&f.first, "2").await?.id))
            .count()
            .await?,
        2,
        "comments are not duplicated"
    );

    let local = json!({ "type": "doc", "content": [
        { "type": "paragraph", "content": [{ "type": "text", "text": "Edited in Docs" }] }
    ] });
    assert!(
        save_content(&page, &f.owner, None, &local, page.content_version)
            .await?
            .is_ok()
    );
    f.wiki.lock().unwrap().home_text = "<p>Third edition</p>".to_owned();
    let protected = import(&app, &f, &f.first, "unedited").await?;
    assert_eq!(protected["report"]["pages_kept"], 1, "{protected}");
    let page = Page::find_or_fail(home.id).await?;
    assert!(page.content_json.to_string().contains("Edited in Docs"));

    import(&app, &f, &f.first, "overwrite").await?;
    let page = Page::find_or_fail(home.id).await?;
    assert!(page.content_json.to_string().contains("Third edition"));
    let versions = PageVersion::query()
        .filter(PageVersion::page_id.eq(home.id))
        .get()
        .await?;
    assert!(
        versions
            .iter()
            .any(|v| v.content_json.to_string().contains("Edited in Docs"))
    );
    Ok(())
}

#[laravel::test]
async fn a_failed_import_can_be_continued(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let f = fixture(&app).await?;
    f.wiki.lock().unwrap().is_listing_broken = true;
    let batch = import(&app, &f, &f.first, "skip").await?;
    assert_eq!(batch["status"], "failed");
    assert!(batch["error_message"].is_string());

    f.wiki.lock().unwrap().is_listing_broken = false;
    let resume_url = format!("/projects/{}/confluence/imports/{}/resume", f.first.id, batch["id"]);
    app.post(resume_url.clone())
        .acting_as(&f.colleague)
        .json(json!({}))
        .await
        .assert_forbidden();
    app.post(resume_url.clone())
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_ok();
    let batch = ConfluenceImportBatch::find_or_fail(batch["id"].as_u64().unwrap()).await?;
    assert_eq!(batch.status, "completed");
    assert_eq!(batch.pages_imported, 3);
    app.post(resume_url)
        .acting_as(&f.owner)
        .json(json!({}))
        .await
        .assert_status(409);
    Ok(())
}

#[laravel::test]
async fn old_confluence_addresses_lead_to_the_imported_page(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let f = fixture(&app).await?;
    import(&app, &f, &f.first, "skip").await?;
    let handbook = imported_page(&f.first, "2").await?;
    let target = handbook.url_for(Some(f.first.id));
    assert!(
        ConfluencePageSource::query()
            .filter(ConfluencePageSource::page_id.eq(handbook.id))
            .exists()
            .await?
    );

    for url in ["/display/ENG/Handbook", "/pages/viewpage.action?pageId=2"] {
        app.get(url)
            .acting_as(&f.colleague)
            .await
            .assert_redirect_to(target.clone());
    }
    for url in [
        "/display/ENG/Salaries",
        "/pages/viewpage.action?pageId=3",
        "/display/ENG/Unknown",
    ] {
        app.get(url).acting_as(&f.colleague).await.assert_not_found();
    }
    Ok(())
}
