//! End-to-end HTTP integration tests for the staged Redmine importer
//! (`import_options`, `create_import_project`, `create_import_issue_type`,
//! `create_import_status`, `import_preview`, and `import_apply`).
use super::sync_apps::{change, grant};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::sync::wizard::Actor;
use app::models::{OrgRole, OrganizationMember, User};
use laravel::{db, model::create, testing::prelude::*};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct StagedServer {
    app: Application,
    url: String,
    listener: tokio::task::JoinHandle<()>,
}

impl Drop for StagedServer {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

impl StagedServer {
    async fn start() -> Self {
        let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", socket.local_addr().unwrap());
        let app = app::testing::configure()
            .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
            .with_env("REDMINE_HTTP_ORIGINS", &url)
            .with_env("REDMINE_PRIVATE_ORIGINS", &url)
            .create();

        let updated = "2026-02-01T10:00:00Z";
        let listener = tokio::spawn(async move {
            loop {
                let (mut stream, _) = socket.accept().await.unwrap();
                let mut headers = vec![];
                while !headers.ends_with(b"\r\n\r\n") {
                    headers.push(stream.read_u8().await.unwrap());
                }
                let request = String::from_utf8(headers).unwrap();
                assert!(request.starts_with("GET "));
                let path = request.split_whitespace().nth(1).unwrap().split('?').next().unwrap();

                let issue_501 = json!({
                    "id": 501,
                    "project": { "id": 77, "name": "ACME Platform" },
                    "tracker": { "id": 1, "name": "Bug" },
                    "status": { "id": 1, "name": "New" },
                    "priority": { "id": 4, "name": "High" },
                    "author": { "id": 10, "name": "mau.tv" },
                    "assigned_to": { "id": 11, "name": "bob@example.com" },
                    "subject": "Parent outage",
                    "description": "Investigating root cause",
                    "start_date": "2026-01-01",
                    "due_date": "2026-01-10",
                    "estimated_hours": 4.5,
                    "updated_on": updated,
                    "journals": [
                        {
                            "id": 1001,
                            "user": { "id": 10, "name": "mau.tv" },
                            "notes": "Initial triage complete",
                            "private_notes": false,
                            "created_on": "2026-02-01T08:00:00Z"
                        },
                        {
                            "id": 1002,
                            "user": { "id": 12, "name": "External Reviewer" },
                            "notes": "Confirmed on staging",
                            "private_notes": false,
                            "created_on": "2026-02-01T09:00:00Z"
                        },
                        {
                            "id": 1003,
                            "user": { "id": 10, "name": "mau.tv" },
                            "notes": "Internal secret note",
                            "private_notes": true,
                            "created_on": "2026-02-01T09:15:00Z"
                        },
                        {
                            "id": 1004,
                            "user": { "id": 10, "name": "mau.tv" },
                            "notes": "   ",
                            "private_notes": false,
                            "created_on": "2026-02-01T09:20:00Z"
                        }
                    ],
                    "relations": [
                        {
                            "id": 9,
                            "issue_id": 501,
                            "issue_to_id": 502,
                            "relation_type": "blocks",
                            "delay": null
                        }
                    ]
                });

                let issue_502 = json!({
                    "id": 502,
                    "project": { "id": 77, "name": "ACME Platform" },
                    "tracker": { "id": 2, "name": "Support" },
                    "status": { "id": 2, "name": "Feedback" },
                    "priority": { "id": 5, "name": "Urgent" },
                    "author": { "id": 12, "name": "External Reviewer" },
                    "assigned_to": { "id": 10, "name": "mau.tv" },
                    "parent": { "id": 501 },
                    "subject": "Child follow-up",
                    "description": "Sub-item details",
                    "updated_on": updated,
                    "journals": [
                        {
                            "id": 1005,
                            "user": { "id": 11, "name": "bob@example.com" },
                            "notes": "Child check",
                            "private_notes": false,
                            "created_on": "2026-02-01T09:30:00Z"
                        }
                    ],
                    "relations": []
                });

                let body = match path {
                    "/users/current.json" => json!({"user": {"id": 9, "mail": "redmine-reader@example.invalid"}}),
                    "/projects.json" => json!({
                        "total_count": 1,
                        "limit": 100,
                        "offset": 0,
                        "projects": [{"id": 77, "name": "ACME Platform", "is_public": true}]
                    }),
                    "/trackers.json" => json!({"trackers": []}),
                    "/issue_statuses.json" => json!({"issue_statuses": []}),
                    "/issues.json" => json!({
                        "total_count": 2,
                        "limit": 100,
                        "offset": 0,
                        "issues": [issue_501, issue_502]
                    }),
                    "/issues/501.json" => json!({"issue": issue_501}),
                    "/issues/502.json" => json!({"issue": issue_502}),
                    _ => panic!("unexpected staged fixture endpoint: {path}"),
                }
                .to_string();

                let response = format!(
                    "HTTP/1.1 200 OK\r\nX-Redmine-Version: 6.1.7\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
            }
        });

        Self { app, url, listener }
    }

    async fn connect_and_scan(&self, owner: &User, installation: i64) -> i64 {
        let connected: Value = self
            .app
            .post("/admin/sync/redmine/connections")
            .acting_as(owner)
            .json(json!({
                "installation": installation,
                "base_url": self.url,
                "auth_type": "api_key",
                "password": "fixture-key",
                "acknowledge_http": true
            }))
            .await
            .assert_ok()
            .json();
        let conn_id = connected["connection_id"].as_i64().unwrap();

        self.app
            .post(format!("/admin/sync/redmine/{conn_id}/approve"))
            .acting_as(owner)
            .json(json!({"project_ids": [77], "scheduled": false}))
            .await
            .assert_ok();

        let scanned: Value = self
            .app
            .post(format!("/admin/sync/redmine/{conn_id}/scan"))
            .acting_as(owner)
            .json(json!({}))
            .await
            .assert_ok()
            .json();
        assert_eq!(scanned["state"], "complete", "{scanned}");
        conn_id
    }
}

#[laravel::test]
async fn staged_import_options_create_project_many_to_one_preview_apply_and_idempotent_reapply() -> laravel::Result<()>
{
    let s = StagedServer::start().await;
    s.app
        .scope(async || {
            let owner = User::factory().create().await?;
            let org = create_organization_with_defaults(&owner, "Staged Import Org", None)
                .await?
                .id as i64;
            let actor = Actor {
                user: owner.id as i64,
                org,
            };

            let hieu = create!(User::factory() {
                name: "Tran Van Mau",
            })
            .await?;
            create!(OrganizationMember {
                organization_id: org as u64,
                user_id: hieu.id,
                role: OrgRole::Member,
                joined_at: laravel::now(),
            })
            .await?;
            let hieu_id = hieu.id as i64;
            db::query!(
                "INSERT INTO external_identities(organization_id,user_id,provider_type,provider_key,external_subject,external_username,last_synced_at,created_at,updated_at)
                 VALUES({org},{hieu_id},'ldap','corp','uid=mau.tv','mau.tv',now(),now(),now())"
            )
            .statement()
            .await?;

            let bob = create!(User::factory() {
                name: "Bob Builder",
                email: "bob@example.com",
            })
            .await?;
            create!(OrganizationMember {
                organization_id: org as u64,
                user_id: bob.id,
                role: OrgRole::Member,
                joined_at: laravel::now(),
            })
            .await?;

            let installation = grant(actor, "redmine", None).await?;
            let conn_id = s.connect_and_scan(&owner, installation).await;

            // 1. import_options returns source catalog, target metadata, and user suggestions
            let initial_opts: Value = s
                .app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            assert_eq!(initial_opts["source"]["total_issues"], 2);
            assert_eq!(initial_opts["source"]["detailed_issues"], 2);
            assert_eq!(initial_opts["source"]["already_imported"], 0);
            assert_eq!(initial_opts["source"]["trackers"].as_array().unwrap().len(), 2);
            assert_eq!(initial_opts["source"]["statuses"].as_array().unwrap().len(), 2);
            assert_eq!(initial_opts["source"]["priorities"].as_array().unwrap().len(), 2);
            assert_eq!(initial_opts["source"]["users"].as_array().unwrap().len(), 3);
            assert_eq!(initial_opts["suggested"]["users"]["10"], hieu.id);
            assert_eq!(initial_opts["suggested"]["users"]["11"], bob.id);
            assert!(initial_opts["suggested"]["users"].get("12").is_none());

            // 2. create_import_project validates key and creates target project
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
                .acting_as(&owner)
                .json(json!({"key": "A", "name": "Too short"}))
                .await
                .assert_status(422);

            let created_project: Value = s
                .app
                .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
                .acting_as(&owner)
                .json(json!({"key": "ACME", "name": "ACME Platform", "template": "scrum"}))
                .await
                .assert_ok()
                .json();
            assert_eq!(created_project["key"], "ACME");
            let target_project_id = created_project["id"].as_i64().unwrap();
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
                .acting_as(&owner)
                .json(json!({"key": "ACME", "name": "Duplicate Key"}))
                .await
                .assert_status(422);

            // 3. create_import_issue_type & create_import_status
            let created_type: Value = s
                .app
                .post(format!("/admin/sync/redmine/{conn_id}/import/issue-type"))
                .acting_as(&owner)
                .json(json!({"name": "Incident"}))
                .await
                .assert_ok()
                .json();
            let incident_type_id = created_type["id"].as_i64().unwrap();
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/issue-type"))
                .acting_as(&owner)
                .json(json!({"name": "Incident"}))
                .await
                .assert_status(422);

            let created_status: Value = s
                .app
                .post(format!("/admin/sync/redmine/{conn_id}/import/status"))
                .acting_as(&owner)
                .json(json!({
                    "name": "Triage",
                    "category": "in_progress",
                    "target_project_ids": [target_project_id]
                }))
                .await
                .assert_ok()
                .json();
            let triage_status_id = created_status["id"].as_i64().unwrap();
            assert_eq!(created_status["category"], "in_progress");

            // Re-fetching options now suggests the newly created ACME Platform project
            let refreshed_opts: Value = s
                .app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            assert_eq!(refreshed_opts["suggested"]["projects"]["77"], target_project_id);
            let priority_id = refreshed_opts["targets"]["priorities"][0]["id"].as_i64().unwrap();

            // 4. Incomplete mapping is rejected (missing tracker 2)
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({
                    "mapping": {
                        "projects": {"77": target_project_id},
                        "trackers": {"1": incident_type_id},
                        "statuses": {"1": triage_status_id, "2": triage_status_id},
                        "priorities": {"4": priority_id, "5": priority_id},
                        "users": {"10": hieu.id, "11": bob.id}
                    }
                }))
                .await
                .assert_status(422);

            // 5. Many-to-1 preview (2 trackers -> Incident, 2 statuses -> Triage, 2 priorities -> 1 priority)
            let mapping = json!({
                "projects": {"77": target_project_id},
                "trackers": {"1": incident_type_id, "2": incident_type_id},
                "statuses": {"1": triage_status_id, "2": triage_status_id},
                "priorities": {"4": priority_id, "5": priority_id},
                "users": {"10": hieu.id, "11": bob.id}
            });
            let preview: Value = s
                .app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": mapping}))
                .await
                .assert_ok()
                .json();
            assert_eq!(preview["total_issues"], 2);
            assert_eq!(preview["to_create"], 2);
            assert_eq!(preview["already_imported"], 0);
            assert_eq!(preview["pending_details"], 0);
            assert_eq!(preview["comments_available"], 3);
            assert_eq!(preview["relations_available"], 1);
            let seal = preview["seal"].as_str().unwrap().to_owned();

            // 6. Stale / mismatched seal is rejected with 409 without creating issues
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&owner)
                .json(json!({"mapping": mapping, "seal": "0".repeat(64)}))
                .await
                .assert_status(409);
            s.app.assert_database_empty("issues").await;

            // 7. Apply creates issues, parent-child wiring, public comments (skipping private/blank), and relations
            let applied: Value = s
                .app
                .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&owner)
                .json(json!({"mapping": mapping, "seal": seal}))
                .await
                .assert_ok()
                .json();
            assert_eq!(applied["created"], 2);
            assert_eq!(applied["skipped"], 0);
            assert_eq!(applied["comments_imported"], 3);
            assert_eq!(applied["links_imported"], 1);
            assert_eq!(applied["warnings"], json!([]));

            let local_501 = db::query!(
                "SELECT issue_id FROM sync_issue_origins WHERE connection_id={conn_id} AND source_id='501'"
            )
            .scalar::<i64>()
            .await?
            .unwrap();
            let local_502 = db::query!(
                "SELECT issue_id FROM sync_issue_origins WHERE connection_id={conn_id} AND source_id='502'"
            )
            .scalar::<i64>()
            .await?
            .unwrap();

            assert_eq!(
                db::query!("SELECT count(*) FROM issues WHERE project_id={target_project_id}")
                    .scalar::<i64>()
                    .await?,
                Some(2)
            );
            assert_eq!(
                db::query!("SELECT parent_id FROM issues WHERE id={local_502}")
                    .scalar::<Option<i64>>()
                    .await?
                    .flatten(),
                Some(local_501)
            );
            assert_eq!(
                db::query!(
                    "SELECT (issue_type_id,status_id,priority_id,reporter_id,assignee_id,original_estimate_minutes)::text
                     FROM issues WHERE id={local_501}"
                )
                .scalar::<String>()
                .await?,
                Some(format!(
                    "({incident_type_id},{triage_status_id},{priority_id},{},{},270)",
                    hieu.id, bob.id
                ))
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM comments WHERE issue_id={local_501}")
                    .scalar::<i64>()
                    .await?,
                Some(2)
            );
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM comments WHERE issue_id={local_501} AND body_text LIKE '%Internal secret note%'"
                )
                .scalar::<i64>()
                .await?,
                Some(0)
            );
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM comments WHERE issue_id={local_501} AND body_text LIKE '[Redmine · External Reviewer]%'"
                )
                .scalar::<i64>()
                .await?,
                Some(1)
            );
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM issue_links
                     WHERE source_issue_id={local_501} AND target_issue_id={local_502} AND link_type='blocks'"
                )
                .scalar::<i64>()
                .await?,
                Some(1)
            );
            assert_eq!(
                db::query!(
                    "SELECT issue_id FROM sync_redmine_issue_redirects WHERE connection_id={conn_id} AND source_id='501'"
                )
                .scalar::<i64>()
                .await?,
                Some(local_501)
            );

            // 8. Idempotent re-apply skips existing issues and does not duplicate comments or links
            let second_preview: Value = s
                .app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": mapping}))
                .await
                .assert_ok()
                .json();
            assert_eq!(second_preview["to_create"], 0);
            assert_eq!(second_preview["already_imported"], 2);

            let reapplied: Value = s
                .app
                .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&owner)
                .json(json!({"mapping": mapping, "seal": second_preview["seal"]}))
                .await
                .assert_ok()
                .json();
            assert_eq!(reapplied["created"], 0);
            assert_eq!(reapplied["skipped"], 2);
            assert_eq!(reapplied["comments_imported"], 0);
            assert_eq!(reapplied["links_imported"], 0);
            assert_eq!(
                db::query!("SELECT count(*) FROM issues WHERE project_id={target_project_id}")
                    .scalar::<i64>()
                    .await?,
                Some(2)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM comments WHERE issue_id IN ({local_501},{local_502})")
                    .scalar::<i64>()
                    .await?,
                Some(3)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM issue_links")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );

            Ok(())
        })
        .await
}

#[laravel::test]
async fn staged_import_enforces_sync_redmine_scope_and_permissions() -> laravel::Result<()> {
    let s = StagedServer::start().await;
    s.app
        .scope(async || {
            let owner = User::factory().create().await?;
            let org = create_organization_with_defaults(&owner, "Scoped Import Org", None)
                .await?
                .id as i64;
            let actor = Actor {
                user: owner.id as i64,
                org,
            };

            let member = User::factory().create().await?;
            create!(OrganizationMember {
                organization_id: org as u64,
                user_id: member.id,
                role: OrgRole::Member,
                joined_at: laravel::now(),
            })
            .await?;

            let outsider = User::factory().create().await?;
            create_organization_with_defaults(&outsider, "Other Tenant Org", None).await?;

            // Create two projects via sample wizard provisioning
            let sample: Value = s
                .app
                .post("/admin/sync/connections")
                .acting_as(&owner)
                .json(json!({"provider": "sample"}))
                .await
                .assert_ok()
                .json();
            let sample_conn = sample["connection_id"].as_i64().unwrap();
            let proj_a = s
                .app
                .post("/admin/sync/projects")
                .acting_as(&owner)
                .json(json!({"connection_id": sample_conn, "key": "SCOPA", "name": "Scope A"}))
                .await
                .assert_ok()
                .json()["id"]
                .as_i64()
                .unwrap();
            let proj_b = s
                .app
                .post("/admin/sync/projects")
                .acting_as(&owner)
                .json(json!({"connection_id": sample_conn, "key": "SCOPB", "name": "Scope B"}))
                .await
                .assert_ok()
                .json()["id"]
                .as_i64()
                .unwrap();

            // Install sync-redmine scoped exclusively to proj_a
            let installation = grant(actor, "redmine", Some(proj_a)).await?;
            let conn_id = s.connect_and_scan(&owner, installation).await;

            let opts: Value = s
                .app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            let issue_type_id = opts["targets"]["issue_types"][0]["id"].as_i64().unwrap();
            let status_id = opts["targets"]["statuses"][0]["id"].as_i64().unwrap();
            let priority_id = opts["targets"]["priorities"][0]["id"].as_i64().unwrap();

            let map_for = |project_id: i64| {
                json!({
                    "projects": {"77": project_id},
                    "trackers": {"1": issue_type_id, "2": issue_type_id},
                    "statuses": {"1": status_id, "2": status_id},
                    "priorities": {"4": priority_id, "5": priority_id},
                    "users": {}
                })
            };

            // Cross-project target proj_b outside sync-redmine installation scope is denied (403)
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": map_for(proj_b)}))
                .await
                .assert_status(403);
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&owner)
                .json(json!({"mapping": map_for(proj_b), "seal": "0".repeat(64)}))
                .await
                .assert_status(403);

            // Authorized target proj_a succeeds preview
            let valid_preview: Value = s
                .app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": map_for(proj_a)}))
                .await
                .assert_ok()
                .json();
            let valid_seal = valid_preview["seal"].as_str().unwrap().to_owned();

            // Non-admin org member is denied (403); cross-tenant outsider gets 404
            s.app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&member)
                .await
                .assert_status(403);
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
                .acting_as(&member)
                .json(json!({"key": "MEMB", "name": "Member Project"}))
                .await
                .assert_status(403);
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&member)
                .json(json!({"mapping": map_for(proj_a)}))
                .await
                .assert_status(403);
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&member)
                .json(json!({"mapping": map_for(proj_a), "seal": valid_seal}))
                .await
                .assert_status(403);

            s.app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&outsider)
                .await
                .assert_status(404);
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&outsider)
                .json(json!({"mapping": map_for(proj_a), "seal": valid_seal}))
                .await
                .assert_status(404);

            // Disabling sync-redmine denies options, project creation, preview, and apply with 403
            change(actor, "redmine", Some(proj_a), json!({"action": "disable"})).await?;
            s.app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&owner)
                .await
                .assert_status(403);
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
                .acting_as(&owner)
                .json(json!({"key": "DIS", "name": "Disabled Project"}))
                .await
                .assert_status(403);
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": map_for(proj_a)}))
                .await
                .assert_status(403);
            s.app
                .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&owner)
                .json(json!({"mapping": map_for(proj_a), "seal": valid_seal}))
                .await
                .assert_status(403);

            s.app.assert_database_empty("issues").await;
            Ok(())
        })
        .await
}

#[laravel::test]
async fn staged_import_supports_selective_and_incremental_multi_project() -> laravel::Result<()> {
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let app = app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .with_env("REDMINE_HTTP_ORIGINS", &url)
        .with_env("REDMINE_PRIVATE_ORIGINS", &url)
        .create();
    let updated = "2026-02-01T10:00:00Z";
    let listener = tokio::spawn(async move {
        loop {
            let (mut stream, _) = socket.accept().await.unwrap();
            let mut headers = vec![];
            while !headers.ends_with(b"\r\n\r\n") {
                headers.push(stream.read_u8().await.unwrap());
            }
            let req = String::from_utf8(headers).unwrap();
            let target = req.split_whitespace().nth(1).unwrap();
            let path = target.split('?').next().unwrap();
            let issue_a = json!({
                "id": 901, "project": {"id": 77, "name": "Alpha"},
                "tracker": {"id": 1, "name": "Bug"}, "status": {"id": 1, "name": "New"},
                "priority": {"id": 4, "name": "Normal"}, "subject": "Alpha task", "updated_on": updated
            });
            let issue_b = json!({
                "id": 902, "project": {"id": 78, "name": "Beta"},
                "tracker": {"id": 1, "name": "Bug"}, "status": {"id": 1, "name": "New"},
                "priority": {"id": 4, "name": "Normal"}, "subject": "Beta task", "updated_on": updated
            });
            let body = match path {
                "/users/current.json" => json!({"user": {"id": 1}}),
                "/projects.json" => json!({"total_count": 2, "limit": 100, "offset": 0, "projects": [
                    {"id": 77, "name": "Alpha", "is_public": true},
                    {"id": 78, "name": "Beta", "is_public": true}
                ]}),
                "/trackers.json" => json!({"trackers": []}),
                "/issue_statuses.json" => json!({"issue_statuses": []}),
                "/issues.json" if target.contains("project_id=77") => {
                    json!({"total_count": 1, "limit": 100, "offset": 0, "issues": [issue_a]})
                }
                "/issues.json" if target.contains("project_id=78") => {
                    json!({"total_count": 1, "limit": 100, "offset": 0, "issues": [issue_b]})
                }
                "/issues/901.json" => json!({"issue": issue_a}),
                "/issues/902.json" => json!({"issue": issue_b}),
                other => panic!("unexpected path {other}"),
            }
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(resp.as_bytes()).await.unwrap();
        }
    });

    let res = app
        .scope(async || {
            let owner = User::factory().create().await?;
            let org = create_organization_with_defaults(&owner, "Multi Proj Org", None).await?;
            let actor = Actor {
                user: owner.id as i64,
                org: org.id as i64,
            };
            let installation = grant(actor, "redmine", None).await?;
            let conn: Value = app
                .post("/admin/sync/redmine/connections")
                .acting_as(&owner)
                .json(json!({
                    "installation": installation,
                    "base_url": url,
                    "auth_type": "api_key",
                    "password": "multi-proj-key",
                    "acknowledge_http": true
                }))
                .await
                .assert_ok()
                .json();
            let conn_id = conn["connection_id"].as_i64().unwrap();
            app.post(format!("/admin/sync/redmine/{conn_id}/approve"))
                .acting_as(&owner)
                .json(json!({"project_ids": [77, 78], "scheduled": false}))
                .await
                .assert_ok();
            app.post(format!("/admin/sync/redmine/{conn_id}/scan"))
                .acting_as(&owner)
                .json(json!({}))
                .await
                .assert_ok();

            let opts: Value = app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            let type_id = opts["targets"]["issue_types"][0]["id"].as_i64().unwrap();
            let status_id = opts["targets"]["statuses"][0]["id"].as_i64().unwrap();
            let prio_id = opts["targets"]["priorities"][0]["id"].as_i64().unwrap();

            let proj_a = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
                .acting_as(&owner)
                .json(json!({"key": "ALPH", "name": "Alpha Target", "template": "scrum"}))
                .await
                .assert_ok()
                .json()["id"]
                .as_i64()
                .unwrap();
            let proj_b = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
                .acting_as(&owner)
                .json(json!({"key": "BETA", "name": "Beta Target", "template": "kanban"}))
                .await
                .assert_ok()
                .json()["id"]
                .as_i64()
                .unwrap();

            // 1. Selectively import ONLY Redmine project 77 -> proj_a (skipping 78 for now).
            let map_a = json!({
                "projects": {"77": proj_a},
                "trackers": {"1": type_id},
                "statuses": {"1": status_id},
                "priorities": {"4": prio_id},
                "users": {}
            });
            let prev_a: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": map_a}))
                .await
                .assert_ok()
                .json();
            assert_eq!(prev_a["to_create"], 1);
            let apply_a: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&owner)
                .json(json!({"mapping": map_a, "seal": prev_a["seal"]}))
                .await
                .assert_ok()
                .json();
            assert_eq!(apply_a["created"], 1);

            // 2. Incrementally import Redmine project 78 -> proj_b without 403.
            let map_b = json!({
                "projects": {"78": proj_b},
                "trackers": {"1": type_id},
                "statuses": {"1": status_id},
                "priorities": {"4": prio_id},
                "users": {}
            });
            let prev_b: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": map_b}))
                .await
                .assert_ok()
                .json();
            assert_eq!(prev_b["to_create"], 1);
            let apply_b: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&owner)
                .json(json!({"mapping": map_b, "seal": prev_b["seal"]}))
                .await
                .assert_ok()
                .json();
            assert_eq!(apply_b["created"], 1);

            // 3. Both projects landed in their respective Compasify projects and options remember both mappings.
            assert_eq!(
                db::query!("SELECT count(*) FROM issues WHERE project_id={proj_a}")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM issues WHERE project_id={proj_b}")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );
            let final_opts: Value = app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            assert_eq!(final_opts["suggested"]["projects"]["77"], proj_a);
            assert_eq!(final_opts["suggested"]["projects"]["78"], proj_b);
            Ok(())
        })
        .await;
    listener.abort();
    res
}

#[laravel::test]
async fn staged_import_toggle_lock_and_remove_project_with_optional_purge() -> laravel::Result<()> {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let app = app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .with_env("REDMINE_HTTP_ORIGINS", &url)
        .with_env("REDMINE_PRIVATE_ORIGINS", &url)
        .create();
    let hits_77 = Arc::new(AtomicUsize::new(0));
    let hits_78 = Arc::new(AtomicUsize::new(0));
    let hits_77_srv = Arc::clone(&hits_77);
    let hits_78_srv = Arc::clone(&hits_78);
    let updated = "2026-02-01T10:00:00Z";
    let listener = tokio::spawn(async move {
        loop {
            let (mut stream, _) = socket.accept().await.unwrap();
            let mut headers = vec![];
            while !headers.ends_with(b"\r\n\r\n") {
                headers.push(stream.read_u8().await.unwrap());
            }
            let req = String::from_utf8(headers).unwrap();
            let target = req.split_whitespace().nth(1).unwrap();
            let path = target.split('?').next().unwrap();
            let issue_a = json!({
                "id": 901, "project": {"id": 77, "name": "Alpha"},
                "tracker": {"id": 1, "name": "Bug"}, "status": {"id": 1, "name": "New"},
                "priority": {"id": 4, "name": "Normal"}, "subject": "Alpha task", "updated_on": updated
            });
            let issue_b = json!({
                "id": 902, "project": {"id": 78, "name": "Beta"},
                "tracker": {"id": 1, "name": "Bug"}, "status": {"id": 1, "name": "New"},
                "priority": {"id": 4, "name": "Normal"}, "subject": "Beta task", "updated_on": updated
            });
            let body = match path {
                "/users/current.json" => json!({"user": {"id": 1}}),
                "/projects.json" => json!({"total_count": 2, "limit": 100, "offset": 0, "projects": [
                    {"id": 77, "name": "Alpha", "is_public": true},
                    {"id": 78, "name": "Beta", "is_public": true}
                ]}),
                "/trackers.json" => json!({"trackers": []}),
                "/issue_statuses.json" => json!({"issue_statuses": []}),
                "/issues.json" if target.contains("project_id=77") => {
                    hits_77_srv.fetch_add(1, Ordering::SeqCst);
                    json!({"total_count": 1, "limit": 100, "offset": 0, "issues": [issue_a]})
                }
                "/issues.json" if target.contains("project_id=78") => {
                    hits_78_srv.fetch_add(1, Ordering::SeqCst);
                    json!({"total_count": 1, "limit": 100, "offset": 0, "issues": [issue_b]})
                }
                "/issues/901.json" => json!({"issue": issue_a}),
                "/issues/902.json" => json!({"issue": issue_b}),
                other => panic!("unexpected path {other}"),
            }
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(resp.as_bytes()).await.unwrap();
        }
    });

    let res = app
        .scope(async || {
            let owner = User::factory().create().await?;
            let org = create_organization_with_defaults(&owner, "Lock Remove Org", None).await?;
            let actor = Actor {
                user: owner.id as i64,
                org: org.id as i64,
            };
            let installation = grant(actor, "redmine", None).await?;
            let conn: Value = app
                .post("/admin/sync/redmine/connections")
                .acting_as(&owner)
                .json(json!({
                    "installation": installation,
                    "base_url": url,
                    "auth_type": "api_key",
                    "password": "lock-remove-key",
                    "acknowledge_http": true
                }))
                .await
                .assert_ok()
                .json();
            let conn_id = conn["connection_id"].as_i64().unwrap();
            app.post(format!("/admin/sync/redmine/{conn_id}/approve"))
                .acting_as(&owner)
                .json(json!({"project_ids": [77, 78], "scheduled": false}))
                .await
                .assert_ok();
            let scanned: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/scan"))
                .acting_as(&owner)
                .json(json!({}))
                .await
                .assert_ok()
                .json();
            assert_eq!(scanned["state"], "complete");
            assert_eq!(scanned["disabled_project_ids"], json!([]));

            let opts: Value = app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            let type_id = opts["targets"]["issue_types"][0]["id"].as_i64().unwrap();
            let status_id = opts["targets"]["statuses"][0]["id"].as_i64().unwrap();
            let prio_id = opts["targets"]["priorities"][0]["id"].as_i64().unwrap();

            let proj_a = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
                .acting_as(&owner)
                .json(json!({"key": "LCKA", "name": "Lock Alpha", "template": "scrum"}))
                .await
                .assert_ok()
                .json()["id"]
                .as_i64()
                .unwrap();
            let proj_b = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
                .acting_as(&owner)
                .json(json!({"key": "LCKB", "name": "Lock Beta", "template": "kanban"}))
                .await
                .assert_ok()
                .json()["id"]
                .as_i64()
                .unwrap();

            let mapping = json!({
                "projects": {"77": proj_a, "78": proj_b},
                "trackers": {"1": type_id},
                "statuses": {"1": status_id},
                "priorities": {"4": prio_id},
                "users": {}
            });
            let preview: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": mapping}))
                .await
                .assert_ok()
                .json();
            app.post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&owner)
                .json(json!({"mapping": mapping, "seal": preview["seal"]}))
                .await
                .assert_ok();

            let wm_77 = |status: &Value| {
                status["streams"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|s| s["project_id"] == 77 && s["resource"] == "issues")
                    .and_then(|s| s["watermark"].as_str())
                    .map(str::to_owned)
            };

            // Lock project 77: hidden from import options, rejected on preview, skipped on rescan.
            let locked: Value = app
                .patch(format!("/admin/sync/redmine/{conn_id}/projects/77"))
                .acting_as(&owner)
                .json(json!({"enabled": false}))
                .await
                .assert_ok()
                .json();
            assert_eq!(locked["disabled_project_ids"], json!([77]));
            assert_eq!(locked["imported_by_project"]["77"], 1);
            assert_eq!(locked["imported_by_project"]["78"], 1);
            let frozen_watermark = wm_77(&locked);
            assert!(frozen_watermark.is_some());

            let filtered_opts: Value = app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            let listed_ids: Vec<i64> = filtered_opts["source"]["projects"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|p| p["id"].as_i64())
                .collect();
            assert_eq!(listed_ids, vec![78]);

            app.post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": mapping}))
                .await
                .assert_status(422);

            let before_77 = hits_77.load(Ordering::SeqCst);
            let before_78 = hits_78.load(Ordering::SeqCst);
            let rescanned: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/scan"))
                .acting_as(&owner)
                .json(json!({}))
                .await
                .assert_ok()
                .json();
            assert_eq!(rescanned["state"], "complete");
            assert_eq!(hits_77.load(Ordering::SeqCst), before_77);
            assert!(hits_78.load(Ordering::SeqCst) > before_78);
            assert_eq!(wm_77(&rescanned), frozen_watermark);

            // Lock the remaining project 78: manual scan is rejected with 409 when nothing is enabled.
            let both_locked: Value = app
                .patch(format!("/admin/sync/redmine/{conn_id}/projects/78"))
                .acting_as(&owner)
                .json(json!({"enabled": false}))
                .await
                .assert_ok()
                .json();
            assert_eq!(both_locked["disabled_project_ids"], json!([77, 78]));
            app.post(format!("/admin/sync/redmine/{conn_id}/scan"))
                .acting_as(&owner)
                .json(json!({}))
                .await
                .assert_status(409);

            // Remove project 77 without purge: staged rows cleared, imported Compasify issue preserved.
            let removed_77: Value = app
                .delete(format!("/admin/sync/redmine/{conn_id}/projects/77"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            assert_eq!(removed_77["project_ids"], json!([78]));
            assert_eq!(removed_77["purged_issues"], 0);
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM sync_redmine_inventory WHERE connection_id={conn_id} AND project_id=77"
                )
                .scalar::<i64>()
                .await?,
                Some(0)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM issues WHERE project_id={proj_a}")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );

            // Remove project 78 with purge_imported=true: staged rows AND imported issue deleted.
            let removed_78: Value = app
                .delete(format!("/admin/sync/redmine/{conn_id}/projects/78?purge_imported=true"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            assert_eq!(removed_78["project_ids"], json!([]));
            assert_eq!(removed_78["purged_issues"], 1);
            assert_eq!(
                db::query!("SELECT count(*) FROM sync_redmine_inventory WHERE connection_id={conn_id}")
                    .scalar::<i64>()
                    .await?,
                Some(0)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM issues WHERE project_id={proj_b}")
                    .scalar::<i64>()
                    .await?,
                Some(0)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM sync_issue_origins WHERE connection_id={conn_id} AND source_id='902'")
                    .scalar::<i64>()
                    .await?,
                Some(0)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM issues WHERE project_id={proj_a}")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );
            Ok(())
        })
        .await;
    listener.abort();
    res
}

#[laravel::test]
async fn staged_import_formats_markup_reformats_safely_and_relinks_attachments() -> laravel::Result<()> {
    let png_bytes: &'static [u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00,
        0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D,
        0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let app = app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .with_env("REDMINE_HTTP_ORIGINS", &url)
        .with_env("REDMINE_PRIVATE_ORIGINS", &url)
        .create();
    let updated = "2026-02-01T10:00:00Z";
    let listener = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = socket.accept().await else {
                break;
            };
            let mut headers = vec![];
            while !headers.ends_with(b"\r\n\r\n") {
                if let Ok(b) = stream.read_u8().await {
                    headers.push(b);
                } else {
                    break;
                }
            }
            let req = String::from_utf8_lossy(&headers);
            let Some(target) = req.split_whitespace().nth(1) else {
                continue;
            };
            let path = target.split('?').next().unwrap_or(target);
            if path == "/attachments/download/88/shot.png" {
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    png_bytes.len()
                );
                let _ = stream.write_all(header.as_bytes()).await;
                let _ = stream.write_all(png_bytes).await;
                continue;
            }
            let issue_md = json!({
                "id": 601,
                "project": {"id": 77, "name": "ACME"},
                "tracker": {"id": 1, "name": "Bug"},
                "status": {"id": 1, "name": "New"},
                "priority": {"id": 4, "name": "High"},
                "subject": "OTP error",
                "description": "![](shot.png)\n\n**Môi trường:**\n- Line 1\n- Line 2\n\nAlpha\nBeta",
                "updated_on": updated,
                "journals": [{
                    "id": 2001,
                    "user": {"id": 12, "name": "QA"},
                    "notes": "See **bold** note ![](shot.png)",
                    "private_notes": false,
                    "created_on": updated
                }],
                "relations": [],
                "attachments": [{
                    "id": 88,
                    "filename": "shot.png",
                    "filesize": png_bytes.len(),
                    "content_type": "image/png",
                    "content_url": "/attachments/download/88/shot.png"
                }]
            });
            let issue_edited = json!({
                "id": 602,
                "project": {"id": 77, "name": "ACME"},
                "tracker": {"id": 1, "name": "Bug"},
                "status": {"id": 1, "name": "New"},
                "priority": {"id": 4, "name": "Normal"},
                "subject": "Manually edited",
                "description": "**Should not overwrite**",
                "updated_on": updated,
                "journals": [],
                "relations": [],
                "attachments": []
            });
            let body = match path {
                "/users/current.json" => json!({"user": {"id": 1}}),
                "/projects.json" => json!({"total_count": 1, "limit": 100, "offset": 0, "projects": [
                    {"id": 77, "name": "ACME", "is_public": true}
                ]}),
                "/trackers.json" => json!({"trackers": []}),
                "/issue_statuses.json" => json!({"issue_statuses": []}),
                "/issues.json" => {
                    json!({"total_count": 2, "limit": 100, "offset": 0, "issues": [issue_md, issue_edited]})
                }
                "/issues/601.json" => json!({"issue": issue_md}),
                "/issues/602.json" => json!({"issue": issue_edited}),
                "/projects/77/wiki/index.json" => json!({"wiki_pages": []}),
                "/time_entries.json" => json!({"time_entries": [], "total_count": 0, "limit": 100, "offset": 0}),
                other => panic!("unexpected path {other}"),
            }
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
        }
    });

    let res = app
        .scope(async || {
            let owner = User::factory().create().await?;
            let org = create_organization_with_defaults(&owner, "Markup Org", None).await?;
            let actor = Actor {
                user: owner.id as i64,
                org: org.id as i64,
            };
            let installation = grant(actor, "redmine", None).await?;
            let conn_id = app
                .post("/admin/sync/redmine/connections")
                .acting_as(&owner)
                .json(json!({
                    "installation": installation,
                    "base_url": url,
                    "auth_type": "api_key",
                    "password": "markup-key",
                    "acknowledge_http": true
                }))
                .await
                .assert_ok()
                .json()["connection_id"]
                .as_i64()
                .unwrap();
            app.post(format!("/admin/sync/redmine/{conn_id}/approve"))
                .acting_as(&owner)
                .json(json!({"project_ids": [77], "scheduled": false}))
                .await
                .assert_ok();
            app.post(format!("/admin/sync/redmine/{conn_id}/scan"))
                .acting_as(&owner)
                .json(json!({}))
                .await
                .assert_ok();

            let opts: Value = app
                .get(format!("/admin/sync/redmine/{conn_id}/import/options"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            assert_eq!(opts["source"]["attachments_available"], 1);
            assert_eq!(opts["suggested"]["text_formatting"], "markdown");

            let type_id = opts["targets"]["issue_types"][0]["id"].as_i64().unwrap();
            let status_id = opts["targets"]["statuses"][0]["id"].as_i64().unwrap();
            let prio_id = opts["targets"]["priorities"][0]["id"].as_i64().unwrap();
            let proj_id = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/project"))
                .acting_as(&owner)
                .json(json!({"key": "MKP", "name": "Markup", "template": "scrum"}))
                .await
                .assert_ok()
                .json()["id"]
                .as_i64()
                .unwrap();

            // 1. Import initially as plain_text to simulate previously imported raw Redmine issues.
            let plain_mapping = json!({
                "projects": {"77": proj_id},
                "trackers": {"1": type_id},
                "statuses": {"1": status_id},
                "priorities": {"4": prio_id},
                "users": {},
                "text_formatting": "plain_text"
            });
            let preview: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": plain_mapping}))
                .await
                .assert_ok()
                .json();
            assert_eq!(preview["attachments_available"], 1);
            app.post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&owner)
                .json(json!({"mapping": plain_mapping, "seal": preview["seal"]}))
                .await
                .assert_ok();

            let id_601 = db::query!(
                "SELECT issue_id FROM sync_issue_origins WHERE connection_id={conn_id} AND source_id='601'"
            )
            .scalar::<i64>()
            .await?
            .unwrap();
            let id_602 = db::query!(
                "SELECT issue_id FROM sync_issue_origins WHERE connection_id={conn_id} AND source_id='602'"
            )
            .scalar::<i64>()
            .await?
            .unwrap();
            let raw_desc_601 = db::query!("SELECT description_text FROM issues WHERE id={id_601}")
                .scalar::<Option<String>>()
                .await?
                .flatten()
                .unwrap();
            assert!(raw_desc_601.contains("**Môi trường:**"));

            // Simulate a manual edit on 602 (description_version = 2).
            let manual_doc = json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Edited by hand"}]}]});
            db::query!(
                "UPDATE issues SET description_json={manual_doc}, description_text='Edited by hand', description_version=2 WHERE id={id_602}"
            )
            .update()
            .await?;

            // Invalid format is rejected.
            app.post(format!("/admin/sync/redmine/{conn_id}/import/reformat"))
                .acting_as(&owner)
                .json(json!({"project_ids": [77], "text_formatting": "bbcode"}))
                .await
                .assert_status(422);

            // 2. Re-format as markdown: 601 & its comment update; 602 is skipped.
            let reformatted: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/reformat"))
                .acting_as(&owner)
                .json(json!({"project_ids": [77], "text_formatting": "markdown"}))
                .await
                .assert_ok()
                .json();
            assert_eq!(reformatted["descriptions_updated"], 1);
            assert_eq!(reformatted["descriptions_skipped_edited"], 1);
            assert_eq!(reformatted["comments_updated"], 1);

            let doc_601 = db::query!("SELECT description_json FROM issues WHERE id={id_601}")
                .scalar::<Option<Value>>()
                .await?
                .flatten()
                .unwrap();
            let doc_601_str = doc_601.to_string();
            assert!(doc_601_str.contains("\"type\":\"bold\""));
            assert!(doc_601_str.contains("\"type\":\"bulletList\""));
            assert!(doc_601_str.contains("\"type\":\"hardBreak\""));
            assert!(doc_601_str.contains("[Image: shot.png]"));
            assert!(!doc_601_str.contains("compasify-import://"));
            assert_eq!(
                db::query!("SELECT description_text FROM issues WHERE id={id_602}")
                    .scalar::<Option<String>>()
                    .await?
                    .flatten(),
                Some("Edited by hand".to_owned())
            );

            // Re-running import/apply under markdown does not duplicate the reformatted comment.
            let md_mapping = json!({
                "projects": {"77": proj_id},
                "trackers": {"1": type_id},
                "statuses": {"1": status_id},
                "priorities": {"4": prio_id},
                "users": {},
                "text_formatting": "markdown"
            });
            let preview_md: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/preview"))
                .acting_as(&owner)
                .json(json!({"mapping": md_mapping}))
                .await
                .assert_ok()
                .json();
            let applied_md: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/apply"))
                .acting_as(&owner)
                .json(json!({"mapping": md_mapping, "seal": preview_md["seal"]}))
                .await
                .assert_ok()
                .json();
            assert_eq!(applied_md["created"], 0);
            assert_eq!(applied_md["comments_imported"], 0);
            assert_eq!(
                db::query!("SELECT count(*) FROM comments WHERE issue_id={id_601}")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );

            // 3. Import extras downloads shot.png and rewrites inline image URLs to /attachments/{id}.
            let extras: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/extras"))
                .acting_as(&owner)
                .json(json!({"mapping": md_mapping}))
                .await
                .assert_ok()
                .json();
            assert_eq!(extras["attachments_imported"], 1);
            assert_eq!(extras["attachments_failed"], 0);
            assert_eq!(extras["descriptions_updated"], 1);
            assert_eq!(extras["comments_updated"], 1);

            let att_id = db::query!("SELECT id FROM attachments WHERE issue_id={id_601} AND filename='shot.png'")
                .scalar::<i64>()
                .await?
                .unwrap();
            let expected_src = format!("/attachments/{att_id}");
            let linked_doc = db::query!("SELECT description_json FROM issues WHERE id={id_601}")
                .scalar::<Option<Value>>()
                .await?
                .flatten()
                .unwrap();
            assert_eq!(linked_doc["content"][0]["type"], "image");
            assert_eq!(linked_doc["content"][0]["attrs"]["src"], expected_src);
            let linked_comment = db::query!("SELECT body_json FROM comments WHERE issue_id={id_601}")
                .scalar::<Value>()
                .await?
                .unwrap();
            assert!(linked_comment.to_string().contains(&expected_src));
            assert!(linked_comment.to_string().contains("[Redmine · QA]"));

            // Re-running import extras is idempotent (0 downloads, 0 description/comment rewrites).
            let extras2: Value = app
                .post(format!("/admin/sync/redmine/{conn_id}/import/extras"))
                .acting_as(&owner)
                .json(json!({"mapping": md_mapping}))
                .await
                .assert_ok()
                .json();
            assert_eq!(extras2["attachments_imported"], 0);
            assert_eq!(extras2["descriptions_updated"], 0);
            assert_eq!(extras2["comments_updated"], 0);
            Ok(())
        })
        .await;
    listener.abort();
    res
}

#[laravel::test]
async fn staged_import_keeps_history_planning_data_and_privacy_and_never_duplicates_on_rerun() -> laravel::Result<()> {
    let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", socket.local_addr().unwrap());
    let app = app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .with_env("REDMINE_HTTP_ORIGINS", format!(" {url} , "))
        .with_env("REDMINE_PRIVATE_ORIGINS", format!(" {url} , "))
        .create();
    let listener = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = socket.accept().await else {
                break;
            };
            let mut headers = vec![];
            while !headers.ends_with(b"\r\n\r\n") {
                headers.push(stream.read_u8().await.unwrap());
            }
            let request = String::from_utf8(headers).unwrap();
            let path = request.split_whitespace().nth(1).unwrap().split('?').next().unwrap();
            let base = |id: i64, project: i64| {
                json!({
                    "id": id, "project": {"id": project, "name": "Core"}, "tracker": {"id": 1, "name": "Bug"},
                    "status": {"id": 5, "name": "Closed"}, "priority": {"id": 4, "name": "High"},
                    "author": {"id": 12, "name": "Former Colleague"}, "subject": format!("Issue {id}"),
                    "created_on": "2020-01-02T03:04:05Z", "updated_on": "2021-06-07T08:09:10Z",
                    "closed_on": "2021-05-01T00:00:00Z", "relations": [], "attachments": [], "journals": []
                })
            };
            let note = |id: i64, private: bool, notes: &str| {
                json!({
                    "id": id, "user": {"id": 12, "name": "Former Colleague"}, "notes": notes,
                    "private_notes": private, "created_on": "2020-03-04T05:06:07Z", "details": []
                })
            };
            let mut open = base(701, 77);
            open["done_ratio"] = json!(40);
            open["fixed_version"] = json!({"id": 3, "name": "2.0"});
            open["category"] = json!({"id": 6, "name": "Backend"});
            open["custom_fields"] = json!([{"id": 8, "name": "Customer", "value": "ACME"}]);
            open["journals"] = json!([
                note(1, false, "Done"),
                note(2, false, "Done"),
                note(3, true, "Hidden from others"),
                {"id": 4, "user": {"id": 12, "name": "Former Colleague"}, "notes": "", "private_notes": false,
                 "created_on": "2020-04-05T06:07:08Z", "details": [
                    {"property": "attr", "name": "status_id", "old_value": "1", "new_value": "5"}]}
            ]);
            let mut secret = base(702, 78);
            secret["is_private"] = json!(true);
            let mut status = "200 OK";
            let body = match path {
                "/users/current.json" => json!({"user": {"id": 1}}),
                "/projects.json" => json!({"total_count": 2, "limit": 100, "offset": 0, "projects": [
                    {"id": 77, "name": "Core", "is_public": true},
                    {"id": 78, "name": "Core child", "is_public": true, "parent": {"id": 77, "name": "Core"}}
                ]}),
                "/trackers.json" => json!({"trackers": []}),
                "/issue_statuses.json" => json!({"issue_statuses": []}),
                "/issues.json" => {
                    let rows = if request.contains("project_id=78") {
                        vec![secret]
                    } else {
                        vec![open]
                    };
                    json!({"total_count": rows.len(), "limit": 100, "offset": 0, "issues": rows})
                }
                "/issues/701.json" => json!({"issue": open}),
                "/issues/702.json" => json!({"issue": secret}),
                "/custom_fields.json" => {
                    status = "403 Forbidden";
                    json!({})
                }
                "/projects/77/versions.json" => json!({"versions": [
                    {"id": 3, "project": {"id": 77}, "name": "2.0", "status": "closed", "due_date": "2021-05-31"}
                ]}),
                other => panic!("unexpected path {other}"),
            }
            .to_string();
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        }
    });

    let res = app
        .scope(async || {
            let owner = User::factory().create().await?;
            let org = create_organization_with_defaults(&owner, "History Org", None).await?;
            let actor = Actor {
                user: owner.id as i64,
                org: org.id as i64,
            };
            let installation = grant(actor, "redmine", None).await?;
            let post = async |path: String, body: Value| -> Value {
                app.post(path).acting_as(&owner).json(body).await.assert_ok().json()
            };
            let connected = post(
                "/admin/sync/redmine/connections".into(),
                json!({"installation": installation, "base_url": url, "auth_type": "api_key",
                       "password": "history-key", "acknowledge_http": true}),
            )
            .await;
            let conn_id = connected["connection_id"].as_i64().unwrap();
            let prefix = format!("/admin/sync/redmine/{conn_id}");
            post(
                format!("{prefix}/approve"),
                json!({"project_ids": [77, 78], "scheduled": false}),
            )
            .await;
            post(format!("{prefix}/scan"), json!({})).await;
            let opts: Value = app
                .get(format!("{prefix}/import/options"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            let core = post(
                format!("{prefix}/import/project"),
                json!({"key": "CORE", "name": "Core", "template": "scrum"}),
            )
            .await["id"]
                .as_i64()
                .unwrap();
            let child = post(
                format!("{prefix}/import/project"),
                json!({"key": "KID", "name": "Core child", "template": "scrum"}),
            )
            .await["id"]
                .as_i64()
                .unwrap();
            let done = opts["targets"]["statuses"]
                .as_array()
                .unwrap()
                .iter()
                .find(|status| status["category"] == "done")
                .unwrap()["id"]
                .as_i64()
                .unwrap();
            let mapping = json!({
                "projects": {"77": core, "78": child},
                "trackers": {"1": opts["targets"]["issue_types"][0]["id"]},
                "statuses": {"5": done},
                "priorities": {"4": opts["targets"]["priorities"][0]["id"]},
                "users": {}
            });
            let import = async || -> Value {
                let preview = post(format!("{prefix}/import/preview"), json!({"mapping": mapping})).await;
                assert_eq!(preview["private_issues"], 1);
                assert_eq!(preview["private_notes"], 1);
                post(
                    format!("{prefix}/import/apply"),
                    json!({"mapping": mapping, "seal": preview["seal"]}),
                )
                .await
            };

            let applied = import().await;
            assert_eq!(applied["run"]["state"], "complete", "{applied}");
            assert_eq!(applied["created"], 2);
            // Two journals with the same text are two comments.
            assert_eq!(applied["comments_imported"], 2);
            assert_eq!(applied["counters"]["changes_imported"], 1);
            assert_eq!(applied["counters"]["private_notes_skipped"], 1);
            assert_eq!(applied["counters"]["private_issues_restricted"], 1);
            assert_eq!(applied["counters"]["field_definitions_unavailable"], 1);
            assert!(applied["counters"].get("status_fallbacks").is_none(), "{applied}");

            let local = async |source: &str| -> laravel::Result<i64> {
                Ok(db::query!(
                    "SELECT issue_id FROM sync_issue_origins WHERE connection_id={conn_id} AND source_id={source}"
                )
                .scalar::<i64>()
                .await?
                .unwrap())
            };
            let open = local("701").await?;
            let secret = local("702").await?;
            assert_eq!(
                db::query!(
                    "SELECT created_at='2020-01-02T03:04:05Z' AND updated_at='2021-06-07T08:09:10Z'
                        AND resolved_at='2021-05-01T00:00:00Z' AND status_id={done}
                        AND percent_complete_mode::text='manual' AND manual_percent_complete=40
                        AND security_level_id IS NULL AND custom_fields::text LIKE '%ACME%'
                     FROM issues WHERE id={open}"
                )
                .scalar::<bool>()
                .await?,
                Some(true)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM comments WHERE issue_id={open} AND created_at='2020-03-04T05:06:07Z'")
                    .scalar::<i64>()
                    .await?,
                Some(2)
            );
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM issue_activities WHERE issue_id={open} AND action='updated'
                     AND field_name='status_id' AND created_at='2020-04-05T06:07:08Z'"
                )
                .scalar::<i64>()
                .await?,
                Some(1)
            );
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM issue_fix_versions f JOIN versions v ON v.id=f.version_id
                     JOIN issue_components c ON c.issue_id=f.issue_id JOIN components p ON p.id=c.component_id
                     WHERE f.issue_id={open} AND v.name='2.0' AND v.status='released' AND p.name='Backend'"
                )
                .scalar::<i64>()
                .await?,
                Some(1)
            );
            assert_eq!(
                db::query!("SELECT parent_project_id FROM projects WHERE id={child}")
                    .scalar::<Option<i64>>()
                    .await?
                    .flatten(),
                Some(core)
            );

            // The private issue sits in a level of its project's scheme that lists explicit members.
            let members = db::query!(
                "SELECT string_agg(DISTINCT m.member_type,',' ORDER BY m.member_type) FROM issues i
                 JOIN projects p ON p.id=i.project_id
                 JOIN issue_security_levels l ON l.id=i.security_level_id
                   AND l.issue_security_scheme_id=p.issue_security_scheme_id
                 JOIN issue_security_level_members m ON m.issue_security_level_id=l.id WHERE i.id={secret}"
            )
            .scalar::<Option<String>>()
            .await?
            .flatten()
            .unwrap();
            assert!(
                members.contains("assignee") && members.contains("reporter"),
                "{members}"
            );

            // Earlier imports kept no source ids. Their comments are recognised by text, once each.
            db::query!("DELETE FROM sync_graph_content WHERE connection_id={conn_id}")
                .delete()
                .await?;
            // They also stamped the day of the import and left planning data out.
            db::query!(
                "UPDATE issues SET created_at='2024-01-01T00:00:00Z',updated_at='2024-01-01T00:00:05Z',
                   resolved_at='2024-01-01T00:00:01Z',percent_complete_mode='status_based',manual_percent_complete=NULL
                 WHERE id={open}"
            )
            .update()
            .await?;
            db::query!("UPDATE comments SET created_at='2024-01-01T00:00:05Z' WHERE issue_id={open}")
                .update()
                .await?;
            db::query!("UPDATE issue_status_histories SET entered_at='2024-01-01T00:00:01Z' WHERE issue_id={open}")
                .update()
                .await?;
            db::query!("DELETE FROM issue_fix_versions WHERE issue_id={open}")
                .delete()
                .await?;
            for _ in 0..2 {
                let again = import().await;
                assert_eq!(again["created"], 0);
                assert_eq!(again["skipped"], 2);
                assert_eq!(again["comments_imported"], 0);
            }
            assert_eq!(
                db::query!("SELECT count(*) FROM comments WHERE issue_id={open}")
                    .scalar::<i64>()
                    .await?,
                Some(2)
            );

            assert_eq!(
                db::query!(
                    "SELECT i.created_at='2020-01-02T03:04:05Z' AND i.updated_at='2021-06-07T08:09:10Z'
                        AND i.resolved_at='2021-05-01T00:00:00Z' AND i.manual_percent_complete=40
                        AND (SELECT count(*) FROM comments c WHERE c.issue_id=i.id
                             AND c.created_at='2020-03-04T05:06:07Z')=2
                        AND (SELECT count(*) FROM issue_fix_versions f WHERE f.issue_id=i.id)=1
                        AND (SELECT min(entered_at) FROM issue_status_histories h WHERE h.issue_id=i.id)
                            ='2021-05-01T00:00:00Z'
                     FROM issues i WHERE i.id={open}"
                )
                .scalar::<bool>()
                .await?,
                Some(true)
            );

            // An interrupted run continues from its saved step instead of starting again.
            let run = db::query!(
                "UPDATE sync_redmine_import_runs SET state='failed',error_code='stalled',phase='content',position=0
                 WHERE id=(SELECT max(id) FROM sync_redmine_import_runs WHERE connection_id={conn_id}) RETURNING id"
            )
            .scalar::<i64>()
            .await?
            .unwrap();
            let resumed = post(format!("{prefix}/import/run/{run}/resume"), json!({})).await;
            assert_eq!(resumed["issues"]["run"]["state"], "complete", "{resumed}");
            app.post(format!("{prefix}/import/run/{run}/resume"))
                .acting_as(&owner)
                .json(json!({}))
                .await
                .assert_status(409);
            Ok(())
        })
        .await;
    listener.abort();
    res
}
