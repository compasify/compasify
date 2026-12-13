//! Synthetic only. Independent expected IDs and target reads, not ledger counts.
//! No real destination authority, real users, or production readiness claimed.
#[path = "../../crates/sync-redmine/tests/support/acceptance.rs"]
mod dossier;
use super::{graph as fixtures, redmine::Server, snapshot as exports};
use app::actions::sync::{
    exchange,
    graph::{self, Bindings, Input},
    redmine, snapshot,
    wizard::Actor,
};
use integration_sync::{
    Timestamp,
    acceptance::{Inventory, Record, compare},
};
use laravel::{db, testing::prelude::*};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sync_redmine::{
    acceptance,
    bridge::{Remote, Sandbox},
    graph::{Manifest, Named},
};

const AT: &str = "2025-09-30T12:30:00Z";
const KINDS: &[&str] = &[
    "project",
    "issue",
    "relation",
    "wiki",
    "attachment",
    "journal",
    "time_entry",
];

fn fixture(mut m: Manifest) -> Manifest {
    m.statuses.push(Named {
        id: 5,
        name: "Closed".into(),
    });
    if let Some(closed) = m.issues.iter_mut().find(|i| i.id == 72) {
        closed.status_id = 5;
        closed.done_ratio = 100;
    }
    m.content.insert(
        1,
        json!({"kind":"wiki","id":80,"project_id":8,"title":"Child guide","author_id":9,
      "created_on":AT,"private":false,"text":"Run sheet","format":"markdown"}),
    );
    m
}

fn supplemental() -> Manifest {
    let mut m = fixture(fixtures::catalog());
    // The synthetic operator supplies an independently approved time-entry
    // inventory. REST discovery alone cannot establish its completeness.
    m.content.push(
        json!({"kind":"time_entry","id":100,"issue_id":71,"minutes":31,"author_id":10,
      "activity_id":16,"created_on":AT,"started_at":"2025-09-10T09:00:01.123456Z","comments":"Original entry"}),
    );
    m
}

async fn bind_closed(actor: Actor, map: &mut Bindings) -> laravel::Result<()> {
    let org = actor.org;
    let done = db::query!("SELECT id FROM statuses WHERE organization_id={org} AND slug='done'")
        .scalar::<i64>()
        .await?
        .unwrap();
    map.statuses.insert(5, done);
    Ok(())
}

async fn authorize(actor: Actor, id: i64, map: &Bindings, catalog: &Manifest) -> laravel::Result<i64> {
    let source = Input::Rest(catalog.clone());
    let dry = Box::pin(graph::preview(actor, id, source.clone(), map.clone())).await?;
    assert_eq!((dry.projects, dry.issues, dry.fields, dry.relations), (2, 2, 13, 1));
    Box::pin(graph::approve(actor, id, source, map.clone(), &dry)).await
}

async fn approve_append(actor: Actor, id: i64, map: &Bindings, catalog: &Manifest) -> laravel::Result<i64> {
    let dry = Box::pin(graph::preview(actor, id, Input::Rest(catalog.clone()), map.clone())).await?;
    Box::pin(graph::approve_rest_history(
        actor,
        id,
        catalog.clone(),
        map.clone(),
        &dry,
    ))
    .await
}

async fn initial(server: &Server) -> laravel::Result<(Actor, i64, Bindings, i64)> {
    let (user, id) = server.rehearsal().await?;
    let (actor, mut map) = fixtures::setup(user.id as i64).await?;
    bind_closed(actor, &mut map).await?;
    let data = fixture(fixtures::catalog());
    let rev = Box::pin(authorize(actor, id, &map, &data)).await?;
    server.app.assert_database_empty("issues").await;
    let report = Box::pin(graph::apply(actor, id, rev, Input::Rest(data), map.clone())).await?;
    assert!(!report.replay);
    assert_eq!(report.unresolved_edges, 0);
    Ok((actor, id, map, report.context.issues[&71]))
}

#[derive(db::FromRow)]
struct Actual {
    kind: String,
    source: String,
    value: String,
}
fn record(kind: &str, source: &str, value: &str) -> Record {
    Record {
        kind: kind.into(),
        id: source.into(),
        digest: hex::encode(Sha256::digest(value.as_bytes())),
    }
}

// Compare selected evidence *from native targets*, separately from the
// complete operator dossier. No target row or ledger supplies a denominator.
async fn reconcile(actor: Actor, id: i64, cutover: bool) -> laravel::Result<()> {
    let org = actor.org;
    let build = |records| Inventory {
        kinds: KINDS.iter().map(|s| s.to_string()).collect(),
        records,
    };
    let expected = build(vec![
        record("project", "7", "root"),
        record("project", "8", "7"),
        record("issue", "71", "Restored 71:70:31"),
        record("issue", "72", "Restored 72:100:0"),
        record("relation", "79", "71:72:precedes:3"),
        record("wiki", "80", "Child guide:Run sheet"),
        record(
            "attachment",
            "90",
            "71:3:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        record("journal", "97", "9:Visible"),
        record("journal", "98", "10:sealed"),
        if cutover {
            record("journal", "96", "11:Historical amendment")
        } else {
            record("journal", "99", "9:Added after mirror")
        },
        record("time_entry", "100", "10:31:Original entry"),
    ]);
    let rows=db::query!("SELECT 'project'::text AS kind,g.source_id::text AS source,COALESCE(g.parent_id::text,'root') AS value
    FROM sync_graph_projects g JOIN projects p ON p.id=g.project_id AND p.organization_id={org} WHERE g.connection_id={id}
    UNION ALL SELECT 'issue',COALESCE(o.source_id,'orphan'),concat_ws(':',i.summary,t.done_ratio,i.time_spent_minutes)
    FROM issues i JOIN sync_graph_projects g ON i.project_id=g.project_id
    LEFT JOIN sync_issue_origins o ON o.issue_id=i.id AND o.connection_id=g.connection_id
    LEFT JOIN sync_graph_issues t ON t.issue_id=i.id AND t.connection_id=g.connection_id
    WHERE g.connection_id={id} AND i.organization_id={org} AND i.deleted_at IS NULL
    UNION ALL SELECT 'relation',COALESCE(e.relation_id::text,'orphan'),concat_ws(':',a.source_id,b.source_id,l.link_type,l.delay_days)
    FROM issue_links l JOIN sync_issue_origins a ON a.issue_id=l.source_issue_id AND a.connection_id={id}
    LEFT JOIN sync_issue_origins b ON b.issue_id=l.target_issue_id AND b.connection_id={id}
    LEFT JOIN sync_relation_effects e ON e.target_id=l.id AND e.connection_id={id}
    UNION ALL SELECT c.kind,c.source_id::text,
      CASE c.kind WHEN 'wiki' THEN concat_ws(':',p.title,btrim(p.content_stripped))
      WHEN 'journal' THEN concat_ws(':',h.source_id,CASE WHEN n.id IS NULL AND c.private_cipher IS NOT NULL THEN 'sealed' ELSE n.body_text END)
      WHEN 'attachment' THEN concat_ws(':',o.source_id,a.size_bytes,f.sha256)
      WHEN 'time_entry' THEN concat_ws(':',h.source_id,w.time_spent_minutes,w.description) ELSE 'unknown' END
    FROM sync_graph_content c JOIN sync_historical_authors h ON h.id=c.author_id
    LEFT JOIN comments n ON n.id=c.comment_id LEFT JOIN pages p ON p.id=c.page_id
    LEFT JOIN worklogs w ON w.id=c.worklog_id LEFT JOIN attachments a ON a.id=c.attachment_id
    LEFT JOIN sync_graph_blobs f ON f.attachment_id=a.id
    LEFT JOIN sync_issue_origins o ON o.issue_id=a.issue_id AND o.connection_id={id}
    WHERE c.connection_id={id}").select_as::<Actual>().await?;
    let actual = build(rows.iter().map(|r| record(&r.kind, &r.source, &r.value)).collect());
    let report = compare(KINDS, &expected, &actual).unwrap();
    assert!(report.matched, "{}", json!(report));
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_issue_origins o JOIN issues i ON o.issue_id=i.id JOIN statuses s
      ON i.status_id=s.id WHERE o.connection_id={id} AND o.source_id='72' AND s.slug='done'"
        )
        .scalar::<i64>()
        .await?,
        Some(1)
    );
    let mirrored = fixtures::snapshot();
    let values = graph::read_fields(actor, id, 71).await?;
    assert_eq!(values.len(), 13);
    for ((got, actual), (def, want)) in values
        .iter()
        .zip(mirrored.definitions.iter().zip(&mirrored.issues[0].custom_fields))
    {
        assert_eq!(json!(got), json!(def));
        assert_eq!(*actual, want.value);
    }
    // Exact total objects independent of any source-to-native mapping rows.
    assert_eq!(
        db::query!(
            "SELECT (SELECT count(*) FROM comments)+(SELECT count(*) FROM worklogs)
      +(SELECT count(*) FROM pages)+(SELECT count(*) FROM attachments)"
        )
        .scalar::<i64>()
        .await?,
        Some(5)
    );
    Ok(())
}

async fn interruption(s: &Server, actor: Actor, id: i64, map: &Bindings) -> laravel::Result<()> {
    let before = redmine::status(actor, id).await?;
    s.advance_rehearsal(true);
    redmine::request_scan(actor, id, false).await?;
    let error = redmine::status(actor, id).await?;
    assert_eq!(error["state"], "failed");
    assert_eq!(error["streams"], before["streams"]);
    let interrupted = db::query!("SELECT upper_bound FROM sync_redmine_connections WHERE connection_id={id}")
        .scalar::<Timestamp>()
        .await?
        .unwrap();
    assert!(
        Box::pin(graph::preview(actor, id, Input::Rest(supplemental()), map.clone()))
            .await
            .is_err()
    );
    s.advance_rehearsal(false);
    redmine::request_scan(actor, id, false).await?;
    assert_eq!(redmine::status(actor, id).await?["state"], "complete");
    assert_eq!(
        db::query!(
            "SELECT count(*) FROM sync_redmine_streams
        WHERE connection_id={id} AND watermark={interrupted}"
        )
        .scalar::<i64>()
        .await?,
        Some(4)
    );
    Ok(())
}

#[laravel::test]
async fn redmine_acceptance_a_mid_page_resume_approved_history_and_two_replays() -> laravel::Result<()> {
    let s = Server::isolated(None, true).await;
    s.app
        .scope(async || {
            let (actor, id, map, issue) = Box::pin(initial(&s)).await?;
            Box::pin(interruption(&s, actor, id, &map)).await?;
            let data = supplemental();
            let revision = Box::pin(authorize(actor, id, &map, &data)).await?;
            // No silent switch from ordinary replay to augmentation.
            assert!(
                Box::pin(graph::apply(
                    actor,
                    id,
                    revision,
                    Input::Rest(data.clone()),
                    map.clone()
                ))
                .await
                .is_err()
            );
            assert!(
                Box::pin(graph::append_rest_history(
                    actor,
                    id,
                    revision,
                    data.clone(),
                    map.clone()
                ))
                .await
                .is_err()
            );
            let revision = Box::pin(approve_append(actor, id, &map, &data)).await?;
            let enriched = Box::pin(graph::append_rest_history(
                actor,
                id,
                revision,
                data.clone(),
                map.clone(),
            ))
            .await?;
            assert!(!enriched.replay);
            assert_eq!(enriched.context.issues[&71], issue);
            assert_eq!(enriched.unresolved_edges, 0);
            for _ in 0..2 {
                let replay = Box::pin(graph::apply(
                    actor,
                    id,
                    revision,
                    Input::Rest(data.clone()),
                    map.clone(),
                ))
                .await?;
                assert!(replay.replay);
                let run = replay.run_id;
                assert_eq!(
                    db::query!(
                        "SELECT count(*) FROM sync_item_results WHERE run_id={run}
            AND decision<>'unchanged'"
                    )
                    .scalar::<i64>()
                    .await?,
                    Some(0)
                );
                Box::pin(reconcile(actor, id, false)).await?;
            }
            // A synthetic conditional clone, completely separate from REST.
            let remote = Sandbox::register(
                &s.url,
                "compasify-m12-bridge-sandbox-v1",
                [71, 72]
                    .into_iter()
                    .map(|key| {
                        Remote::fixture(
                            key,
                            7,
                            format!("Restored {key}"),
                            if key == 71 { 3 } else { 5 },
                            [9].into(),
                            9,
                        )
                    })
                    .collect(),
            )
            .unwrap();
            Box::pin(exchange::configure(actor, id, 0, "bidirectional", "queue")).await?;
            remote
                .edit(71, |r| {
                    r.subject = "Source subject".into();
                    r.revision += 1;
                })
                .unwrap();
            db::query!("UPDATE issues SET summary='Edited locally',updated_at=clock_timestamp() WHERE id={issue}")
                .update()
                .await?;
            Box::pin(exchange::execute(id, 1)).await?;
            let conflicts = Box::pin(exchange::status(actor, id)).await?;
            let decision = &conflicts["conflicts"][0];
            assert_eq!(decision["field"], "subject");
            Box::pin(exchange::resolve(
                actor,
                id,
                1,
                decision["id"].as_str().unwrap().parse().unwrap(),
                decision["seal"].as_str().unwrap(),
                "compasify",
            ))
            .await?;
            for _ in 0..3 {
                Box::pin(exchange::execute(id, 1)).await?;
            }
            assert_eq!(remote.snapshot(71).unwrap().subject, "Edited locally");
            assert_eq!((remote.sent(), remote.attempts()), (1, 1));
            let final_state = Box::pin(exchange::status(actor, id)).await?;
            for k in ["pending", "blocked", "uncertain"] {
                assert_eq!(final_state[k], 0);
            }
            assert_eq!(final_state["conflicts"], json!([]));
            Ok(())
        })
        .await
}

#[laravel::test]
async fn redmine_acceptance_a_same_count_replacement_and_local_drift_stay_blocked() -> laravel::Result<()> {
    let s = Server::start().await;
    s.app
        .scope(async || {
            let (actor, id, map, issue) = Box::pin(initial(&s)).await?;
            // Replace one existing approved page by an unrelated page, preserving counts.
            let mut swapped = fixture(fixtures::catalog());
            swapped.content[1]["id"] = json!(81);
            let revision = Box::pin(approve_append(actor, id, &map, &swapped)).await?;
            assert!(
                Box::pin(graph::append_rest_history(actor, id, revision, swapped, map.clone()))
                    .await
                    .is_err()
            );
            let data = supplemental();
            let revision = Box::pin(approve_append(actor, id, &map, &data)).await?;
            db::query!("UPDATE issues SET summary='Changed after preview' WHERE id={issue}")
                .update()
                .await?;
            assert!(
                Box::pin(graph::append_rest_history(actor, id, revision, data, map))
                    .await
                    .is_err()
            );
            assert_eq!(
                db::query!("SELECT summary FROM issues WHERE id={issue} AND time_spent_minutes=0")
                    .scalar::<String>()
                    .await?
                    .as_deref(),
                Some("Changed after preview")
            );
            s.app.assert_database_empty("worklogs").await;
            Ok(())
        })
        .await
}

async fn cutover(actor: Actor, id: i64, map: Bindings, post_mirror: bool) -> laravel::Result<()> {
    let now = Timestamp::now();
    let freeze = Timestamp::new(now.as_second(), now.subsec_nanosecond() / 1000 * 1000).unwrap();
    let pin = db::query!("SELECT instance_fingerprint FROM sync_connections WHERE id={id}")
        .scalar::<String>()
        .await?
        .unwrap();
    let archive = exports::archive(fixture(exports::complete()), pin, freeze);
    let preview = Box::pin(snapshot::stage(actor, id, archive, map, 1000)).await?;
    Box::pin(exports::finish(actor, id, preview)).await?;
    Box::pin(reconcile(actor, id, true)).await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM sync_runs WHERE connection_id={id} AND mode='cutover'")
            .scalar::<i64>()
            .await?,
        Some(1)
    );
    if post_mirror {
        assert_eq!(
            db::query!("SELECT scheduled FROM sync_redmine_connections WHERE connection_id={id}")
                .scalar::<bool>()
                .await?,
            Some(false)
        );
        assert!(redmine::request_scan(actor, id, false).await.is_err());
    }
    Ok(())
}

#[laravel::test]
async fn redmine_acceptance_b_incompatible_file_restores_then_correct_archive_seals() -> laravel::Result<()> {
    exports::local_app()
        .scope(async || {
            let (actor, id, mut map) = exports::offline().await?;
            bind_closed(actor, &mut map).await?;
            // Correct bytes and hash in the synthetic archive; deliberately wrong
            // native media type. The failure happens after issue/wiki projection.
            let mut bad = fixture(exports::complete());
            bad.content[0]["filename"] = json!("readme.pdf");
            let archive = exports::archive(bad, exports::fingerprint(), "2025-10-01T00:00:00Z".parse().unwrap());
            let dry = Box::pin(snapshot::stage(actor, id, archive, map.clone(), 1000)).await?;
            let op = dry.operation_id;
            let _ = Box::pin(snapshot::dispatch(actor, op, &dry.seal)).await;
            if snapshot::status(actor, op).await?["state"] == "queued" {
                assert!(Box::pin(snapshot::execute(op)).await.is_err());
            }
            assert_eq!(snapshot::status(actor, op).await?["state"], "restored");
            assert_eq!(
                db::query!(
                    "SELECT (SELECT count(*) FROM issues)+(SELECT count(*) FROM pages)
         +(SELECT count(*) FROM sync_graph_blobs)+(SELECT count(*) FROM sync_graph_content)
         +(SELECT count(*) FROM sync_snapshot_backup)+(SELECT count(*) FROM sync_runs)"
                )
                .scalar::<i64>()
                .await?,
                Some(0)
            );
            Box::pin(cutover(actor, id, map, false)).await
        })
        .await
}

#[laravel::test]
async fn redmine_acceptance_b_same_connection_after_mirror_preserves_identity() -> laravel::Result<()> {
    let s = Server::start().await;
    s.app
        .scope(async || {
            let (actor, id, map, issue) = Box::pin(initial(&s)).await?;
            Box::pin(cutover(actor, id, map, true)).await?;
            assert_eq!(
                db::query!("SELECT issue_id FROM sync_issue_origins WHERE connection_id={id} AND source_id='71'")
                    .scalar::<i64>()
                    .await?,
                Some(issue)
            );
            Ok(())
        })
        .await
}

#[test]
fn redmine_acceptance_offline_dossier_redacted_never_a_release_token() {
    let (bytes, pin) = dossier::sample();
    let report = acceptance::verify(bytes.as_slice(), &pin).unwrap();
    assert!(report.matched);
    let public = json!(report);
    assert_eq!(public["release"], false);
    assert_eq!(public["live_verified"], false);
    assert_eq!(public["synthetic"], true);
    assert!(!public.to_string().contains(&pin));
    assert!(acceptance::verify(bytes.as_slice(), &"0".repeat(64)).is_err());
    let mut stale: Value = serde_json::from_slice(&bytes).unwrap();
    let key = &mut stale["mirror"]["target"]["inventory"]["records"][0]["digest"];
    let different = if key.as_str().unwrap() == "a".repeat(64) {
        "b"
    } else {
        "a"
    };
    *key = json!(different.repeat(64));
    let changes = serde_json::to_vec(&stale).unwrap();
    let pin = hex::encode(Sha256::digest(&changes));
    let mismatch = acceptance::verify(changes.as_slice(), &pin).unwrap();
    assert!(!mismatch.matched);
    assert_eq!(json!(mismatch)["release"], false);
    stale["release"] = json!(true);
    let invalid = serde_json::to_vec(&stale).unwrap();
    assert!(acceptance::verify(invalid.as_slice(), &hex::encode(Sha256::digest(&invalid))).is_err());
}
