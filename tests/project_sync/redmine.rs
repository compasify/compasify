//! No real Redmine account, DNS lookup or shared test server. The application,
//! queue, database, auth middleware and connector all run against loopback.
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::sync::redmine;
use app::models::User;
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const API: &str = "/admin/sync/redmine/connections";
const NORMAL: usize = 0;
const DENIED: usize = 1;
const EMPTY: usize = 2;
const BUSY: usize = 3;
const WRONG_SCOPE: usize = 4;
const BOTH: usize = 5;
const MOVED: usize = 6;
const GRAPH: usize = 7;
// Dedicated two-page acceptance source. The second page is deliberately
// interrupted before any detail/cursor can be acknowledged.
const REHEARSAL: usize = 8;
const INTERRUPT: usize = 9;
const ENRICH: usize = 10;
const MANY: usize = 11;

pub(super) struct Server {
    pub(super) app: Application,
    pub(super) url: String,
    mode: Arc<AtomicUsize>,
    details: Arc<AtomicUsize>,
    requests_total: Arc<AtomicUsize>,
    listener: tokio::task::JoinHandle<()>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.listener.abort();
    }
}

impl Server {
    pub(super) async fn start() -> Self {
        Self::isolated(None, false).await
    }

    pub(super) async fn isolated(database: Option<&str>, sandbox: bool) -> Self {
        let socket = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", socket.local_addr().unwrap());
        let builder = if let Some(slot) = database {
            app::configure()
                .for_testing(env!("CARGO_MANIFEST_DIR"))
                .replace_env(laravel::config::Env::default())
                .with_envs([
                    ("APP_ENV", "testing"),
                    ("DATABASE_URL", slot),
                    ("DB_MAX_CONNECTIONS", "4"),
                    ("BCRYPT_ROUNDS", "4"),
                    ("QUEUE_CONNECTION", "sync"),
                    ("SESSION_DRIVER", "memory"),
                    ("CACHE_STORE", "memory"),
                    ("BROADCAST_CONNECTION", "discard"),
                    ("INERTIA_SSR", "false"),
                    ("SEARCH_ENGINE", "database"),
                    ("OTEL_SDK_DISABLED", "true"),
                ])
        } else {
            app::testing::configure()
        };
        let builder = if sandbox {
            builder.with_env("REDMINE_TEST_SANDBOX", "compasify-m12-bridge-sandbox-v1")
        } else {
            builder
        };
        let app = builder
            .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
            .with_env("REDMINE_HTTP_ORIGINS", &url)
            .with_env("REDMINE_PRIVATE_ORIGINS", &url)
            .create();
        let mode = Arc::new(AtomicUsize::new(NORMAL));
        let details = Arc::new(AtomicUsize::new(0));
        let requests_total = Arc::new(AtomicUsize::new(0));
        let all = requests_total.clone();
        let control = mode.clone();
        let count = details.clone();
        let clock = integration_sync::Timestamp::now();
        let updated = integration_sync::Timestamp::new(clock.as_second(), clock.subsec_nanosecond() / 1000 * 1000)
            .unwrap()
            .to_string();
        let listener = tokio::spawn(async move {
            loop {
                let (mut stream, _) = socket.accept().await.unwrap();
                all.fetch_add(1, Ordering::SeqCst);
                let mut headers = vec![];
                while !headers.ends_with(b"\r\n\r\n") {
                    headers.push(stream.read_u8().await.unwrap());
                }
                let request = String::from_utf8(headers).unwrap();
                assert!(request.starts_with("GET "));
                assert!(request.to_ascii_lowercase().contains("x-redmine-api-key: fixture-key"));
                let path = request.split_whitespace().nth(1).unwrap().split('?').next().unwrap();
                let mode = control.load(Ordering::SeqCst);
                let graph = matches!(mode, GRAPH | REHEARSAL | INTERRUPT | ENRICH);
                let row = |id: i64| {
                    if graph {
                        let mut row = super::graph::rest_issue(id);
                        if mode != GRAPH && id == 72 {
                            row["status"] = json!({"id":5,"is_closed":true});
                            row["done_ratio"] = json!(100);
                        }
                        if matches!(mode, INTERRUPT | ENRICH) && id == 71 {
                            row["updated_on"] = json!(updated);
                            row["journals"].as_array_mut().unwrap().push(json!({
                                "id":99,"user":{"id":9},"created_on":updated,"private_notes":false,
                                "notes":"Added after mirror","details":[]}));
                        }
                        return row;
                    }
                    json!({"id":id, "project":{"id":if mode==MOVED && id==71 {8} else {7}},"updated_on":updated,
                    "subject":"Private fixture title","status":{"is_closed":id==72}})
                };
                let mut status = "200 OK";
                let mut extra = if graph { "X-Redmine-Version: 6.1.7\r\n" } else { "" };
                let body = match path {
                    "/users/current.json" => json!({"user":{"id":9,"mail":"private@example.invalid"}}),
                    "/projects.json" if graph =>json!({"total_count":2,"limit":100,"offset":0,
                        "projects":[{"id":8,"name":"Child","is_public":true,"parent":{"id":7}},{"id":7,"name":"Fixture project","is_public":true}]}),
                    "/projects.json" if matches!(mode, BOTH | MOVED) => json!({"total_count":2,"limit":100,"offset":0,
                        "projects":[{"id":7,"name":"First"},{"id":8,"name":"Second"}]}),
                    "/projects.json" => json!({"total_count":1,"limit":100,"offset":0,
                        "projects":[{"id":if mode==WRONG_SCOPE {8} else {7},"name":"Fixture project","is_public":true}]}),
                    "/trackers.json" => json!({"trackers":[]}),
                    "/issue_statuses.json" => json!({"issue_statuses":[]}),
                    "/issues.json" if mode == MOVED => json!({"total_count":1,"limit":100,"offset":0,
                        "issues":[row(if request.contains("project_id=8") {71} else {72})]}),
                    "/issues.json" if mode == EMPTY || request.contains("project_id=8") => {
                        json!({"total_count":0,"limit":100,"offset":0,"issues":[]})
                    }
                    "/issues.json" if matches!(mode,INTERRUPT|ENRICH) => {
                        let second=request.lines().next().unwrap().contains("offset=1");
                        if second && mode==INTERRUPT {
                            // Missing required fields: a failed second page must not
                            // publish a first-page checkpoint or an updated detail.
                            json!({})
                        } else {
                            json!({"total_count":2,"limit":1,"offset":usize::from(second),
                                 "issues":[row(if second {71} else {72})]})
                        }
                    }
                    "/issues.json" if mode == MANY => {
                        let items: Vec<Value> = (101..=155).map(&row).collect();
                        json!({"total_count": items.len(), "limit": 100, "offset": 0, "issues": items})
                    }
                    "/issues.json" => json!({"total_count":2,"limit":100,"offset":0,"issues":[row(71),row(72)]}),
                    "/issues/71.json" | "/issues/72.json" => {
                        count.fetch_add(1, Ordering::SeqCst);
                        if mode == DENIED {
                            status = "403 Forbidden";
                        }
                        if mode == BUSY {
                            status = "429 Too Many Requests";
                            extra = "Retry-After: 600\r\n";
                        }
                        json!({"issue":row(if path.contains("71") {71} else {72})})
                    }
                    p if mode == MANY && p.starts_with("/issues/") && p.ends_with(".json") => {
                        let num: i64 = p
                            .trim_start_matches("/issues/")
                            .trim_end_matches(".json")
                            .parse()
                            .unwrap();
                        count.fetch_add(1, Ordering::SeqCst);
                        json!({"issue": row(num)})
                    }
                    _ => panic!("unexpected fixture endpoint"),
                }
                .to_string();
                let response = format!(
                    "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
            }
        });
        Self {
            app,
            url,
            mode,
            details,
            requests_total,
            listener,
        }
    }

    fn set(&self, mode: usize) {
        self.mode.store(mode, Ordering::SeqCst);
    }
    fn requests(&self) -> usize {
        self.details.load(Ordering::SeqCst)
    }

    pub(super) fn settings(&self, installation: i64, renew: Option<i64>) -> Value {
        json!({"installation":installation,"base_url":self.url,"auth_type":"api_key","password":if renew.is_some() {"fixture-key-renewed"} else {"fixture-key"},
            "acknowledge_http":true,"reauthenticate_id":renew})
    }

    pub(super) async fn approved_graph(&self) -> laravel::Result<(User, i64)> {
        self.set(GRAPH);
        let f = self.approved().await?;
        assert_eq!(f.do_action("scan").await["state"], "complete");
        Ok((f.actor, f.id))
    }

    pub(super) async fn rehearsal(&self) -> laravel::Result<(User, i64)> {
        self.set(REHEARSAL);
        let f = self.approved().await?;
        assert_eq!(f.do_action("scan").await["state"], "complete");
        Ok((f.actor, f.id))
    }

    pub(super) fn advance_rehearsal(&self, interrupted: bool) {
        self.set(if interrupted { INTERRUPT } else { ENRICH });
    }

    async fn approved(&self) -> laravel::Result<Fixture<'_>> {
        let actor = User::factory().create().await?;
        let org = create_organization_with_defaults(&actor, "Redmine fixture", None)
            .await?
            .id as i64;
        let installation = super::sync_apps::grant(
            app::actions::sync::wizard::Actor {
                user: actor.id as i64,
                org,
            },
            "redmine",
            None,
        )
        .await?;
        let source: Value = self
            .app
            .post(API)
            .acting_as(&actor)
            .json(self.settings(installation, None))
            .await
            .assert_ok()
            .json();
        assert_eq!(source["capabilities"]["issues"], "unknown");
        assert_eq!(source["plaintext"], true);
        assert!(!source.to_string().contains("fixture-key") && !source.to_string().contains("private@example"));
        let id = source["connection_id"].as_i64().unwrap();
        let f = Fixture {
            installation,
            server: self,
            actor,
            id,
        };
        let both = matches!(self.mode.load(Ordering::SeqCst), BOTH | GRAPH | REHEARSAL);
        let ids = if both { vec![7, 8, 7] } else { vec![7, 7] };
        let status: Value = self
            .app
            .post(f.url("approve"))
            .acting_as(&f.actor)
            .json(json!({"project_ids":ids,"scheduled":true}))
            .await
            .assert_ok()
            .json();
        assert_eq!(status["project_ids"], if both { json!([7, 8]) } else { json!([7]) });
        assert_eq!(status["streams"].as_array().unwrap().len(), if both { 4 } else { 2 });
        Ok(f)
    }
}

struct Fixture<'a> {
    installation: i64,
    server: &'a Server,
    actor: User,
    id: i64,
}
impl Fixture<'_> {
    fn url(&self, suffix: &str) -> String {
        format!("/admin/sync/redmine/{}/{suffix}", self.id)
    }
    async fn get(&self, suffix: &str) -> Value {
        self.server
            .app
            .get(self.url(suffix))
            .acting_as(&self.actor)
            .await
            .assert_ok()
            .json()
    }
    async fn do_action(&self, suffix: &str) -> Value {
        self.server
            .app
            .post(self.url(suffix))
            .acting_as(&self.actor)
            .json(json!({}))
            .await
            .assert_ok()
            .json()
    }
    async fn full(&self, mode: usize) -> laravel::Result<Value> {
        let id = self.id;
        self.server.set(mode);
        db::query!("UPDATE sync_redmine_connections SET last_full_at=NULL WHERE connection_id={id}")
            .update()
            .await?;
        Ok(self.do_action("scan").await)
    }
    async fn sealed(&self) -> laravel::Result<String> {
        let id = self.id;
        Ok(
            db::query!("SELECT settings_cipher FROM sync_redmine_connections WHERE connection_id={id}")
                .scalar::<String>()
                .await?
                .unwrap(),
        )
    }
}

fn assert_streams(report: &Value, entities: i64, watermark: &Value) {
    assert_eq!(report["streams"].as_array().unwrap().len(), 2);
    for stream in report["streams"].as_array().unwrap() {
        assert_eq!(stream["watermark"], *watermark);
        assert_eq!(stream["entities"], entities);
    }
    assert!(!report.to_string().contains("Private fixture title"));
}

#[laravel::test]
async fn immutable_approval_owner_access_and_exclusive_scheduler() -> laravel::Result<()> {
    let s = Server::start().await;
    s.app
        .scope(async || {
            let f = s.approved().await?;
            let id = f.id;
            let user = f.actor.id as i64;
            let other = User::factory().create().await?;
            create_organization_with_defaults(&other, "Different org", None).await?;
            for url in ["status", "discovery"] {
                s.app.get(f.url(url)).acting_as(&other).await.assert_status(404);
            }
            s.app
                .post(f.url("approve"))
                .acting_as(&f.actor)
                .json(json!({"project_ids":[8],"scheduled":false}))
                .await
                .assert_status(409);
            redmine::dispatch_due().await?;
            redmine::dispatch_due().await?;
            assert_eq!(s.requests(), 2);
            let report = f.get("status").await;
            assert_eq!(report["state"], "complete");
            let upper = &report["streams"][0]["watermark"];
            assert!(upper.is_string());
            assert_streams(&report, 2, upper);
            let generation = db::query!("SELECT generation FROM sync_redmine_connections WHERE connection_id={id}")
                .scalar::<i64>()
                .await?
                .unwrap();
            assert!(Box::pin(redmine::execute(id, generation)).await.is_err());
            assert_eq!(f.get("discovery").await["capabilities"]["issue_details"], "read");
            assert_eq!(f.get("discovery").await["base_url"], s.url.trim_end_matches('/'));
            let listed: Value = s
                .app
                .get("/admin/sync/redmine")
                .acting_as(&f.actor)
                .await
                .assert_ok()
                .json();
            let listed_rows = listed["connections"].as_array().unwrap();
            assert_eq!(listed_rows.len(), 1);
            assert_eq!(listed_rows[0]["id"], id);
            assert_eq!(listed_rows[0]["base_url"], s.url.trim_end_matches('/'));
            assert_eq!(listed_rows[0]["state"], "complete");
            assert_eq!(listed_rows[0]["scheduled"], true);
            assert_eq!(listed_rows[0]["approved_projects"], 1);
            assert_eq!(listed_rows[0]["staged_issues"], 2);
            assert!(!listed.to_string().contains("fixture-key") && !listed.to_string().contains("private@example"));
            let other_listed: Value = s
                .app
                .get("/admin/sync/redmine")
                .acting_as(&other)
                .await
                .assert_ok()
                .json();
            assert_eq!(other_listed["connections"], json!([]));
            assert!(!f.sealed().await?.contains("fixture-key"));
            let sealed = db::query!(
                "SELECT summary_cipher || detail_cipher FROM sync_redmine_inventory
                WHERE connection_id={id} AND source_id=71"
            )
            .scalar::<String>()
            .await?
            .unwrap();
            assert!(!sealed.contains("Private fixture title"));
            s.app.assert_database_empty("issues").await;
            db::query!(
                "UPDATE sync_redmine_connections SET state='queued',lease_until=clock_timestamp()+interval '1 minute'
             WHERE connection_id={id}"
            )
            .update()
            .await?;
            s.app
                .post(f.url("scan"))
                .acting_as(&f.actor)
                .json(json!({}))
                .await
                .assert_status(409);
            assert_eq!(f.do_action("pause").await["scheduled"], false);
            assert!(Box::pin(redmine::execute(id, generation)).await.is_err());
            db::query!("UPDATE organization_members SET role='member' WHERE user_id={user}")
                .update()
                .await?;
            s.app
                .post(f.url("scan"))
                .acting_as(&f.actor)
                .json(json!({}))
                .await
                .assert_status(403);
            assert_eq!(s.requests(), 2);
            Ok(())
        })
        .await
}

#[laravel::test]
async fn absent_and_pending_ids_do_not_advance_cursors_or_trigger_stale_details() -> laravel::Result<()> {
    let s = Server::start().await;
    s.app
        .scope(async || {
            let f = s.approved().await?;
            let id = f.id;
            let first = f.full(EMPTY).await?;
            assert_eq!(first["state"], "complete");
            assert_eq!(f.get("discovery").await["capabilities"]["issue_details"], "unknown");
            let initial = f.full(NORMAL).await?;
            let watermark = &initial["streams"][0]["watermark"];
            assert_streams(&initial, 2, watermark);
            db::query!(
                "UPDATE sync_redmine_inventory SET pending_detail=true WHERE connection_id={id} AND source_id=71"
            )
            .update()
            .await?;
            let lost = f.full(EMPTY).await?;
            assert_eq!(lost["error"], "unverified_ids");
            assert_streams(&lost, 0, watermark);
            assert_eq!(s.requests(), 2);
            assert_eq!(
                db::query!("SELECT count(*) FROM sync_redmine_inventory WHERE connection_id={id} AND NOT verified")
                    .scalar::<i64>()
                    .await?,
                Some(2)
            );
            assert_eq!(f.full(NORMAL).await?["state"], "complete");
            assert_eq!(s.requests(), 4);
            Ok(())
        })
        .await
}

#[laravel::test]
async fn denied_then_explicit_credential_renewal_keeps_scope_and_prior_cursor() -> laravel::Result<()> {
    let s = Server::start().await;
    s.app
        .scope(async || {
            let f = s.approved().await?;
            let first = f.full(NORMAL).await?;
            let watermark = &first["streams"][0]["watermark"];
            let old = f.sealed().await?;
            let denied = f.full(DENIED).await?;
            assert_eq!(denied["state"], "denied");
            assert_eq!(denied["scheduled"], false);
            assert_streams(&denied, 0, watermark);
            let metadata = f.get("discovery").await;
            assert_eq!(metadata["capabilities"]["issue_details"], "unknown");
            assert_eq!(metadata["projects"], json!([]));
            s.app
                .post(API)
                .acting_as(&f.actor)
                .json(s.settings(f.installation, None))
                .await
                .assert_status(409);
            s.set(WRONG_SCOPE);
            s.app
                .post(API)
                .acting_as(&f.actor)
                .json(s.settings(f.installation, Some(f.id)))
                .await
                .assert_status(403);
            assert!(old == f.sealed().await?);
            assert_eq!(f.get("status").await["state"], "denied");
            s.set(NORMAL);
            s.app
                .post(API)
                .acting_as(&f.actor)
                .json(s.settings(f.installation, Some(f.id)))
                .await
                .assert_ok();
            assert!(old != f.sealed().await?);
            let ready = f.get("status").await;
            assert_eq!(ready["project_ids"], json!([7]));
            assert_eq!(ready["scheduled"], false);
            assert_streams(&ready, 0, watermark);
            assert_eq!(f.do_action("scan").await["state"], "complete");
            assert_eq!(s.requests(), 5);
            Ok(())
        })
        .await
}

#[laravel::test]
async fn retry_after_survives_manual_retries_and_resumes_at_pending_id() -> laravel::Result<()> {
    let s = Server::start().await;
    s.app
        .scope(async || {
            let f = s.approved().await?;
            let id = f.id;
            let busy = f.full(BUSY).await?;
            assert_eq!(busy["error"], "retry_later");
            assert!(busy["streams"][0]["watermark"].is_null() && busy["streams"][1]["watermark"].is_null());
            s.app
                .post(f.url("scan"))
                .acting_as(&f.actor)
                .json(json!({}))
                .await
                .assert_status(409);
            redmine::dispatch_due().await?;
            assert_eq!(s.requests(), 1);
            s.set(NORMAL);
            db::query!(
                "UPDATE sync_redmine_connections SET retry_at=clock_timestamp()-interval '1 second'
            WHERE connection_id={id}"
            )
            .update()
            .await?;
            let result = f.do_action("scan").await;
            assert_eq!(result["state"], "complete");
            assert_streams(&result, 2, &result["streams"][0]["watermark"]);
            assert_eq!(s.requests(), 3);
            Ok(())
        })
        .await
}

#[laravel::test]
async fn moved_issue_requires_one_confirmed_owner_across_approved_projects() -> laravel::Result<()> {
    let s = Server::start().await;
    s.set(BOTH);
    s.app
        .scope(async || {
            let f = s.approved().await?;
            let id = f.id;
            let first = f.do_action("scan").await;
            assert_eq!(first["state"], "complete");
            s.set(MOVED);
            let ambiguous = f.do_action("scan").await;
            assert_eq!(ambiguous["error"], "unverified_ids");
            assert_eq!(ambiguous["streams"][0]["watermark"], first["streams"][0]["watermark"]);
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM sync_redmine_inventory WHERE connection_id={id}
                AND source_id=71 AND verified"
                )
                .scalar::<i64>()
                .await?,
                Some(0)
            );
            let full = f.do_action("scan").await;
            assert_eq!(full["state"], "complete");
            for stream in full["streams"].as_array().unwrap() {
                assert_eq!(stream["entities"], 1);
            }
            assert_eq!(
                db::query!(
                    "SELECT project_id FROM sync_redmine_inventory WHERE connection_id={id}
                AND source_id=71 AND verified"
                )
                .scalar::<i64>()
                .await?,
                Some(8)
            );
            Ok(())
        })
        .await
}

#[laravel::test]
async fn sync_apps_denied_before_discovery_and_disabled_window_cannot_starve_scan() -> laravel::Result<()> {
    let server = Server::start().await;
    server
        .app
        .scope(async || {
            let owner = User::factory().create().await?;
            let org = create_organization_with_defaults(&owner, "Denied discovery", None)
                .await?
                .id as i64;
            let actor = app::actions::sync::wizard::Actor {
                user: owner.id as i64,
                org,
            };
            server
                .app
                .post(API)
                .acting_as(&owner)
                .json(server.settings(999999, None))
                .await
                .assert_status(403);
            for app in app::actions::apps::namespace::SYNC_IDS {
                let provider = &app[5..];
                let installation = super::sync_apps::grant(actor, provider, None).await?;
                if provider == "redmine" {
                    super::sync_apps::change(actor, provider, None, json!({"action":"disable"})).await?;
                }
                server
                    .app
                    .post(API)
                    .acting_as(&owner)
                    .json(server.settings(installation, None))
                    .await
                    .assert_status(403);
            }
            assert_eq!(server.requests_total.load(Ordering::SeqCst), 0);
            server.app.assert_database_empty("sync_connections").await;
            super::sync_apps::fill_disabled().await?;
            let f = server.approved().await?;
            redmine::dispatch_due().await?;
            assert_eq!(server.requests(), 2);
            assert_eq!(f.get("status").await["state"], "complete");
            Ok(())
        })
        .await
}

#[laravel::test]
async fn sync_apps_uninstall_and_relink_preserves_pause_and_unaffected_watermark() -> laravel::Result<()> {
    let server = Server::start().await;
    server
        .app
        .scope(async || {
            let f = server.approved().await?;
            let id = f.id;
            let org = db::query!("SELECT organization_id FROM sync_connections WHERE id={id}")
                .scalar::<i64>()
                .await?
                .unwrap();
            let actor = app::actions::sync::wizard::Actor {
                user: f.actor.id as i64,
                org,
            };
            let signed = f.full(NORMAL).await?;
            let cursor = signed["streams"][0]["watermark"].clone();
            let generation = db::query!("SELECT generation FROM sync_redmine_connections WHERE connection_id={id}")
                .scalar::<i64>()
                .await?
                .unwrap();
            assert_eq!(f.do_action("pause").await["state"], "paused");
            let calls = server.requests_total.load(Ordering::SeqCst);
            super::sync_apps::uninstall(actor).await?;
            assert!(redmine::discovery(actor, id).await.is_err());
            assert!(redmine::request_scan(actor, id, false).await.is_err());
            assert_eq!(redmine::list(actor).await?["connections"], json!([]));
            let replacement = super::sync_apps::grant(actor, "redmine", None).await?;
            assert_ne!(replacement, f.installation);
            assert!(redmine::execute(id, generation).await.is_err());
            assert_eq!(server.requests_total.load(Ordering::SeqCst), calls);
            let renewed: Value = server
                .app
                .post(API)
                .acting_as(&f.actor)
                .json(server.settings(replacement, Some(id)))
                .await
                .assert_ok()
                .json();
            assert_eq!(renewed["connection_id"], id);
            let report = f.get("status").await;
            assert_eq!(report["state"], "paused");
            assert_eq!(report["scheduled"], false);
            assert_streams(&report, 0, &cursor);
            assert!(report["schedule_seal"].is_null());
            assert!(redmine::execute(id, generation).await.is_err());
            let refreshed = f.do_action("scan").await;
            assert_eq!(refreshed["state"], "complete");
            assert_eq!(refreshed["scheduled"], false);
            let seal = refreshed["schedule_seal"].as_str().unwrap();
            let projects = serde_json::from_value::<Vec<i64>>(refreshed["project_ids"].clone()).unwrap();
            assert!(redmine::approve(actor, id, &projects, true, None).await.is_err());
            assert!(redmine::approve(actor, id, &[], true, Some(seal)).await.is_err());
            assert!(
                redmine::approve(actor, id, &projects, true, Some(&"0".repeat(64)))
                    .await
                    .is_err()
            );
            assert_eq!(
                redmine::approve(actor, id, &projects, true, Some(seal)).await?["scheduled"],
                true
            );
            assert!(redmine::approve(actor, id, &projects, true, Some(seal)).await.is_err());
            assert!(redmine::execute(id, generation).await.is_err());
            Ok(())
        })
        .await
}

#[laravel::test]
async fn edit_credentials_update_projects_and_delete_connection() -> laravel::Result<()> {
    let s = Server::start().await;
    s.set(BOTH);
    s.app
        .scope(async || {
            let f = s.approved().await?;
            let id = f.id;
            let other = User::factory().create().await?;
            create_organization_with_defaults(&other, "Other Redmine org", None).await?;

            let scanned = f.do_action("scan").await;
            assert_eq!(scanned["state"], "complete");
            let old_cipher = f.sealed().await?;

            // Refresh discovery without re-entering API key preserves working credentials and complete state.
            let refreshed: Value = s
                .app
                .patch(format!("/admin/sync/redmine/{id}"))
                .acting_as(&f.actor)
                .json(json!({
                    "auth_type": "api_key",
                    "acknowledge_http": true
                }))
                .await
                .assert_ok()
                .json();
            assert_eq!(refreshed["connection_id"], id);
            assert_eq!(refreshed["auth_type"], "api_key");
            assert_eq!(refreshed["base_url"], s.url.trim_end_matches('/'));
            assert_eq!(f.get("status").await["state"], "complete");

            // Failed edit (replacement loses an approved project) returns 403 and preserves previous working state.
            s.set(WRONG_SCOPE);
            s.app
                .patch(format!("/admin/sync/redmine/{id}"))
                .acting_as(&f.actor)
                .json(json!({
                    "auth_type": "api_key",
                    "password": "fixture-key-bad-scope",
                    "acknowledge_http": true
                }))
                .await
                .assert_status(403);
            assert_eq!(f.get("status").await["state"], "complete");

            // Switching auth type without providing a new password is rejected (422).
            s.set(BOTH);
            s.app
                .patch(format!("/admin/sync/redmine/{id}"))
                .acting_as(&f.actor)
                .json(json!({
                    "auth_type": "basic",
                    "username": "alice",
                    "acknowledge_http": true
                }))
                .await
                .assert_status(422);

            // Rotating API key updates settings_cipher and clears stale bounds while keeping approved projects.
            s.app
                .patch(format!("/admin/sync/redmine/{id}"))
                .acting_as(&f.actor)
                .json(json!({
                    "auth_type": "api_key",
                    "password": "fixture-key-rotated",
                    "acknowledge_http": true
                }))
                .await
                .assert_ok();
            assert_ne!(old_cipher, f.sealed().await?);
            assert_eq!(f.get("status").await["project_ids"], json!([7, 8]));

            // Updating approved projects removes #8 and preserves #7's staged inventory; toggling schedule works.
            let updated_scope: Value = s
                .app
                .patch(format!("/admin/sync/redmine/{id}/projects"))
                .acting_as(&f.actor)
                .json(json!({
                    "project_ids": [7],
                    "scheduled": false
                }))
                .await
                .assert_ok()
                .json();
            assert_eq!(updated_scope["project_ids"], json!([7]));
            assert_eq!(updated_scope["scheduled"], false);
            assert_eq!(updated_scope["state"], "ready");
            assert_eq!(updated_scope["streams"].as_array().unwrap().len(), 2);

            // Re-adding #8 adds its streams cleanly.
            let expanded_scope: Value = s
                .app
                .patch(format!("/admin/sync/redmine/{id}/projects"))
                .acting_as(&f.actor)
                .json(json!({
                    "project_ids": [7, 8],
                    "scheduled": true
                }))
                .await
                .assert_ok()
                .json();
            assert_eq!(expanded_scope["project_ids"], json!([7, 8]));
            assert_eq!(expanded_scope["scheduled"], true);
            assert_eq!(expanded_scope["streams"].as_array().unwrap().len(), 4);

            // Another org cannot edit or delete this connection.
            s.app
                .delete(format!("/admin/sync/redmine/{id}"))
                .acting_as(&other)
                .await
                .assert_status(404);

            // Owner deletes the connection cleanly and can reconnect the same Redmine server fresh.
            let deleted: Value = s
                .app
                .delete(format!("/admin/sync/redmine/{id}"))
                .acting_as(&f.actor)
                .await
                .assert_ok()
                .json();
            assert_eq!(deleted["deleted"], true);
            assert_eq!(
                s.app
                    .get("/admin/sync/redmine")
                    .acting_as(&f.actor)
                    .await
                    .assert_ok()
                    .json()["connections"],
                json!([])
            );
            let recreated: Value = s
                .app
                .post(API)
                .acting_as(&f.actor)
                .json(s.settings(f.installation, None))
                .await
                .assert_ok()
                .json();
            assert_ne!(recreated["connection_id"].as_i64().unwrap(), id);
            Ok(())
        })
        .await
}

#[laravel::test]
async fn manual_scan_auto_chains_batches_until_all_details_complete() -> laravel::Result<()> {
    let s = Server::start().await;
    s.set(MANY);
    s.app
        .scope(async || {
            let f = s.approved().await?;
            // Disable recurring schedule so we prove manual scan still chains batches until complete.
            let id = f.id;
            db::query!("UPDATE sync_redmine_connections SET scheduled=false WHERE connection_id={id}")
                .update()
                .await?;
            let result = f.do_action("scan").await;
            assert_eq!(result["state"], "complete");
            assert_eq!(s.requests(), 55);
            for stream in result["streams"].as_array().unwrap() {
                assert_eq!(stream["entities"], 55);
                assert!(stream["watermark"].is_string());
            }
            Ok(())
        })
        .await
}
