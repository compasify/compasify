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
