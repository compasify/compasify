//! Isolated synthetic exports. Real SQL adapters are exercised in a separate
//! mandatory operator profile; a tagged byte string is not SQL engine proof.
#[path = "../../crates/sync-redmine/tests/support/mod.rs"]
mod spool;

use app::{
    actions::{
        organizations::bootstrap::create_organization_with_defaults,
        sync::{
            self,
            graph::{self, Bindings, Input},
            snapshot::{self, Preview},
            wizard::Actor,
        },
    },
    models::{OrgRole, OrganizationMember, PersonalApiToken, User},
};
use integration_sync::Timestamp;
use laravel::{db, model::create, testing::prelude::*};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::PathBuf};
use sync_redmine::{
    graph::Manifest,
    snapshot::{self as reader, IssueTimes, Trust, Verified},
};

const BASE: &str = "https://redmine.example.invalid/";
const FIRST: &str = "2025-09-01T01:02:03.123456Z";
const UPDATED: &str = "2025-09-30T12:30:00Z";
const NOTE: &str = "2025-09-10T09:00:01.123456Z";
const FREEZE: &str = "2025-10-01T00:00:00Z";

pub(super) fn complete() -> Manifest {
    let mut graph = super::graph::snapshot();
    graph.users.push(sync_redmine::graph::Named {
        id: 11,
        name: "Retained author".into(),
    });
    graph.content[1]["position"] = json!(1);
    graph.content[2]["position"] = json!(2);
    graph.content.insert(
        1,
        json!({"kind":"journal","id":96,"author_id":11,"issue_id":71,"position":0,
        "created_on":UPDATED,"private_notes":false,"notes":"Historical amendment",
        "details":[{"property":"attr","name":"subject","old_value":"Before","new_value":"After"}]}),
    );
    graph
        .content
        .push(json!({"kind":"time_entry","id":100,"author_id":10,"issue_id":71,
        "created_on":UPDATED,"activity_id":16,"started_at":NOTE,"minutes":31,"comments":"Original entry"}));
    graph
}

fn fixtures(graph: Manifest, fingerprint: String, freeze: Timestamp, source: &str) -> (Vec<u8>, Trust) {
    let clock = IssueTimes {
        created_on: FIRST.parse().unwrap(),
        updated_on: UPDATED.parse().unwrap(),
    };
    spool::sample(
        graph,
        BTreeMap::from([(71, clock), (72, clock)]),
        fingerprint,
        freeze,
        source,
    )
}
pub(super) fn archive(graph: Manifest, fingerprint: String, freeze: Timestamp) -> Verified {
    let (bytes, trust) = fixtures(graph, fingerprint, freeze, "archive");
    reader::read(bytes.as_slice(), &trust).unwrap()
}

pub(super) async fn offline() -> laravel::Result<(Actor, i64, Bindings)> {
    let owner = User::factory().create().await?;
    let name = laravel::str::random(16);
    create_organization_with_defaults(&owner, &name, None).await?;
    let (actor, map) = super::graph::setup(owner.id as i64).await?;
    let installation = super::sync_apps::grant(actor, "redmine", None).await?;
    let id = snapshot::register(actor, &fingerprint(), installation, None).await?;
    assert!(
        snapshot::register(actor, &fingerprint(), installation, None)
            .await
            .is_err()
    );
    Ok((actor, id, map))
}

async fn mirror(actor: Actor, connection: i64, map: &Bindings, source: Input) -> laravel::Result<()> {
    let preview = Box::pin(graph::preview(actor, connection, source.clone(), map.clone())).await?;
    let revision = Box::pin(graph::approve(actor, connection, source.clone(), map.clone(), &preview)).await?;
    let report = Box::pin(graph::apply(actor, connection, revision, source, map.clone())).await?;
    assert!(!report.replay);
    assert_eq!(report.context.issues.len(), 2);
    Ok(())
}

async fn state(id: i64) -> laravel::Result<String> {
    Ok(db::query!("SELECT state FROM sync_snapshot_runs WHERE id={id}")
        .scalar::<String>()
        .await?
        .unwrap())
}

async fn verify(actor: Actor, connection: i64, p: &Preview) -> laravel::Result<()> {
    let operation = p.operation_id;
    assert_eq!(state(operation).await?, "completed");
    assert_eq!(snapshot::status(actor, operation).await?["state"], "completed");
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_runs r JOIN sync_checkpoints c USING(connection_id,scope)
        WHERE r.connection_id={connection} AND r.mode='cutover' AND r.state='completed' AND c.sealed
          AND c.cursor_token IS NOT NULL AND c.scope='redmine:snapshot:'||(SELECT snapshot_hash FROM sync_snapshot_runs
          WHERE id={operation})"
        )
        .scalar::<i64>()
        .await?,
        Some(1)
    );
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_issue_origins o JOIN issues i ON i.id=o.issue_id
        JOIN sync_historical_authors a ON a.id=o.author_id WHERE o.connection_id={connection} AND a.source_id='9'
        AND i.created_at={FIRST}::text::timestamptz AND i.updated_at={UPDATED}::text::timestamptz"
        )
        .scalar::<i64>()
        .await?,
        Some(2)
    );
    assert_eq!(db::query!("SELECT count(*) FROM sync_graph_content c JOIN sync_historical_authors a ON a.id=c.author_id
        LEFT JOIN comments n ON n.id=c.comment_id LEFT JOIN worklogs w ON w.id=c.worklog_id
        LEFT JOIN sync_graph_blobs f ON f.attachment_id=c.attachment_id
        WHERE c.connection_id={connection} AND CASE c.source_id
          WHEN 90 THEN c.kind='attachment' AND a.source_id='9' AND c.created_on={UPDATED}::text::timestamptz
            AND f.sha256='ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad'
          WHEN 96 THEN c.kind='journal' AND c.position=0 AND a.source_id='11' AND a.user_id IS NULL
            AND c.created_on={UPDATED}::text::timestamptz AND n.created_at=c.created_on AND n.body_text='Historical amendment'
            AND EXISTS(SELECT 1 FROM issue_activities d WHERE d.sync_content_id=c.id AND d.field_name='attr:subject'
                AND d.old_display='Before' AND d.new_display='After' AND d.created_at=c.created_on)
          WHEN 97 THEN c.kind='journal' AND c.position=1 AND a.source_id='9' AND c.created_on={UPDATED}::text::timestamptz
            AND n.body_text='Visible' AND EXISTS(SELECT 1 FROM issue_activities d WHERE d.sync_content_id=c.id
                AND d.field_name='cf:1' AND d.old_display='initial' AND d.new_display='changed' AND d.created_at=c.created_on)
          WHEN 98 THEN c.kind='journal' AND c.position=2 AND a.source_id='10' AND a.user_id IS NULL
            AND c.created_on={UPDATED}::text::timestamptz AND c.private_cipher LIKE 'v1:%' AND c.comment_id IS NULL
          WHEN 100 THEN c.kind='time_entry' AND a.source_id='10' AND a.user_id IS NULL
            AND c.created_on={UPDATED}::text::timestamptz AND w.time_spent_minutes=31 AND w.created_at=c.created_on
            AND w.started_at={NOTE}::text::timestamptz
          ELSE false END").scalar::<i64>().await?,Some(5));
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_issue_origins o JOIN notifications n ON n.issue_id=o.issue_id
        WHERE o.connection_id={connection}"
        )
        .scalar::<i64>()
        .await?,
        Some(0)
    );
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_issue_origins o JOIN issues i ON i.id=o.issue_id
        WHERE o.connection_id={connection} AND i.time_spent_minutes=31"
        )
        .scalar::<i64>()
        .await?,
        Some(1)
    );
    assert_eq!(graph::read_fields(actor, connection, 71).await?.len(), 13);
    Ok(())
}

pub(super) async fn finish(actor: Actor, connection: i64, p: Preview) -> laravel::Result<()> {
    assert_eq!((p.active, p.deleted, p.anonymized), (1, 1, 1));
    assert!(p.ready && p.rows == p.staged);
    let id = p.operation_id;
    assert!(Box::pin(snapshot::dispatch(actor, id, "different seal")).await.is_err());
    Box::pin(snapshot::dispatch(actor, id, &p.seal)).await?;
    Box::pin(snapshot::execute(id)).await?;
    Box::pin(snapshot::execute(id)).await?;
    Box::pin(snapshot::dispatch(actor, id, &p.seal)).await?;
    Box::pin(verify(actor, connection, &p)).await?;
    Ok(())
}

#[laravel::test]
async fn snapshot_rest_history_recovery_after_interruption_and_sealed_replay() -> laravel::Result<()> {
    let s = super::redmine::Server::start().await;
    s.app
        .scope(async || {
            let (owner, connection) = s.approved_graph().await?;
            let (actor, map) = super::graph::setup(owner.id as i64).await?;
            Box::pin(mirror(actor, connection, &map, Input::Rest(super::graph::catalog()))).await?;
            let pin = db::query!("SELECT instance_fingerprint FROM sync_connections WHERE id={connection}")
                .scalar::<String>()
                .await?
                .unwrap();
            let now = Timestamp::now();
            let freeze = Timestamp::new(now.as_second(), now.subsec_nanosecond() / 1000 * 1000).unwrap();
            let source = || archive(complete(), pin.clone(), freeze);
            let stale = archive(complete(), pin.clone(), FREEZE.parse().unwrap());
            assert!(
                Box::pin(snapshot::stage(actor, connection, stale, map.clone(), 16))
                    .await
                    .is_err()
            );
            for created in [true, false] {
                let mut clocks = BTreeMap::from([71, 72].map(|id| {
                    (
                        id,
                        IssueTimes {
                            created_on: FIRST.parse().unwrap(),
                            updated_on: UPDATED.parse().unwrap(),
                        },
                    )
                }));
                let changed = clocks.get_mut(&71).unwrap();
                if created {
                    changed.created_on = "2025-08-20T00:00:00Z".parse().unwrap();
                } else {
                    changed.updated_on = NOTE.parse().unwrap();
                }
                let (bytes, trust) = spool::sample(complete(), clocks, pin.clone(), freeze, "archive");
                let data = reader::read(bytes.as_slice(), &trust).unwrap();
                assert!(
                    Box::pin(snapshot::stage(actor, connection, data, map.clone(), 16))
                        .await
                        .is_err()
                );
            }
            let p = Box::pin(snapshot::stage(actor, connection, source(), map.clone(), 17)).await?;
            let id = p.operation_id;
            assert_eq!((p.staged, p.ready), (17, false));
            assert!(Box::pin(snapshot::dispatch(actor, id, &p.seal)).await.is_err());
            assert_eq!(state(id).await?, "staging");
            let resumed = Box::pin(snapshot::stage(actor, connection, source(), map, 1000)).await?;
            assert_eq!(resumed.operation_id, id);
            assert_eq!(resumed.seal, p.seal);
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM sync_snapshot_rows WHERE operation_id={id}
            AND payload_cipher LIKE 'v1:%'"
                )
                .scalar::<i64>()
                .await?,
                Some(resumed.rows)
            );
            Box::pin(finish(actor, connection, resumed)).await?;
            let issue = db::query!(
                "SELECT issue_id FROM sync_issue_origins WHERE connection_id={connection} AND source_id='71'"
            )
            .scalar::<i64>()
            .await?
            .unwrap();
            let key = db::query!("SELECT key FROM issues WHERE id={issue}")
                .scalar::<String>()
                .await?
                .unwrap();
            let web: serde_json::Value = s
                .app
                .get(format!("/issues/{issue}/activity"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .json();
            let raw = format!("jc_test_{}", laravel::str::random(30));
            create!(PersonalApiToken {
                user_id: owner.id,
                name: "Synthetic snapshot read",
                token_prefix: &raw[..12],
                token_hash: &hex::encode(Sha256::digest(raw.as_bytes())),
                scopes: laravel::db::Json(vec!["read".to_owned()]),
                last_used_at: None,
                expires_at: None,
            })
            .await?;
            let api: serde_json::Value = s
                .app
                .get(format!("/api/v1/issues/{key}/comments"))
                .header("Authorization", &format!("Bearer {raw}"))
                .await
                .assert_ok()
                .json();
            for result in [&web["comments"], &api] {
                assert_eq!(result.as_array().unwrap().len(), 2);
                assert_eq!(result[0]["body_text"], "Historical amendment");
                assert_eq!(result[0]["author"]["name"], "Retained author");
                assert_eq!(result[1]["body_text"], "Visible");
                assert!(!result.to_string().contains("Restricted"));
            }
            let attachment = db::query!("SELECT id FROM attachments WHERE issue_id={issue}")
                .scalar::<i64>()
                .await?
                .unwrap();
            s.app
                .get(format!("/attachments/{attachment}"))
                .acting_as(&owner)
                .await
                .assert_ok()
                .assert_see("abc");
            assert!(sync::redmine::request_scan(actor, connection, false).await.is_err());
            Ok(())
        })
        .await
}

#[laravel::test]
async fn snapshot_rejects_prior_exchange_even_after_downgrade_to_mirror() -> laravel::Result<()> {
    use app::actions::sync::exchange;
    use sync_redmine::bridge::{Note, Remote, Sandbox};

    let s = super::redmine::Server::isolated(None, true).await;
    s.app
        .scope(async || {
            let (owner, connection) = s.approved_graph().await?;
            let (actor, map) = super::graph::setup(owner.id as i64).await?;
            Box::pin(mirror(actor, connection, &map, Input::Rest(super::graph::catalog()))).await?;
            let pin = db::query!("SELECT instance_fingerprint FROM sync_connections WHERE id={connection}")
                .scalar::<String>()
                .await?
                .unwrap();
            let now = Timestamp::now();
            let freeze = Timestamp::new(now.as_second(), now.subsec_nanosecond() / 1000 * 1000).unwrap();
            let mut graph = complete();
            graph
                .content
                .push(json!({"kind":"journal","id":101,"author_id":9,"issue_id":71,
                "position":3,"created_on":UPDATED,"private_notes":false,"notes":"Supplement","details":[]}));
            let source = || archive(graph.clone(), pin.clone(), freeze);
            let p = Box::pin(snapshot::stage(actor, connection, source(), map.clone(), 1000)).await?;
            assert!(p.ready);
            let id = p.operation_id;

            // A staged export is not an exclusive reservation. The exchange can
            // receive the same journal before an operator approves the cutover.
            let remote = Sandbox::register(
                &s.url,
                "compasify-m12-bridge-sandbox-v1",
                (71..=72)
                    .map(|key| Remote::fixture(key, 7, format!("Restored {key}"), 3, [9].into(), 9))
                    .collect(),
            )
            .unwrap();
            Box::pin(exchange::configure(actor, connection, 0, "bidirectional", "queue")).await?;
            remote
                .edit(71, |r| {
                    r.revision += 1;
                    r.notes.push(Note {
                        id: 101,
                        author_id: 9,
                        private: false,
                        created_at: UPDATED.parse().unwrap(),
                        body: "Supplement".into(),
                        origin: None,
                    });
                })
                .unwrap();
            Box::pin(exchange::execute(connection, 1)).await?;
            Box::pin(exchange::configure(actor, connection, 1, "mirror", "queue")).await?;
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM sync_exchange_notes n JOIN comments c ON c.id=n.comment_id
                    WHERE n.connection_id={connection} AND n.source_id=101 AND c.body_text='Supplement'"
                )
                .scalar::<i64>()
                .await?,
                Some(1)
            );
            assert!(
                Box::pin(snapshot::stage(actor, connection, source(), map, 1000))
                    .await
                    .is_err()
            );
            assert!(Box::pin(snapshot::dispatch(actor, id, &p.seal)).await.is_err());
            assert_eq!(state(id).await?, "ready");

            // An older release may already have queued this operation.
            db::query!("UPDATE sync_snapshot_runs SET state='queued' WHERE id={id}")
                .update()
                .await?;
            assert!(Box::pin(snapshot::dispatch(actor, id, &p.seal)).await.is_err());
            assert!(Box::pin(snapshot::execute(id)).await.is_err());
            assert_eq!(state(id).await?, "queued");
            Box::pin(snapshot::withdraw(actor, id, &p.seal)).await?;
            assert_eq!(
                db::query!(
                    "SELECT count(*) FROM comments c JOIN sync_issue_origins o ON o.issue_id=c.issue_id
                    WHERE o.connection_id={connection} AND c.body_text='Supplement'"
                )
                .scalar::<i64>()
                .await?,
                Some(1)
            );
            Ok(())
        })
        .await
}

pub(super) fn fingerprint() -> String {
    hex::encode(Sha256::digest(BASE.as_bytes()))
}

pub(super) fn local_app() -> Application {
    app::testing::configure()
        .with_env("APP_KEY", "0123456789abcdef0123456789abcdef")
        .create()
}

#[laravel::test]
async fn snapshot_offline_denies_unbound_originals_and_restores_on_late_failure() -> laravel::Result<()> {
    local_app()
        .scope(async || {
            let (actor, connection, map) = offline().await?;
            let trust = || FREEZE.parse::<Timestamp>().unwrap();
            let wrong = archive(complete(), "0".repeat(64), trust());
            assert!(
                Box::pin(snapshot::stage(actor, connection, wrong, map.clone(), 1000))
                    .await
                    .is_err()
            );
            let mut spoof = map.clone();
            spoof.users.insert(10, actor.user);
            assert!(
                Box::pin(snapshot::stage(
                    actor,
                    connection,
                    archive(complete(), fingerprint(), trust()),
                    spoof,
                    1000
                ))
                .await
                .is_err()
            );
            let mut invalid = complete();
            invalid
                .relations
                .push(json!({"id":80,"issue_id":71,"issue_to_id":99,"relation_type":"blocks"}));
            let preview = Box::pin(snapshot::stage(
                actor,
                connection,
                archive(invalid, fingerprint(), trust()),
                map.clone(),
                1000,
            ))
            .await?;
            let id = preview.operation_id;
            // The invalid cross-scope edge is surfaced after materialization; direct
            // execution returns the original error whether queue dispatch was inline or deferred.
            let _ = Box::pin(snapshot::dispatch(actor, id, &preview.seal)).await;
            if state(id).await? == "queued" {
                assert!(Box::pin(snapshot::execute(id)).await.is_err());
            }
            assert_eq!(state(id).await?, "restored");
            assert_eq!(
                db::query!("SELECT count(*) FROM sync_runs WHERE connection_id={connection}")
                    .scalar::<i64>()
                    .await?,
                Some(0)
            );
            let org = actor.org;
            assert_eq!(
                db::query!("SELECT count(*) FROM issues WHERE organization_id={org}")
                    .scalar::<i64>()
                    .await?,
                Some(0)
            );
            let candidate = Box::pin(snapshot::stage(
                actor,
                connection,
                archive(complete(), fingerprint(), trust()),
                map,
                1000,
            ))
            .await?;
            Box::pin(finish(actor, connection, candidate)).await
        })
        .await
}

fn absolute(name: &str) -> PathBuf {
    let p = PathBuf::from(std::env::var_os(name).expect("explicit isolated fixture path required"));
    assert!(p.is_absolute());
    p
}

#[test]
#[ignore = "prepares synthetic rows for the mandatory isolated PostgreSQL, MySQL and archive profile"]
fn snapshot_export_rows() {
    use std::io::Write;
    let dir = absolute("M12_SNAPSHOT_EXPORT_DIR");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    let save = |name: String, bytes: &[u8]| {
        std::fs::File::create_new(dir.join(name))
            .unwrap()
            .write_all(bytes)
            .unwrap();
    };
    for kind in ["postgresql-18", "mysql-8.4", "archive"] {
        let (bytes, trust) = fixtures(complete(), fingerprint(), FREEZE.parse().unwrap(), kind);
        save(
            format!("{kind}.{}", if kind == "archive" { "tar" } else { "rows" }),
            &bytes,
        );
        save(format!("{kind}.trust"), &serde_json::to_vec(&trust).unwrap());
    }
}

#[laravel::test]
#[ignore = "requires all 3 independently prepared isolated SQL and archive inputs; run explicitly"]
async fn snapshot_verified_engines() -> laravel::Result<()> {
    local_app()
        .scope(async || {
            for (source, prefix) in [
                ("postgresql-18", "M12_PG"),
                ("mysql-8.4", "M12_MYSQL"),
                ("archive", "M12_TAR"),
            ] {
                let trust: Trust =
                    serde_json::from_reader(std::fs::File::open(absolute(&format!("{prefix}_TRUST"))).unwrap())
                        .unwrap();
                let path = absolute(&format!("{prefix}_ARCHIVE"));
                let expected = fixtures(complete(), fingerprint(), FREEZE.parse().unwrap(), source).1;
                assert_eq!(trust.manifest_sha256, expected.manifest_sha256);
                for replay in [false, true] {
                    let input = reader::read(std::fs::File::open(&path).unwrap(), &trust).unwrap();
                    let (actor, connection, map) = offline().await?;
                    if replay {
                        Box::pin(mirror(
                            actor,
                            connection,
                            &map,
                            Input::Snapshot(super::graph::snapshot()),
                        ))
                        .await?;
                    }
                    let preview = Box::pin(snapshot::stage(actor, connection, input, map, usize::MAX)).await?;
                    Box::pin(finish(actor, connection, preview)).await?;
                }
            }
            Ok(())
        })
        .await
}

#[laravel::test]
async fn snapshot_revoked_actor_is_recoverable_but_not_replaced() -> laravel::Result<()> {
    local_app()
        .scope(async || {
            let (actor, connection, map) = offline().await?;
            let p = Box::pin(snapshot::stage(
                actor,
                connection,
                archive(complete(), fingerprint(), FREEZE.parse().unwrap()),
                map,
                1000,
            ))
            .await?;
            let id = p.operation_id;
            let org = actor.org;
            let old = actor.user;
            let replacement = User::factory().create().await?;
            create!(OrganizationMember {
                organization_id: org as u64,
                user_id: replacement.id,
                role: OrgRole::Owner,
                joined_at: laravel::now(),
            })
            .await?;
            let owner = Actor {
                org,
                user: replacement.id as i64,
            };
            db::query!("UPDATE sync_snapshot_runs SET state='queued' WHERE id={id}")
                .update()
                .await?;
            assert!(snapshot::withdraw(owner, id, &p.seal).await.is_err());
            db::query!("UPDATE organization_members SET role='member' WHERE user_id={old} AND organization_id={org}")
                .update()
                .await?;
            assert!(Box::pin(snapshot::execute(id)).await.is_err());
            assert!(Box::pin(snapshot::dispatch(owner, id, &p.seal)).await.is_err());
            Box::pin(snapshot::withdraw(owner, id, &p.seal)).await?;
            assert_eq!(state(id).await?, "ready");
            assert!(Box::pin(snapshot::dispatch(owner, id, &p.seal)).await.is_err());
            Ok(())
        })
        .await
}

#[laravel::test(app = app::testing::create)]
async fn snapshot_concurrent_resumes_share_one_staged_upload(_app: Application) -> laravel::Result<()> {
    // The outer test normally binds a single connection. Run the two
    // resumptions in the same leased test slot with independent transactions.
    let (slot, url) = super::snapshot_fence::leased_database().await?;
    let server = super::redmine::Server::isolated(Some(url.as_str()), false).await;
    server.app.boot().await?;
    server
        .app
        .scope(async || {
            assert_eq!(
                db::query!("SELECT current_database()::text").scalar::<String>().await?,
                Some(slot)
            );
            let (actor, connection, map) = offline().await?;
            let stage = |limit| {
                Box::pin(snapshot::stage(
                    actor,
                    connection,
                    archive(complete(), fingerprint(), FREEZE.parse().unwrap()),
                    map.clone(),
                    limit,
                ))
            };
            let first = stage(1).await?;
            let id = first.operation_id;
            assert!(!first.ready && first.staged == 1);
            let (a, b) = tokio::time::timeout(std::time::Duration::from_secs(30), async {
                tokio::join!(stage(1), stage(1))
            })
            .await
            .expect("bounded stage resumes must finish");
            for progress in [a?, b?] {
                assert_eq!(progress.operation_id, id);
                assert_eq!(progress.seal, first.seal);
                assert!(!progress.ready && (2..=3).contains(&progress.staged));
            }
            let ready = stage(usize::MAX).await?;
            assert_eq!(ready.operation_id, id);
            assert_eq!(ready.seal, first.seal);
            assert!(ready.ready && ready.staged == ready.rows);
            assert_eq!(state(id).await?, "ready");
            assert_eq!(
                db::query!("SELECT count(*) FROM sync_snapshot_runs WHERE connection_id={connection}")
                    .scalar::<i64>()
                    .await?,
                Some(1)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM sync_snapshot_rows WHERE operation_id={id}")
                    .scalar::<i64>()
                    .await?,
                Some(ready.rows)
            );
            // Keep immutable tenant history until slot disposal. Remove only this fixture’s active resources.
            let org = actor.org;
            super::sync_apps::uninstall(actor).await?;
            db::query!("DELETE FROM sync_app_links WHERE connection_id={connection}")
                .delete()
                .await?;
            db::query!("DELETE FROM sync_connections WHERE organization_id={org}")
                .delete()
                .await?;
            db::query!("DELETE FROM projects WHERE organization_id={org}")
                .delete()
                .await?;
            Ok(())
        })
        .await
}

#[laravel::test]
async fn sync_apps_stale_cutover_denied_but_status_and_withdraw_retained() -> laravel::Result<()> {
    local_app()
        .scope(async || {
            let (actor, id, map) = offline().await?;
            let target = map.projects[&8];
            assert_eq!(map.projects.len(), 2);
            assert_ne!(target, map.projects[&7]);
            super::sync_apps::change(actor, "redmine", Some(target), json!({"action":"block"})).await?;
            assert!(snapshot::preflight(actor, id, &map).await.is_err());
            assert!(
                Box::pin(snapshot::stage(
                    actor,
                    id,
                    archive(complete(), fingerprint(), FREEZE.parse().unwrap()),
                    map.clone(),
                    1000
                ))
                .await
                .is_err()
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM sync_snapshot_runs WHERE connection_id={id}")
                    .scalar::<i64>()
                    .await?,
                Some(0)
            );
            assert_eq!(
                db::query!("SELECT count(*) FROM sync_issue_origins WHERE connection_id={id}")
                    .scalar::<i64>()
                    .await?,
                Some(0)
            );
            super::sync_apps::change(actor, "redmine", Some(target), json!({"action":"inherit"})).await?;
            let preview = Box::pin(snapshot::stage(
                actor,
                id,
                archive(complete(), fingerprint(), FREEZE.parse().unwrap()),
                map.clone(),
                1000,
            ))
            .await?;
            let op = preview.operation_id;
            db::query!("UPDATE sync_snapshot_runs SET state='queued' WHERE id={op}")
                .update()
                .await?;
            super::sync_apps::change(actor, "redmine", None, json!({"action":"disable"})).await?;
            assert!(snapshot::execute(op).await.is_err());
            assert_eq!(snapshot::status(actor, op).await?["state"], "queued");
            snapshot::withdraw(actor, op, &preview.seal).await?;
            assert_eq!(snapshot::status(actor, op).await?["state"], "ready");
            assert!(snapshot::preflight(actor, id, &map).await.is_err());
            super::sync_apps::change(actor, "redmine", None, json!({"action":"enable"})).await?;
            assert!(snapshot::dispatch(actor, op, &preview.seal).await.is_err());
            Ok(())
        })
        .await
}
