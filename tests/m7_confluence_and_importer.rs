use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::config::services::confluence_env_defaults;
use app::models::{
    ConfluenceImportBatch, ConfluenceInstance, ConfluenceSpaceMapping, ImportedDocDraft, IssueConfluenceLink,
    IssueType, OrgRole, OrganizationMember, Project, ProjectRole, ProjectRoleAssignment, SprintState, SubjectType,
    User, VersionStatus,
};
use integration_confluence::ConfluenceClient;
use integration_sdk::{PluginContext, SecretMap, SelfHostedTlsConfig, SsrfPolicy};
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Default)]
struct MockConfluenceState {
    requests: Vec<(String, String, String)>,
    page_detail_hits: usize,
    created_pages: Vec<Value>,
    remote_links_put: Vec<Value>,
    remote_links_deleted: Vec<String>,
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> (String, String, String) {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0_u8; 4096];
    let mut expected_total = None;
    let mut header_end = None;

    loop {
        let n = stream.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if header_end.is_none()
            && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let h_end = pos + 4;
            header_end = Some(h_end);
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

async fn spawn_mock_confluence() -> (SocketAddr, Arc<Mutex<MockConfluenceState>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock confluence");
    let addr = listener.local_addr().unwrap();
    let state = Arc::new(Mutex::new(MockConfluenceState::default()));
    let state_clone = Arc::clone(&state);

    tokio::spawn(async move {
        let base_url = format!("http://127.0.0.1:{}", addr.port());
        while let Ok((mut stream, _)) = listener.accept().await {
            let state_inner = Arc::clone(&state_clone);
            let base_inner = base_url.clone();
            tokio::spawn(async move {
                let (method, target, body) = read_http_request(&mut stream).await;
                let path = target.split('?').next().unwrap_or("/");

                let (status, content_type, resp_bytes): (&str, &str, Vec<u8>) = {
                    let mut guard = state_inner.lock().unwrap();
                    guard.requests.push((method.clone(), target.clone(), body.clone()));

                    let storage_xhtml = r#"<h1>Architecture Spec</h1>
<p>Overview of platform invariants.</p>
<ac:structured-macro ac:name="code"><ac:plain-text-body><![CDATA[fn main() { println!("ok"); }]]></ac:plain-text-body></ac:structured-macro>
<p><ac:image><ri:attachment ri:filename="diagram.png"/></ac:image></p>"#;

                    match (method.as_str(), path) {
                        ("GET", "/rest/api/space") => (
                            "200 OK",
                            "application/json",
                            json!({
                                "serverTitle": "ACME Mock Confluence",
                                "results": [
                                    {
                                        "key": "ENG",
                                        "name": "Engineering",
                                        "type": "global",
                                        "_links": { "webui": "/display/ENG" }
                                    }
                                ]
                            })
                            .to_string()
                            .into_bytes(),
                        ),
                        ("GET", "/rest/api/content/search") => (
                            "200 OK",
                            "application/json",
                            json!({
                                "results": [
                                    {
                                        "id": "456",
                                        "title": "Architecture Spec",
                                        "space": { "key": "ENG" },
                                        "version": { "number": 3, "when": "2026-12-01T10:00:00Z" },
                                        "_links": { "webui": "/spaces/ENG/pages/456" }
                                    }
                                ]
                            })
                            .to_string()
                            .into_bytes(),
                        ),
                        ("GET", "/rest/api/content") => (
                            "200 OK",
                            "application/json",
                            json!({
                                "results": [
                                    {
                                        "id": "456",
                                        "title": "Architecture Spec",
                                        "space": { "key": "ENG" },
                                        "version": { "number": 3, "when": "2026-12-01T10:00:00Z" },
                                        "body": {
                                            "storage": { "value": storage_xhtml }
                                        },
                                        "children": {
                                            "attachment": {
                                                "results": [
                                                    {
                                                        "id": "att1",
                                                        "title": "diagram.png",
                                                        "mediaType": "image/png",
                                                        "_links": { "download": "/download/attachments/456/diagram.png" }
                                                    }
                                                ]
                                            }
                                        },
                                        "_links": { "webui": "/spaces/ENG/pages/456" }
                                    }
                                ]
                            })
                            .to_string()
                            .into_bytes(),
                        ),
                        ("GET", "/rest/api/content/456") => {
                            guard.page_detail_hits += 1;
                            (
                                "200 OK",
                                "application/json",
                                json!({
                                    "id": "456",
                                    "title": "Architecture Spec",
                                    "space": { "key": "ENG" },
                                    "version": { "number": 3, "when": "2026-12-01T10:00:00Z" },
                                    "body": {
                                        "storage": { "value": storage_xhtml }
                                    },
                                    "_links": { "webui": "/spaces/ENG/pages/456" }
                                })
                                .to_string()
                                .into_bytes(),
                            )
                        }
                        ("GET", "/download/attachments/456/diagram.png") => (
                            "200 OK",
                            "image/png",
                            vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3, 4],
                        ),
                        ("POST", "/rest/api/content") => {
                            let req_json: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                            guard.created_pages.push(req_json.clone());
                            let new_id = format!("{}", 900 + guard.created_pages.len());
                            let title = req_json
                                .get("title")
                                .and_then(Value::as_str)
                                .unwrap_or("Created Page");
                            let space_key = req_json
                                .pointer("/space/key")
                                .and_then(Value::as_str)
                                .unwrap_or("ENG");
                            (
                                "200 OK",
                                "application/json",
                                json!({
                                    "id": new_id,
                                    "title": title,
                                    "space": { "key": space_key },
                                    "version": { "number": 1, "when": "2026-12-10T10:00:00Z" },
                                    "_links": { "base": base_inner, "webui": format!("/spaces/{space_key}/pages/{new_id}") }
                                })
                                .to_string()
                                .into_bytes(),
                            )
                        }
                        ("GET", p) if p.starts_with("/rest/api/content/") && p.contains("/property/") => {
                            ("404 Not Found", "application/json", b"{}".to_vec())
                        }
                        ("PUT", p) if p.starts_with("/rest/api/content/") && p.contains("/property/") => {
                            let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                            guard.remote_links_put.push(v);
                            ("200 OK", "application/json", json!({ "ok": true }).to_string().into_bytes())
                        }
                        ("DELETE", p) if p.starts_with("/rest/api/content/") && p.contains("/property/") => {
                            guard.remote_links_deleted.push(p.to_owned());
                            ("204 No Content", "application/json", Vec::new())
                        }
                        _ => ("404 Not Found", "application/json", json!({ "error": path }).to_string().into_bytes()),
                    }
                };

                let header = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp_bytes.len()
                );
                let _ = stream.write_all(header.as_bytes()).await;
                let _ = stream.write_all(&resp_bytes).await;
            });
        }
    });

    (addr, state)
}

#[laravel::test]
async fn confluence_crud_ssrf_encryption_link_preview_cache_retro_release_and_importer(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Conf Org", Some("conf-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "DOC", "name": "Docs Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("DOC"))
        .await?
        .unwrap();
    if let Some(dev_role) = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(org.id))
        .order_by(ProjectRole::id.asc())
        .first()
        .await?
    {
        create!(ProjectRoleAssignment {
            project_id: project.id,
            project_role_id: dev_role.id,
            subject_type: SubjectType::User,
            subject_id: member.id,
        })
        .await?;
    }
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let mut issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Write Confluence Architecture".to_owned(),
        description_json: None,
        assignee_id: Some(owner.id),
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: Some(3.0),
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec![],
        component_ids: vec![],
        fix_version_ids: vec![],
        affects_version_ids: vec![],
        automation_depth: 0,
    })
    .await?;

    let (addr, mock_state) = spawn_mock_confluence().await;
    let base_url = format!("http://127.0.0.1:{}", addr.port());

    // 1. SSRF checks: loopback rejected without allowlist, cloud metadata ALWAYS rejected
    app.post("/admin/confluence-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Blocked Loopback",
            "base_url": base_url,
            "auth_mode": "pat",
            "token": "pat-secret",
        }))
        .await
        .assert_status(422);

    app.post("/admin/confluence-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Blocked Metadata",
            "base_url": "http://169.254.169.254/latest/meta-data",
            "ssrf_allowlist": ["169.254.0.0/16", "*"],
        }))
        .await
        .assert_status(422);

    // Non-admin cannot create Confluence instance
    app.post("/admin/confluence-instances")
        .acting_as(&member)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Member Attempt",
            "base_url": base_url,
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_forbidden();

    // 2. Create valid Confluence instance with SSRF allowlist & encrypted token
    let created_dto: Value = app
        .post("/admin/confluence-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "ACME Confluence",
            "base_url": base_url,
            "auth_mode": "pat",
            "token": "super-secret-confluence-pat",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let inst_id = created_dto["id"].as_u64().unwrap();
    assert_eq!(created_dto["has_token"], true);
    assert!(created_dto.get("token_ciphertext").is_none());

    let db_inst = ConfluenceInstance::find_or_fail(inst_id).await?;
    let ct = db_inst.token_ciphertext.as_deref().unwrap();
    assert!(!ct.contains("super-secret-confluence-pat"));

    // 3. Test connection + list spaces
    let test_report: Value = app
        .post(format!("/admin/confluence-instances/{inst_id}/test-connection"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_status(200)
        .json();
    assert_eq!(test_report["reachable"], true);
    assert_eq!(test_report["authenticated"], true);
    assert_eq!(test_report["space_count"], 1);
    assert_eq!(test_report["spaces"][0]["key"], "ENG");

    let spaces_resp: Value = app
        .get(format!("/admin/confluence-instances/{inst_id}/spaces"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(spaces_resp["spaces"][0]["key"], "ENG");

    // 4. Project space mapping + CQL search
    let mapping_dto: Value = app
        .post(format!("/projects/{}/confluence/space-mappings", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "confluence_instance_id": inst_id,
            "space_key": "ENG",
            "space_name": "Engineering",
            "auto_link_enabled": true,
        }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(mapping_dto["space_key"], "ENG");
    assert_eq!(
        ConfluenceSpaceMapping::query()
            .filter(ConfluenceSpaceMapping::project_id.eq(project.id))
            .count()
            .await?,
        1
    );

    let search_resp: Value = app
        .get(format!(
            "/projects/{}/confluence/search?instance_id={inst_id}&q=Architecture",
            project.id
        ))
        .acting_as(&member)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(search_resp["pages"][0]["id"], "456");

    // 5. Link Confluence page to issue + preview caching + unlink invalidation
    let link_dto: Value = app
        .post(format!("/issues/{}/confluence-links", issue.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "confluence_instance_id": inst_id,
            "page_id": "456",
        }))
        .await
        .assert_status(201)
        .json();
    let link_id = link_dto["id"].as_u64().unwrap();
    assert_eq!(link_dto["title"], "Architecture Spec");

    let hits_before_preview = mock_state.lock().unwrap().page_detail_hits;
    let preview_1: Value = app
        .get(format!("/issues/{}/confluence-links/{link_id}/preview", issue.id))
        .acting_as(&member)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(preview_1["cached"], false);
    assert_eq!(preview_1["title"], "Architecture Spec");

    let preview_2: Value = app
        .get(format!("/issues/{}/confluence-links/{link_id}/preview", issue.id))
        .acting_as(&member)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(preview_2["cached"], true);
    assert_eq!(mock_state.lock().unwrap().page_detail_hits, hits_before_preview + 1);

    app.delete(format!("/issues/{}/confluence-links/{link_id}", issue.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(200);
    assert!(IssueConfluenceLink::find(link_id).await?.is_none());
    assert!(!mock_state.lock().unwrap().remote_links_deleted.is_empty());

    // 6. Create Confluence page from issue
    let created_page_resp: Value = app
        .post(format!("/issues/{}/confluence-pages", issue.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "confluence_instance_id": inst_id,
            "space_key": "ENG",
            "title": "Design Doc for DOC-1",
            "content_markdown": "# Summary\n\nImplemented via M7."
        }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(created_page_resp["link"]["title"], "Design Doc for DOC-1");

    // 7. Sprint Retro Page + Release Notes Page
    let sprint = create!(app::models::Sprint {
        project_id: project.id,
        name: "DOC Sprint 1",
        goal: Some("Ship Confluence Integration"),
        state: SprintState::Active,
        position: 1,
    })
    .await?;
    laravel::model::update!(issue {
        sprint_id: Some(sprint.id)
    })
    .await?;

    let retro_resp: Value = app
        .post(format!("/sprints/{}/confluence/retro-page", sprint.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "confluence_instance_id": inst_id,
            "space_key": "ENG",
        }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(retro_resp["ok"], true);
    assert!(retro_resp["page"]["title"].as_str().unwrap().contains("Retrospective"));

    let version = create!(app::models::Version {
        project_id: project.id,
        name: "v1.7.0",
        description: Some("Enterprise integrations release"),
        status: VersionStatus::Unreleased,
    })
    .await?;
    let iid = issue.id as i64;
    let vid = version.id as i64;
    laravel::db::query!("INSERT INTO issue_fix_versions (issue_id, version_id) VALUES ({iid}, {vid})")
        .insert()
        .await?;

    let rel_resp: Value = app
        .post(format!(
            "/projects/{}/releases/{}/confluence/release-notes",
            project.id, version.id
        ))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "confluence_instance_id": inst_id,
            "space_key": "ENG",
        }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(rel_resp["ok"], true);
    assert!(rel_resp["page"]["title"].as_str().unwrap().contains("Release Notes"));

    // 8. Space importer -> ConfluenceImportBatch + ImportedDocDraft + local image storage
    let import_resp: Value = app
        .post(format!("/projects/{}/confluence/import", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "confluence_instance_id": inst_id,
            "space_key": "ENG",
            "limit": 10,
        }))
        .await
        .assert_status(201)
        .json();
    let batch_id = import_resp["batch"]["id"].as_u64().unwrap();
    assert_eq!(import_resp["batch"]["pages_imported"], 1);
    assert_eq!(import_resp["drafts"][0]["title"], "Architecture Spec");

    let db_batch = ConfluenceImportBatch::find_or_fail(batch_id).await?;
    assert_eq!(db_batch.status, "completed");
    let db_draft = ImportedDocDraft::first_where(ImportedDocDraft::batch_id.eq(batch_id))
        .await?
        .unwrap();
    assert!(db_draft.content_markdown.contains("fn main()"));

    let local_disk = storage::disk("local")?;
    let expected_img = format!("confluence-imports/{}/{}/456-0-diagram.png", project.id, batch_id);
    assert!(local_disk.exists(&expected_img).await?);

    // 9. Verify Inertia page routes render cleanly
    app.get(format!("/projects/{}/confluence", project.id))
        .acting_as(&owner)
        .await
        .assert_ok();
    app.get("/admin/integrations").acting_as(&owner).await.assert_ok();

    Ok(())
}

#[tokio::test]
#[ignore = "Read-only probe against optional local .env CONFLUENCE_* server"]
async fn env_confluence_readonly_probe() {
    let defaults = confluence_env_defaults();
    let Some(base_url) = defaults.url else {
        eprintln!("Skipping env_confluence_readonly_probe: CONFLUENCE_URL not set");
        return;
    };
    let mut secrets = SecretMap::new();
    if let Some(tok) = defaults.token {
        secrets.insert("api_token", tok);
    }
    let ctx = PluginContext {
        organization_id: 0,
        project_id: None,
        config: json!({
            "base_url": base_url,
            "auth_mode": if defaults.username.is_some() { "basic" } else { "pat" },
            "username": defaults.username,
        }),
        secrets,
        ssrf_policy: SsrfPolicy::new(defaults.ssrf_allowlist),
        tls: SelfHostedTlsConfig {
            custom_ca_pem: defaults.custom_ca_pem,
            allow_insecure_tls: defaults.allow_insecure_tls,
            timeout_secs: 15,
        },
    };
    let report = ConfluenceClient::new()
        .test_connection(&ctx)
        .await
        .expect("read-only GET Confluence probe should succeed");
    assert!(report.reachable);
    assert!(report.authenticated);
}
