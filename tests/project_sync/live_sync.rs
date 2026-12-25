use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::sync::collaboration::{
    self,
    live::{OutboundChange, Writer},
};
use app::actions::sync::wizard::Actor;
use app::models::{
    Comment, DefaultAssignee, Issue, IssueType, Page, PermissionScheme, Priority, Project, ProjectTemplate, Status,
    User,
};
use async_trait::async_trait;
use integration_sync::{Field, Key, Node, Timestamp, Visibility};
use laravel::db;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct MockRedmineState {
    subject: String,
    status_id: i64,
    lock_version: i64,
    updated_on: String,
    journals: Vec<Value>,
    puts: Vec<Value>,
}

struct MockRedmineServer {
    origin: String,
    state: Arc<Mutex<MockRedmineState>>,
    handle: tokio::task::JoinHandle<()>,
}

impl Drop for MockRedmineServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

impl MockRedmineServer {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let origin = format!("http://127.0.0.1:{port}");
        let state = Arc::new(Mutex::new(MockRedmineState {
            subject: "Redmine Core Feature".into(),
            status_id: 1,
            lock_version: 1,
            updated_on: "2026-12-15T10:00:00.000000Z".into(),
            journals: vec![json!({
                "id": 100,
                "user": { "id": 10, "name": "Alice Redmine" },
                "notes": "Initial Redmine discussion",
                "private_notes": false,
                "created_on": "2026-12-15T09:30:00.000000Z"
            })],
            puts: Vec::new(),
        }));
        let shared = state.clone();
        let handle = tokio::spawn(async move {
            // Minimal valid 1x1 PNG bytes
            let png_bytes: &'static [u8] = &[
                0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00,
                0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00,
                0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01,
                0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
            ];
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let shared = shared.clone();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    let Ok(n) = stream.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first = req.lines().next().unwrap_or("");
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or("GET");
                    let full_path = parts.next().unwrap_or("/");
                    let path = full_path.split('?').next().unwrap_or(full_path);
                    let body_str = req.split("\r\n\r\n").nth(1).unwrap_or("");

                    if method == "PUT" && path == "/issues/501.json" {
                        let parsed: Value = serde_json::from_str(body_str).unwrap_or(json!({}));
                        let conflict = {
                            let mut st = shared.lock().unwrap();
                            let req_lv = parsed.pointer("/issue/lock_version").and_then(Value::as_i64);
                            if let Some(lv) = req_lv
                                && lv != st.lock_version
                            {
                                true
                            } else {
                                if let Some(subj) = parsed.pointer("/issue/subject").and_then(Value::as_str) {
                                    st.subject = subj.to_owned();
                                }
                                if let Some(status_id) = parsed.pointer("/issue/status_id").and_then(Value::as_i64) {
                                    st.status_id = status_id;
                                }
                                if let Some(notes) = parsed.pointer("/issue/notes").and_then(Value::as_str) {
                                    let next_id =
                                        st.journals.iter().filter_map(|j| j["id"].as_i64()).max().unwrap_or(100) + 1;
                                    st.journals.push(json!({
                                        "id": next_id,
                                        "user": { "id": 10, "name": "Alice Redmine" },
                                        "notes": notes,
                                        "private_notes": false,
                                        "created_on": "2026-12-15T11:00:00.000000Z"
                                    }));
                                }
                                st.lock_version += 1;
                                st.updated_on = "2026-12-15T11:05:00.000000Z".into();
                                st.puts.push(parsed);
                                false
                            }
                        };
                        let resp = if conflict {
                            "HTTP/1.1 409 Conflict\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        } else {
                            "HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        };
                        let _ = stream.write_all(resp.as_bytes()).await;
                        return;
                    }

                    if method == "GET" && path == "/attachments/download/901/spec.png" {
                        let header = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            png_bytes.len()
                        );
                        let _ = stream.write_all(header.as_bytes()).await;
                        let _ = stream.write_all(png_bytes).await;
                        return;
                    }

                    let body_json: Value = match path {
                        "/users/current.json" => json!({ "user": { "id": 10, "login": "alice" } }),
                        "/projects.json" => json!({
                            "projects": [
                                { "id": 7, "name": "Alpha Root", "is_public": true },
                                { "id": 8, "name": "Alpha Sub", "parent": { "id": 7 }, "is_public": true }
                            ],
                            "total_count": 2,
                            "offset": 0,
                            "limit": 100
                        }),
                        "/trackers.json" => json!({ "trackers": [{ "id": 1, "name": "Task" }] }),
                        "/issue_statuses.json" => json!({
                            "issue_statuses": [
                                { "id": 1, "name": "New" },
                                { "id": 2, "name": "In Progress" }
                            ]
                        }),
                        "/issues.json" => {
                            let st = shared.lock().unwrap();
                            let project_is_7 = full_path.contains("project_id=7");
                            let items = if project_is_7 {
                                vec![
                                    json!({
                                        "id": 501,
                                        "project": { "id": 7, "name": "Alpha Root" },
                                        "tracker": { "id": 1, "name": "Task" },
                                        "status": { "id": st.status_id, "name": if st.status_id == 1 { "New" } else { "In Progress" } },
                                        "priority": { "id": 2, "name": "Normal" },
                                        "author": { "id": 10, "name": "Alice Redmine" },
                                        "subject": st.subject,
                                        "done_ratio": 40,
                                        "estimated_hours": 4.0,
                                        "created_on": "2026-12-15T09:00:00.000000Z",
                                        "updated_on": st.updated_on
                                    }),
                                    json!({
                                        "id": 502,
                                        "project": { "id": 7, "name": "Alpha Root" },
                                        "tracker": { "id": 1, "name": "Task" },
                                        "status": { "id": 1, "name": "New" },
                                        "priority": { "id": 2, "name": "Normal" },
                                        "author": { "id": 10, "name": "Alice Redmine" },
                                        "subject": "Downstream Task",
                                        "done_ratio": 0,
                                        "created_on": "2026-12-15T09:10:00.000000Z",
                                        "updated_on": "2026-12-15T09:10:00.000000Z"
                                    }),
                                ]
                            } else {
                                vec![]
                            };
                            json!({ "issues": items, "total_count": items.len(), "offset": 0, "limit": 100 })
                        }
                        "/issues/501.json" => {
                            let st = shared.lock().unwrap();
                            json!({
                                "issue": {
                                    "id": 501,
                                    "project": { "id": 7, "name": "Alpha Root" },
                                    "tracker": { "id": 1, "name": "Task" },
                                    "status": { "id": st.status_id, "name": if st.status_id == 1 { "New" } else { "In Progress" } },
                                    "priority": { "id": 2, "name": "Normal" },
                                    "author": { "id": 10, "name": "Alice Redmine" },
                                    "subject": st.subject,
                                    "description": "Detailed Redmine issue description",
                                    "done_ratio": 40,
                                    "estimated_hours": 4.0,
                                    "lock_version": st.lock_version,
                                    "created_on": "2026-12-15T09:00:00.000000Z",
                                    "updated_on": st.updated_on,
                                    "journals": st.journals,
                                    "relations": [{
                                        "id": 301,
                                        "issue_id": 501,
                                        "issue_to_id": 502,
                                        "relation_type": "precedes",
                                        "delay": 3
                                    }],
                                    "attachments": [{
                                        "id": 901,
                                        "filename": "spec.png",
                                        "filesize": png_bytes.len(),
                                        "content_type": "image/png",
                                        "content_url": "/attachments/download/901/spec.png"
                                    }]
                                }
                            })
                        }
                        "/issues/502.json" => json!({
                            "issue": {
                                "id": 502,
                                "project": { "id": 7, "name": "Alpha Root" },
                                "tracker": { "id": 1, "name": "Task" },
                                "status": { "id": 1, "name": "New" },
                                "priority": { "id": 2, "name": "Normal" },
                                "author": { "id": 10, "name": "Alice Redmine" },
                                "subject": "Downstream Task",
                                "lock_version": 1,
                                "created_on": "2026-12-15T09:10:00.000000Z",
                                "updated_on": "2026-12-15T09:10:00.000000Z",
                                "journals": [],
                                "relations": [],
                                "attachments": []
                            }
                        }),
                        "/projects/7/wiki/index.json" => json!({
                            "wiki_pages": [
                                { "title": "Architecture" },
                                { "title": "Runbook" }
                            ]
                        }),
                        "/projects/7/wiki/Architecture.json" => json!({
                            "wiki_page": {
                                "title": "Architecture",
                                "text": "Root architecture doc referencing #501",
                                "author": { "id": 10, "name": "Alice Redmine" },
                                "updated_on": "2026-12-15T09:20:00.000000Z"
                            }
                        }),
                        "/projects/7/wiki/Runbook.json" => json!({
                            "wiki_page": {
                                "title": "Runbook",
                                "parent": { "title": "Architecture" },
                                "text": "Child runbook instructions",
                                "author": { "id": 10, "name": "Alice Redmine" },
                                "updated_on": "2026-12-15T09:25:00.000000Z"
                            }
                        }),
                        "/time_entries.json" => json!({
                            "time_entries": [{
                                "id": 701,
                                "project": { "id": 7, "name": "Alpha Root" },
                                "issue": { "id": 501 },
                                "user": { "id": 10, "name": "Alice Redmine" },
                                "activity": { "id": 9, "name": "Development" },
                                "hours": 2.5,
                                "comments": "Implemented sync adapter",
                                "spent_on": "2026-12-15"
                            }],
                            "total_count": 1,
                            "offset": 0,
                            "limit": 100
                        }),
                        _ => {
                            let resp = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                            let _ = stream.write_all(resp.as_bytes()).await;
                            return;
                        }
                    };
                    let bytes = body_json.to_string().into_bytes();
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Redmine-Version: 6.1.7\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    let _ = stream.write_all(header.as_bytes()).await;
                    let _ = stream.write_all(&bytes).await;
                });
            }
        });
        Self { origin, state, handle }
    }
}

async fn install_sync_app(owner: &User, org_id: u64, provider: &str) -> laravel::Result<i64> {
    let actor = Actor {
        user: owner.id as i64,
        org: org_id as i64,
    };
    super::sync_apps::grant(actor, provider, None).await
}

#[laravel::test]
async fn live_redmine_deep_import_extras_and_bidirectional_sync() -> laravel::Result<()> {
    let mock = MockRedmineServer::start().await;
    let app = app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .with_env("REDMINE_HTTP_ORIGINS", &mock.origin)
        .with_env("REDMINE_PRIVATE_ORIGINS", &mock.origin)
        .create();

    app.scope(async || {
        let owner = User::factory().create().await?;
        let org = create_organization_with_defaults(&owner, "Live Redmine Org", None).await?;
        let installation = install_sync_app(&owner, org.id, "redmine").await?;

        // 1. Connect & discover real HTTP Redmine server
        let connected: Value = app
            .post("/admin/sync/redmine/connections")
            .acting_as(&owner)
            .json(json!({
                "installation": installation,
                "base_url": mock.origin,
                "auth_type": "api_key",
                "password": "real-redmine-api-key",
                "acknowledge_http": true
            }))
            .await
            .assert_ok()
            .json();
        let conn_id = connected["connection_id"].as_i64().unwrap();

        // 2. Approve project #7 and run scan
        app.post(format!("/admin/sync/redmine/{conn_id}/approve"))
            .acting_as(&owner)
            .json(json!({ "project_ids": [7], "scheduled": false }))
            .await
            .assert_ok();
        let scanned: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/scan"))
            .acting_as(&owner)
            .await
            .assert_ok()
            .json();
        assert_eq!(scanned["state"], "complete");

        // 3. Create target project and import staged issues (verifying idempotency & delay_days)
        let target_proj: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
            .acting_as(&owner)
            .json(json!({ "key": "ALPHA", "name": "Alpha Compasify", "template": "scrum" }))
            .await
            .assert_ok()
            .json();
        let target_pid = target_proj["id"].as_i64().unwrap();

        let opts: Value = app
            .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
            .acting_as(&owner)
            .await
            .assert_ok()
            .json();
        let task_type_id = opts["targets"]["issue_types"][0]["id"].as_i64().unwrap();
        let statuses = opts["targets"]["statuses"].as_array().unwrap();
        let status_todo = statuses[0]["id"].as_i64().unwrap();
        let status_prog = statuses
            .iter()
            .find(|s| s["id"].as_i64() != Some(status_todo))
            .unwrap()["id"]
            .as_i64()
            .unwrap();
        let priority_id = opts["targets"]["priorities"][0]["id"].as_i64().unwrap();

        let mapping = json!({
            "projects": { "7": target_pid },
            "trackers": { "1": task_type_id },
            "statuses": { "1": status_todo, "2": status_prog },
            "priorities": { "2": priority_id },
            "users": { "10": owner.id }
        });
        let preview: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
            .acting_as(&owner)
            .json(json!({ "mapping": mapping }))
            .await
            .assert_ok()
            .json();
        let seal = preview["seal"].as_str().unwrap().to_owned();

        let applied: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
            .acting_as(&owner)
            .json(json!({ "mapping": mapping, "seal": seal }))
            .await
            .assert_ok()
            .json();
        assert_eq!(applied["created"], 2);
        assert_eq!(applied["links_imported"], 1);

        // Verify delay_days = 3 preserved on precedes link
        let delay: i32 = db::query!("SELECT delay_days FROM issue_links WHERE link_type = 'precedes' LIMIT 1")
            .scalar::<i32>()
            .await?
            .unwrap();
        assert_eq!(delay, 3);

        // Re-applying creates 0 duplicates
        let preview2: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
            .acting_as(&owner)
            .json(json!({ "mapping": mapping }))
            .await
            .assert_ok()
            .json();
        let applied2: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
            .acting_as(&owner)
            .json(json!({ "mapping": mapping, "seal": preview2["seal"] }))
            .await
            .assert_ok()
            .json();
        assert_eq!(applied2["created"], 0);
        assert_eq!(applied2["skipped"], 2);

        // 4. Import extras (Wiki -> M8 Native Docs, Time Entries -> Worklogs, Attachments -> FileStorage)
        let extras: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/import/extras"))
            .acting_as(&owner)
            .json(json!({ "mapping": mapping }))
            .await
            .assert_ok()
            .json();
        assert_eq!(extras["wiki_pages_imported"], 2);
        assert_eq!(extras["time_entries_imported"], 1);
        assert_eq!(extras["attachments_imported"], 1);

        // Verify Wiki parent-child hierarchy in Native Docs
        let child_page = Page::first_where(Page::organization_id.eq(org.id) & Page::title.eq("Runbook"))
            .await?
            .unwrap();
        let parent_page = Page::first_where(Page::organization_id.eq(org.id) & Page::title.eq("Architecture"))
            .await?
            .unwrap();
        assert_eq!(child_page.parent_id, Some(parent_page.id));

        // Re-running import_extras is 100% idempotent
        let extras2: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/import/extras"))
            .acting_as(&owner)
            .json(json!({ "mapping": mapping }))
            .await
            .assert_ok()
            .json();
        assert_eq!(extras2["wiki_pages_imported"], 0);
        assert_eq!(extras2["time_entries_imported"], 0);
        assert_eq!(extras2["attachments_imported"], 0);

        // Verify legacy redirect route resolves Redmine #501 to Compasify issue
        let redirect_resp = app
            .get(format!("/legacy/redmine/{conn_id}/issues/501"))
            .acting_as(&owner)
            .await;
        assert!(matches!(redirect_resp.status().as_u16(), 302 | 303 | 307));

        // 5. Enable Live Bi-Directional Sync and test push, pull, conflict queue, and comments
        let live_status: Value = app
            .get(format!("/admin/sync/redmine/{conn_id}/conflicts"))
            .acting_as(&owner)
            .await
            .assert_ok()
            .json();
        assert_eq!(live_status["available"], true);
        assert_eq!(live_status["transport"], "live");

        let enabled: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/mode"))
            .acting_as(&owner)
            .json(json!({
                "mode": "bidirectional",
                "strategy": "queue",
                "generation": live_status["generation"]
            }))
            .await
            .assert_ok()
            .json();
        assert_eq!(enabled["mode"], "bidirectional");
        let generation_str = enabled["generation"].as_str().unwrap().to_owned();

        // Local subject edit + new comment -> pushed via PUT /issues/501.json
        let issue_501_id: i64 = db::query!(
            "SELECT issue_id FROM sync_issue_origins WHERE connection_id = {conn_id} AND source_id = '501'"
        )
        .scalar::<i64>()
        .await?
        .unwrap();
        let mut issue = Issue::find_or_fail(issue_501_id as u64).await?;
        update!(issue { summary: "Updated From Compasify" }).await?;
        create!(Comment {
            issue_id: issue.id,
            author_id: owner.id,
            body_json: json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Outbound note from Compasify"}]}]}),
            body_text: "Outbound note from Compasify",
        })
        .await?;
        create!(Comment {
            issue_id: issue.id,
            author_id: owner.id,
            body_json: json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Internal only"}]}]}),
            body_text: "Internal only",
            is_internal: true,
        })
        .await?;

        app.post(format!("/admin/sync/redmine/{conn_id}/cycle"))
            .acting_as(&owner)
            .json(json!({ "generation": generation_str }))
            .await
            .assert_ok();

        {
            let st = mock.state.lock().unwrap();
            assert_eq!(st.subject, "Updated From Compasify");
            assert!(st.puts.len() >= 2);
            let sent = json!(st.puts).to_string();
            assert!(sent.contains("Outbound note from Compasify"));
            assert!(!sent.contains("Internal only"), "internal comments must stay in Compasify");
        }

        // Second cycle must NOT echo back our outbound comment
        let comment_count_before = Comment::query().filter(Comment::issue_id.eq(issue.id)).count().await?;
        app.post(format!("/admin/sync/redmine/{conn_id}/cycle"))
            .acting_as(&owner)
            .json(json!({ "generation": generation_str }))
            .await
            .assert_ok();
        let comment_count_after = Comment::query().filter(Comment::issue_id.eq(issue.id)).count().await?;
        assert_eq!(comment_count_before, comment_count_after);

        // Simultaneous remote + local edit -> queued conflict -> resolve choosing Compasify
        {
            let mut st = mock.state.lock().unwrap();
            st.subject = "Edited On Redmine".into();
            st.lock_version += 1;
        }
        let mut issue = Issue::find_or_fail(issue_501_id as u64).await?;
        update!(issue { summary: "Edited On Compasify" }).await?;

        let after_conflict: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/cycle"))
            .acting_as(&owner)
            .json(json!({ "generation": generation_str }))
            .await
            .assert_ok()
            .json();
        let conflicts = after_conflict["conflicts"].as_array().unwrap();
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0]["field"], "subject");
        assert_eq!(conflicts[0]["source"], "Edited On Redmine");
        assert_eq!(conflicts[0]["local"], "Edited On Compasify");

        let resolved: Value = app
            .post(format!("/admin/sync/redmine/{conn_id}/resolve"))
            .acting_as(&owner)
            .json(json!({
                "id": conflicts[0]["id"],
                "seal": conflicts[0]["seal"],
                "choice": "compasify",
                "generation": generation_str
            }))
            .await
            .assert_ok()
            .json();
        assert_eq!(resolved["conflicts"].as_array().unwrap().len(), 0);
        assert_eq!(mock.state.lock().unwrap().subject, "Edited On Compasify");

        Ok(())
    })
    .await
}

struct RecordingWriter {
    pushes: Mutex<Vec<(String, OutboundChange)>>,
}

#[async_trait]
impl Writer for RecordingWriter {
    async fn push(
        &self,
        _gate: &collaboration::Fence<'_>,
        source_id: &str,
        change: &OutboundChange,
    ) -> laravel::Result<()> {
        self.pushes.lock().unwrap().push((source_id.to_owned(), change.clone()));
        Ok(())
    }
}

struct StubLinearReader {
    nodes: Vec<Node>,
}

#[async_trait]
impl collaboration::Reader for StubLinearReader {
    async fn read(&self, _gate: &collaboration::Fence<'_>) -> laravel::Result<integration_sync::Page> {
        Ok(integration_sync::Page {
            nodes: self.nodes.clone(),
            edges: vec![],
            complete: true,
            next_cursor: None,
            unresolved: vec![],
        })
    }
}

#[laravel::test]
async fn db_connector_profiles_and_collaboration_bidirectional_sync() -> laravel::Result<()> {
    let app = app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .create();

    app.scope(async || {
        let owner = User::factory().create().await?;
        let org = create_organization_with_defaults(&owner, "Collab Profiles Org", None).await?;
        let scheme = PermissionScheme::first_where(
            PermissionScheme::organization_id.eq(org.id) & PermissionScheme::is_default.eq(true),
        )
        .await?
        .unwrap();
        let project = create!(Project {
            organization_id: org.id,
            key: "LINP",
            name: "Linear Target",
            template: ProjectTemplate::Scrum,
            default_assignee: DefaultAssignee::Unassigned,
            avatar_color: "#0C66E4",
            permission_scheme_id: scheme.id,
        })
        .await?;

        let _ = install_sync_app(&owner, org.id, "linear").await?;

        let task_type = IssueType::first_where(
            IssueType::organization_id.eq(org.id) & IssueType::hierarchy_level.eq(1),
        )
        .await?
        .unwrap();
        let epic_type = IssueType::first_where(
            IssueType::organization_id.eq(org.id) & IssueType::hierarchy_level.eq(2),
        )
        .await?
        .unwrap();
        let priority = Priority::first_where(Priority::organization_id.eq(org.id))
            .await?
            .unwrap();
        let statuses = Status::query()
            .filter(Status::organization_id.eq(org.id))
            .order_by(Status::id.asc())
            .get()
            .await?;
        let st_open = statuses[0].id as i64;
        let st_done = statuses[1].id as i64;

        let token_secret = "lin_api_secret_token_value_123456";
        let created: Value = app
            .post("/admin/sync/profiles/linear")
            .acting_as(&owner)
            .json(json!({
                "alias": "eng-linear",
                "bidirectional_enabled": true,
                "conflict_strategy": "compasify_wins",
                "mapping": {
                    "project_id": project.id,
                    "tracker_id": task_type.id,
                    "epic_tracker_id": epic_type.id,
                    "priority_id": priority.id,
                    "statuses": { "state-open": st_open, "state-done": st_done },
                    "readers": [owner.id]
                },
                "settings": {
                    "workspace_id": "11111111-1111-1111-1111-111111111111",
                    "viewer_id": "22222222-2222-2222-2222-222222222222",
                    "team_ids": ["33333333-3333-3333-3333-333333333333"],
                    "token": token_secret
                }
            }))
            .await
            .assert_ok()
            .json();
        assert_eq!(created["alias"], "eng-linear");

        // Secret is encrypted at rest and never exposed in list response
        let list_safe: Value = app
            .get("/admin/sync/profiles/linear")
            .acting_as(&owner)
            .await
            .assert_ok()
            .json();
        assert!(!list_safe.to_string().contains(token_secret));
        let cipher: String = db::query!(
            "SELECT settings_cipher FROM sync_connector_profiles WHERE alias = 'eng-linear'"
        )
        .scalar::<String>()
        .await?
        .unwrap();
        assert!(!cipher.contains(token_secret));

        // DB profile automatically appears in `/admin/sync/catalog/linear`
        let sources: Value = app
            .get("/admin/sync/catalog/linear")
            .acting_as(&owner)
            .await
            .assert_ok()
            .json();
        let src_list = sources["sources"].as_array().unwrap();
        assert_eq!(src_list.len(), 1);
        assert_eq!(src_list[0]["alias"], "eng-linear");
        let binding = src_list[0]["binding"].as_str().unwrap().to_owned();

        // Run stubbed Linear import + enroll bi-directional sync + verify outbound push
        let actor = Actor {
            user: owner.id as i64,
            org: org.id as i64,
        };
        let profile = collaboration::Profile {
            alias: "eng-linear".into(),
            actor_id: actor.user,
            organization_id: actor.org,
            mapping: app::actions::sync::catalog::Mapping {
                project_id: project.id as i64,
                tracker_id: task_type.id as i64,
                epic_tracker_id: epic_type.id as i64,
                priority_id: priority.id as i64,
                statuses: BTreeMap::from([("state-open".into(), st_open), ("state-done".into(), st_done)]),
                readers: BTreeSet::from([actor.user]),
            },
            settings: json!({
                "workspace_id": "11111111-1111-1111-1111-111111111111",
                "viewer_id": "22222222-2222-2222-2222-222222222222",
                "team_ids": ["33333333-3333-3333-3333-333333333333"],
                "token": token_secret
            }),
        };
        let conn = profile.connect(actor, collaboration::Provider::Linear)?;
        let ts: Timestamp = "2026-12-15T12:00:00.000000Z".parse().unwrap();
        let reader = StubLinearReader {
            nodes: vec![Node {
                key: Key::global("issue", "LIN-101"),
                version: "v1".into(),
                updated_at: Some(ts),
                fields: BTreeMap::from([
                    ("summary".into(), Field::Text("Ship linear bi-directional sync".into())),
                    ("description".into(), Field::Text("Synced description body".into())),
                    ("epic".into(), Field::Bool(false)),
                    ("status".into(), Field::Text("state-open".into())),
                    ("archived_at".into(), Field::Null),
                    ("labels".into(), Field::Set(BTreeSet::from([Field::Text("backend".into())]))),
                ]),
                visibility: Visibility::Public,
            }],
        };
        let preview = conn.run(&reader, &binding, None).await?;
        let seal = preview["seal"].as_str().unwrap().to_owned();
        conn.run(&reader, &binding, Some(&seal)).await?;

        // Enroll and make local status + comment change, then push outbound
        let enrolled = conn.enroll_bidirectional().await?;
        assert_eq!(enrolled["enrolled"], 1);

        let mut issue = Issue::first_where(Issue::project_id.eq(project.id))
            .await?
            .unwrap();
        update!(issue { status_id: st_done as u64 }).await?;
        create!(Comment {
            issue_id: issue.id,
            author_id: owner.id,
            body_json: json!({"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Synced back to Linear"}]}]}),
            body_text: "Synced back to Linear",
        })
        .await?;

        let writer = RecordingWriter {
            pushes: Mutex::new(Vec::new()),
        };
        let remote_snap = BTreeMap::from([(
            "LIN-101".to_owned(),
            ("state-open".to_owned(), BTreeSet::from(["backend".to_owned()])),
        )]);
        let cycle = conn.sync_bidirectional(&writer, "compasify_wins", &remote_snap).await?;
        assert_eq!(cycle["pushed"], 1);
        {
            let recorded = writer.pushes.lock().unwrap();
            assert_eq!(recorded.len(), 1);
            assert_eq!(recorded[0].0, "LIN-101");
            assert_eq!(recorded[0].1.status.as_deref(), Some("state-done"));
            assert_eq!(recorded[0].1.comment.as_deref(), Some("Synced back to Linear"));
        }

        // Delete DB profile cleanly
        app.delete("/admin/sync/profiles/linear/eng-linear")
            .acting_as(&owner)
            .await
            .assert_ok();
        Ok(())
    })
    .await
}
