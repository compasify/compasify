//! Live HTTP bi-directional exchange for real Redmine connections.
//! Uses Redmine's `lock_version` optimistic concurrency control and strict
//! TX1 -> network -> TX2 boundaries (zero network I/O inside DB transactions).

use std::collections::{BTreeMap, BTreeSet};

use integration_sync::conflict::{Resolution, Strategy, choose};
use laravel::model::create;
use laravel::{abort_unless, db, prelude::*, time::Timestamp};
use serde_json::{Value, json};
use sync_redmine::{LiveIssue, LiveIssueUpdate};

use super::{Actor, hash};
use crate::actions::issues::update::update_summary_in_tx;
use crate::models::{Comment, Issue, IssuePolicy, SyncPolicy, User};
use crate::services::audit_logger::AuditLogger;
use crate::services::tiptap;
use crate::services::workflow_engine::{TransitionInput, WorkflowEngine};

const ECHO_MARKER_PREFIX: &str = "<!-- compasify-sync:comment:";

#[derive(db::FromRow)]
#[allow(dead_code)]
struct LiveConfigRow {
    connection_id: i64,
    organization_id: i64,
    mode: String,
    strategy: String,
    generation: i64,
    status_map: Value,
    project_map: Value,
}

#[derive(db::FromRow)]
#[allow(dead_code)]
struct LiveBaselineRow {
    issue_id: i64,
    source_id: i64,
    project_id: i64,
    source_project: i64,
    subject_hash: String,
    status_hash: String,
    remote_updated_at: Option<Timestamp>,
    remote_lock_version: Option<i64>,
    last_journal_id: i64,
    synced_comment_ids: Value,
}

#[derive(db::FromRow)]
#[allow(dead_code)]
struct LiveConflictRow {
    id: i64,
    issue_id: i64,
    source_id: i64,
    issue_key: String,
    field: String,
    source_value: String,
    local_value: String,
    seal: String,
}

fn parse_strategy(raw: &str) -> laravel::Result<Strategy> {
    serde_json::from_value(json!(raw)).map_err(|_| laravel::abort(422))
}

fn parse_i64_map(value: &Value) -> BTreeMap<i64, i64> {
    let mut map = BTreeMap::new();
    if let Some(obj) = value.as_object() {
        for (k, v) in obj {
            if let (Ok(key), Some(val)) = (k.parse::<i64>(), v.as_i64()) {
                map.insert(key, val);
            }
        }
    }
    map
}

fn parse_i64_set(value: &Value) -> BTreeSet<i64> {
    let mut set = BTreeSet::new();
    if let Some(arr) = value.as_array() {
        for item in arr {
            if let Some(id) = item.as_i64() {
                set.insert(id);
            }
        }
    }
    set
}

fn reverse_status_id(status_map: &BTreeMap<i64, i64>, local_status_id: i64) -> Option<i64> {
    status_map
        .iter()
        .find_map(|(&remote_id, &local_id)| (local_id == local_status_id).then_some(remote_id))
}

fn conflict_seal(
    connection_id: i64,
    generation: i64,
    issue_id: i64,
    field: &str,
    source_value: &str,
    local_value: &str,
) -> String {
    super::super::graph::digest(&(
        "live-redmine-conflict-v1",
        connection_id,
        generation,
        issue_id,
        field,
        source_value,
        local_value,
    ))
}

pub async fn has_config(connection_id: i64) -> laravel::Result<bool> {
    Ok(
        db::query!("SELECT EXISTS(SELECT 1 FROM sync_live_exchange_configs WHERE connection_id = {connection_id})")
            .scalar::<bool>()
            .await?
            .unwrap_or(false),
    )
}

/// Seeds or updates the status & project mapping for live bi-directional Redmine sync.
/// Called automatically after staged Redmine import completes, or explicitly before enabling.
pub async fn seed_config(
    connection_id: i64,
    organization_id: i64,
    status_map: &BTreeMap<i64, i64>,
    project_map: &BTreeMap<i64, i64>,
) -> laravel::Result<()> {
    let statuses_json = json!(
        status_map
            .iter()
            .map(|(k, v)| (k.to_string(), json!(v)))
            .collect::<serde_json::Map<String, Value>>()
    )
    .to_string();
    let projects_json = json!(
        project_map
            .iter()
            .map(|(k, v)| (k.to_string(), json!(v)))
            .collect::<serde_json::Map<String, Value>>()
    )
    .to_string();
    db::query!(
        "INSERT INTO sync_live_exchange_configs
            (connection_id, organization_id, status_map, project_map, updated_at)
         VALUES ({connection_id}, {organization_id}, {statuses_json}::text::jsonb, {projects_json}::text::jsonb, clock_timestamp())
         ON CONFLICT (connection_id) DO UPDATE
         SET status_map = EXCLUDED.status_map,
             project_map = EXCLUDED.project_map,
             updated_at = clock_timestamp()"
    )
    .statement()
    .await?;
    Ok(())
}

async fn load_config(actor: Actor, id: i64) -> laravel::Result<LiveConfigRow> {
    SyncPolicy::authorize(actor.user, actor.org).await?;
    super::super::apps::current(actor, id, "redmine").await?;
    let org = actor.org;
    db::query!(
        "SELECT connection_id, organization_id, mode, strategy, generation, status_map, project_map
         FROM sync_live_exchange_configs
         WHERE connection_id = {id} AND organization_id = {org}"
    )
    .select_one_as::<LiveConfigRow>()
    .await?
    .or_abort(404)
}

pub async fn status(actor: Actor, id: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        let cfg = load_config(actor, id).await?;
        let generation = cfg.generation;
        let conflicts = db::query!(
            "SELECT c.id, c.issue_id, c.source_id, i.key AS issue_key, c.field,
                    c.source_value, c.local_value, c.seal
             FROM sync_live_exchange_conflicts c
             JOIN issues i ON i.id = c.issue_id
             WHERE c.connection_id = {id} AND c.generation = {generation} AND c.state = 'review'
             ORDER BY c.id ASC LIMIT 100"
        )
        .select_as::<LiveConflictRow>()
        .await?;
        let enrolled = db::query!("SELECT count(*) FROM sync_live_exchange_baselines WHERE connection_id = {id}")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        let conflict_items: Vec<Value> = conflicts
            .into_iter()
            .map(|c| {
                json!({
                    "id": c.id.to_string(),
                    "issue_key": c.issue_key,
                    "field": c.field,
                    "source": c.source_value,
                    "local": c.local_value,
                    "seal": c.seal,
                })
            })
            .collect();
        Ok(json!({
            "available": true,
            "transport": "live",
            "mode": cfg.mode,
            "strategy": cfg.strategy,
            "generation": cfg.generation.to_string(),
            "enrolled": enrolled,
            "pending": 0,
            "uncertain": 0,
            "blocked": 0,
            "conflicts": conflict_items,
        }))
    })
    .await
}

pub async fn configure(actor: Actor, id: i64, generation: i64, next_mode: &str, strategy: &str) -> laravel::Result<()> {
    abort_unless(matches!(next_mode, "mirror" | "paused" | "bidirectional"), 422)?;
    parse_strategy(strategy)?;

    #[derive(db::FromRow)]
    struct OriginIssue {
        issue_id: i64,
        source_id: String,
        project_id: i64,
        summary: String,
        status_id: i64,
    }

    let (client, origins) = db::transaction(async |_| {
        let cfg = load_config(actor, id).await?;
        abort_unless(generation == 0 || cfg.generation == generation, 409)?;
        let client = super::super::redmine::live_client(actor, id).await?;
        let origins = if next_mode == "bidirectional" {
            db::query!(
                "SELECT o.issue_id, o.source_id, i.project_id, i.summary, i.status_id
                 FROM sync_issue_origins o
                 JOIN issues i ON i.id = o.issue_id
                 WHERE o.connection_id = {id} AND i.deleted_at IS NULL AND i.archived_at IS NULL
                 ORDER BY o.issue_id ASC LIMIT 500"
            )
            .select_as::<OriginIssue>()
            .await?
        } else {
            Vec::new()
        };
        Ok((client, origins))
    })
    .await?;

    // Fetch remote baselines OUTSIDE the database transaction.
    let mut fetched: Vec<(OriginIssue, LiveIssue)> = Vec::new();
    if next_mode == "bidirectional" {
        for origin in origins {
            let Ok(source_id) = origin.source_id.parse::<i64>() else {
                continue;
            };
            if let Ok(remote) = client.live_issue(source_id).await {
                fetched.push((origin, remote));
            }
        }
    }

    db::transaction(async |_| {
        let cfg = load_config(actor, id).await?;
        abort_unless(generation == 0 || cfg.generation == generation, 409)?;
        let status_map = parse_i64_map(&cfg.status_map);
        let next_gen = db::query!(
            "UPDATE sync_live_exchange_configs
             SET mode = {next_mode},
                 strategy = {strategy},
                 generation = generation + 1,
                 updated_at = clock_timestamp()
             WHERE connection_id = {id}
             RETURNING generation"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;

        db::query!(
            "UPDATE sync_live_exchange_conflicts
             SET state = 'cancelled'
             WHERE connection_id = {id} AND state = 'review'"
        )
        .update()
        .await?;

        if next_mode == "bidirectional" {
            for (origin, remote) in &fetched {
                let issue_id = origin.issue_id;
                let source_id = remote.id;
                let project_id = origin.project_id;
                let source_project = remote.project_id;
                let subject_h = hash(&origin.summary);
                let local_remote_status = reverse_status_id(&status_map, origin.status_id)
                    .unwrap_or(remote.status_id);
                let status_h = hash(&local_remote_status.to_string());
                let remote_updated = remote.updated_on;
                let lock_version = remote.lock_version;
                let max_journal_id = remote.journals.iter().map(|j| j.id).max().unwrap_or(0);

                #[derive(db::FromRow)]
                struct IdRow {
                    id: i64,
                }
                let comment_ids: Vec<i64> = db::query!(
                    "SELECT id FROM comments WHERE issue_id = {issue_id} ORDER BY id ASC"
                )
                .select_as::<IdRow>()
                .await?
                .into_iter()
                .map(|r| r.id)
                .collect();
                let synced_json = json!(comment_ids).to_string();

                db::query!(
                    "INSERT INTO sync_live_exchange_baselines
                        (connection_id, issue_id, source_id, project_id, source_project,
                         subject_hash, status_hash, remote_updated_at, remote_lock_version,
                         last_journal_id, synced_comment_ids)
                     VALUES ({id}, {issue_id}, {source_id}, {project_id}, {source_project},
                             {subject_h}, {status_h}, {remote_updated}, {lock_version},
                             {max_journal_id}, {synced_json}::text::jsonb)
                     ON CONFLICT (connection_id, issue_id) DO UPDATE
                     SET subject_hash = EXCLUDED.subject_hash,
                         status_hash = EXCLUDED.status_hash,
                         remote_updated_at = EXCLUDED.remote_updated_at,
                         remote_lock_version = EXCLUDED.remote_lock_version,
                         last_journal_id = GREATEST(sync_live_exchange_baselines.last_journal_id, EXCLUDED.last_journal_id),
                         synced_comment_ids = EXCLUDED.synced_comment_ids"
                )
                .statement()
                .await?;
            }
        }

        AuditLogger::record(
            actor.org as u64,
            Some(actor.user as u64),
            "sync",
            "live_exchange.mode",
            Some("sync_connection"),
            Some(id as u64),
            format!("Updated live Redmine bi-directional sync mode to {next_mode}"),
            json!({
                "mode": next_mode,
                "strategy": strategy,
                "generation": next_gen,
                "enrolled": fetched.len(),
            }),
            None,
        )
        .await?;
        Ok(())
    })
    .await
}

pub async fn cycle(actor: Actor, id: i64, generation: i64) -> laravel::Result<Value> {
    let (cfg, client, baselines) = db::transaction(async |_| {
        let cfg = load_config(actor, id).await?;
        abort_unless(cfg.mode == "bidirectional" && cfg.generation == generation, 409)?;
        let client = super::super::redmine::live_client(actor, id).await?;
        let baselines = db::query!(
            "SELECT issue_id, source_id, project_id, source_project,
                    subject_hash, status_hash, remote_updated_at, remote_lock_version,
                    last_journal_id, synced_comment_ids
             FROM sync_live_exchange_baselines
             WHERE connection_id = {id}
             ORDER BY issue_id ASC LIMIT 500"
        )
        .select_as::<LiveBaselineRow>()
        .await?;
        Ok((cfg, client, baselines))
    })
    .await?;

    let strategy = parse_strategy(&cfg.strategy)?;
    let status_map = parse_i64_map(&cfg.status_map);
    let mut pulled_fields = 0usize;
    let mut pushed_fields = 0usize;
    let mut pulled_comments = 0usize;
    let mut pushed_comments = 0usize;
    let mut conflicts_queued = 0usize;

    for baseline in baselines {
        let Ok(remote) = client.live_issue(baseline.source_id).await else {
            continue;
        };

        struct PendingPush {
            subject: Option<String>,
            status_id: Option<i64>,
            lock_version: Option<i64>,
            new_comments: Vec<(i64, String)>,
        }

        let pending_push = db::transaction(async |_| {
            let live_cfg = load_config(actor, id).await?;
            abort_unless(
                live_cfg.mode == "bidirectional" && live_cfg.generation == generation,
                409,
            )?;

            let mut issue = Issue::find_or_fail(baseline.issue_id as u64).await?;
            let user = User::find_or_fail(actor.user as u64).await?;
            user.authorize(IssuePolicy::view, &issue).await?;

            let mut new_subject_hash = baseline.subject_hash.clone();
            let mut new_status_hash = baseline.status_hash.clone();
            let mut push_subject: Option<String> = None;
            let mut push_status: Option<i64> = None;

            // 1. Subject resolution
            let remote_subj_h = hash(&remote.subject);
            let local_subj_h = hash(&issue.summary);
            let local_at = Some(issue.updated_at);
            let remote_at = Some(remote.updated_on);
            let subj_res = choose(
                strategy,
                &baseline.subject_hash,
                &remote_subj_h,
                &local_subj_h,
                remote_at,
                local_at,
                true,
            );
            match subj_res {
                Resolution::Equal => {
                    new_subject_hash = local_subj_h;
                }
                Resolution::Source => {
                    user.authorize(IssuePolicy::update, &issue).await?;
                    update_summary_in_tx(&mut issue, user.id, &remote.subject).await?;
                    new_subject_hash = remote_subj_h;
                    pulled_fields += 1;
                }
                Resolution::Compasify => {
                    push_subject = Some(issue.summary.clone());
                }
                Resolution::Review => {
                    upsert_conflict(
                        id,
                        generation,
                        baseline.issue_id,
                        baseline.source_id,
                        "subject",
                        &remote.subject,
                        &issue.summary,
                    )
                    .await?;
                    conflicts_queued += 1;
                }
            }

            // 2. Status resolution (only if both sides map cleanly)
            let local_remote_status = reverse_status_id(&status_map, issue.status_id as i64);
            let remote_local_status = status_map.get(&remote.status_id).copied();
            if let (Some(local_as_remote), Some(remote_as_local)) = (local_remote_status, remote_local_status) {
                let remote_st_h = hash(&remote.status_id.to_string());
                let local_st_h = hash(&local_as_remote.to_string());
                let st_res = choose(
                    strategy,
                    &baseline.status_hash,
                    &remote_st_h,
                    &local_st_h,
                    remote_at,
                    local_at,
                    true,
                );
                match st_res {
                    Resolution::Equal => {
                        new_status_hash = local_st_h;
                    }
                    Resolution::Source => {
                        if issue.status_id != remote_as_local as u64 {
                            user.authorize(IssuePolicy::transition, &issue).await?;
                            let transition = TransitionInput {
                                to_status_id: Some(remote_as_local as u64),
                                ..Default::default()
                            };
                            if let Ok(outcome) = Box::pin(WorkflowEngine::execute_transition_in_tx(
                                issue.clone(),
                                &user,
                                transition,
                            ))
                            .await
                            {
                                issue = outcome.issue;
                                new_status_hash = remote_st_h;
                                pulled_fields += 1;
                            } else {
                                upsert_conflict(
                                    id,
                                    generation,
                                    baseline.issue_id,
                                    baseline.source_id,
                                    "status",
                                    &remote.status_id.to_string(),
                                    &local_as_remote.to_string(),
                                )
                                .await?;
                                conflicts_queued += 1;
                            }
                        } else {
                            new_status_hash = remote_st_h;
                        }
                    }
                    Resolution::Compasify => {
                        push_status = Some(local_as_remote);
                    }
                    Resolution::Review => {
                        upsert_conflict(
                            id,
                            generation,
                            baseline.issue_id,
                            baseline.source_id,
                            "status",
                            &remote.status_id.to_string(),
                            &local_as_remote.to_string(),
                        )
                        .await?;
                        conflicts_queued += 1;
                    }
                }
            }

            // 3. Inbound public Redmine journals -> Compasify comments (echo-safe)
            let mut synced_comments = parse_i64_set(&baseline.synced_comment_ids);
            let mut max_journal_id = baseline.last_journal_id;
            for journal in &remote.journals {
                if journal.id > max_journal_id {
                    max_journal_id = journal.id;
                }
                if journal.id <= baseline.last_journal_id || journal.private_notes {
                    continue;
                }
                if journal.notes.contains(ECHO_MARKER_PREFIX) {
                    continue;
                }
                user.authorize(IssuePolicy::comment, &issue).await?;
                let body = match &journal.author_name {
                    Some(name) => format!("[Redmine · {name}]\n{}", journal.notes),
                    None => journal.notes.clone(),
                };
                let doc = tiptap::plain_text_to_doc(&body);
                let created = create!(Comment {
                    issue_id: issue.id,
                    author_id: user.id,
                    body_json: doc,
                    body_text: &body,
                })
                .await?;
                synced_comments.insert(created.id as i64);
                pulled_comments += 1;
            }

            // 4. Identify new local Compasify comments to push outbound. Notes sent to Redmine are public there,
            // so internal comments stay here.
            let issue_id_i64 = baseline.issue_id;
            #[derive(db::FromRow)]
            struct LocalCommentRow {
                id: i64,
                body_text: String,
            }
            let local_comments = db::query!(
                "SELECT id, body_text FROM comments
                     WHERE issue_id = {issue_id_i64} AND NOT is_internal
                     ORDER BY id ASC"
            )
            .select_as::<LocalCommentRow>()
            .await?;
            let mut new_comments = Vec::new();
            for c in local_comments {
                if !synced_comments.contains(&c.id) && !c.body_text.trim().is_empty() {
                    new_comments.push((c.id, c.body_text));
                }
            }

            let synced_json = json!(synced_comments.iter().copied().collect::<Vec<_>>()).to_string();
            let remote_updated = remote.updated_on;
            let lock_version = remote.lock_version;
            db::query!(
                "UPDATE sync_live_exchange_baselines
                 SET subject_hash = {new_subject_hash},
                     status_hash = {new_status_hash},
                     remote_updated_at = {remote_updated},
                     remote_lock_version = {lock_version},
                     last_journal_id = {max_journal_id},
                     synced_comment_ids = {synced_json}::text::jsonb
                 WHERE connection_id = {id} AND issue_id = {issue_id_i64}"
            )
            .update()
            .await?;

            Ok(PendingPush {
                subject: push_subject,
                status_id: push_status,
                lock_version: remote.lock_version,
                new_comments,
            })
        })
        .await?;

        // 5. Execute outbound HTTP PUTs OUTSIDE any DB transaction
        if pending_push.subject.is_some() || pending_push.status_id.is_some() {
            let update = LiveIssueUpdate {
                subject: pending_push.subject.clone(),
                status_id: pending_push.status_id,
                notes: None,
                lock_version: pending_push.lock_version,
            };
            match client.update_issue(baseline.source_id, &update).await {
                Ok(()) => {
                    let after = client.live_issue(baseline.source_id).await.ok();
                    db::transaction(async |_| {
                        let issue_id_i64 = baseline.issue_id;
                        if let Some(subj) = &pending_push.subject {
                            let h = hash(subj);
                            db::query!(
                                "UPDATE sync_live_exchange_baselines SET subject_hash = {h}
                                 WHERE connection_id = {id} AND issue_id = {issue_id_i64}"
                            )
                            .update()
                            .await?;
                            pushed_fields += 1;
                        }
                        if let Some(st) = pending_push.status_id {
                            let h = hash(&st.to_string());
                            db::query!(
                                "UPDATE sync_live_exchange_baselines SET status_hash = {h}
                                 WHERE connection_id = {id} AND issue_id = {issue_id_i64}"
                            )
                            .update()
                            .await?;
                            pushed_fields += 1;
                        }
                        if let Some(refreshed) = &after {
                            let lv = refreshed.lock_version;
                            let upd = refreshed.updated_on;
                            db::query!(
                                "UPDATE sync_live_exchange_baselines
                                 SET remote_lock_version = {lv}, remote_updated_at = {upd}
                                 WHERE connection_id = {id} AND issue_id = {issue_id_i64}"
                            )
                            .update()
                            .await?;
                        }
                        Ok(())
                    })
                    .await?;
                }
                Err(sync_redmine::Failure::Inconsistent) => {
                    // Redmine rejected lock_version (concurrent remote edit) -> queue for review.
                    if let Ok(latest) = client.live_issue(baseline.source_id).await {
                        db::transaction(async |_| {
                            if let Some(local_subj) = &pending_push.subject {
                                upsert_conflict(
                                    id,
                                    generation,
                                    baseline.issue_id,
                                    baseline.source_id,
                                    "subject",
                                    &latest.subject,
                                    local_subj,
                                )
                                .await?;
                                conflicts_queued += 1;
                            }
                            if let Some(local_st) = pending_push.status_id {
                                upsert_conflict(
                                    id,
                                    generation,
                                    baseline.issue_id,
                                    baseline.source_id,
                                    "status",
                                    &latest.status_id.to_string(),
                                    &local_st.to_string(),
                                )
                                .await?;
                                conflicts_queued += 1;
                            }
                            Ok(())
                        })
                        .await?;
                    }
                }
                Err(_) => {}
            }
        }

        for (comment_id, body_text) in pending_push.new_comments {
            let tagged_note = format!("{body_text}\n\n{ECHO_MARKER_PREFIX}{comment_id} -->");
            let note_update = LiveIssueUpdate {
                notes: Some(tagged_note),
                ..Default::default()
            };
            if client.update_issue(baseline.source_id, &note_update).await.is_ok() {
                let refreshed = client.live_issue(baseline.source_id).await.ok();
                let max_jid = refreshed.as_ref().and_then(|r| r.journals.iter().map(|j| j.id).max());
                db::transaction(async |_| {
                    let issue_id_i64 = baseline.issue_id;
                    let existing = db::query!(
                        "SELECT synced_comment_ids FROM sync_live_exchange_baselines
                         WHERE connection_id = {id} AND issue_id = {issue_id_i64} FOR UPDATE"
                    )
                    .scalar::<Value>()
                    .await?
                    .unwrap_or_else(|| json!([]));
                    let mut set = parse_i64_set(&existing);
                    set.insert(comment_id);
                    let updated_json = json!(set.iter().copied().collect::<Vec<_>>()).to_string();
                    db::query!(
                        "UPDATE sync_live_exchange_baselines
                         SET synced_comment_ids = {updated_json}::text::jsonb,
                             last_journal_id = GREATEST(last_journal_id, COALESCE({max_jid}::bigint, last_journal_id))
                         WHERE connection_id = {id} AND issue_id = {issue_id_i64}"
                    )
                    .update()
                    .await?;
                    pushed_comments += 1;
                    Ok(())
                })
                .await?;
            }
        }
    }

    db::transaction(async |_| {
        db::query!(
            "UPDATE sync_live_exchange_configs SET last_synced_at = clock_timestamp() WHERE connection_id = {id}"
        )
        .update()
        .await?;
        AuditLogger::record(
            actor.org as u64,
            Some(actor.user as u64),
            "sync",
            "live_exchange.cycle",
            Some("sync_connection"),
            Some(id as u64),
            "Completed live Redmine bi-directional sync cycle",
            json!({
                "generation": generation,
                "pulled_fields": pulled_fields,
                "pushed_fields": pushed_fields,
                "pulled_comments": pulled_comments,
                "pushed_comments": pushed_comments,
                "conflicts_queued": conflicts_queued,
            }),
            None,
        )
        .await?;
        Ok(())
    })
    .await?;

    Ok(json!({
        "pulled_fields": pulled_fields,
        "pushed_fields": pushed_fields,
        "pulled_comments": pulled_comments,
        "pushed_comments": pushed_comments,
        "conflicts_queued": conflicts_queued,
    }))
}

async fn upsert_conflict(
    connection_id: i64,
    generation: i64,
    issue_id: i64,
    source_id: i64,
    field: &str,
    source_value: &str,
    local_value: &str,
) -> laravel::Result<()> {
    let seal = conflict_seal(connection_id, generation, issue_id, field, source_value, local_value);
    let existing = db::query!(
        "SELECT id FROM sync_live_exchange_conflicts
         WHERE connection_id = {connection_id} AND generation = {generation}
           AND issue_id = {issue_id} AND field = {field} AND state = 'review'
         LIMIT 1 FOR UPDATE"
    )
    .scalar::<i64>()
    .await?;
    if let Some(cid) = existing {
        db::query!(
            "UPDATE sync_live_exchange_conflicts
             SET source_value = {source_value}, local_value = {local_value}, seal = {seal}
             WHERE id = {cid}"
        )
        .update()
        .await?;
    } else {
        db::query!(
            "INSERT INTO sync_live_exchange_conflicts
                (connection_id, generation, issue_id, source_id, field, source_value, local_value, seal)
             VALUES ({connection_id}, {generation}, {issue_id}, {source_id}, {field}, {source_value}, {local_value}, {seal})"
        )
        .statement()
        .await?;
    }
    Ok(())
}

pub async fn resolve(
    actor: Actor,
    id: i64,
    generation: i64,
    conflict_id: i64,
    seal: &str,
    choice: &str,
) -> laravel::Result<()> {
    abort_unless(matches!(choice, "source" | "compasify"), 422)?;

    #[derive(db::FromRow)]
    struct ConflictDetail {
        id: i64,
        issue_id: i64,
        source_id: i64,
        field: String,
        source_value: String,
        local_value: String,
        seal: String,
    }

    let (conflict, status_map, client) = db::transaction(async |_| {
        let cfg = load_config(actor, id).await?;
        abort_unless(cfg.mode == "bidirectional" && cfg.generation == generation, 409)?;
        let conflict = db::query!(
            "SELECT id, issue_id, source_id, field, source_value, local_value, seal
             FROM sync_live_exchange_conflicts
             WHERE id = {conflict_id} AND connection_id = {id}
               AND generation = {generation} AND state = 'review'
             FOR UPDATE"
        )
        .select_one_as::<ConflictDetail>()
        .await?
        .or_abort(409)?;
        abort_unless(conflict.seal == seal, 409)?;
        let client = super::super::redmine::live_client(actor, id).await?;
        Ok((conflict, parse_i64_map(&cfg.status_map), client))
    })
    .await?;

    if choice == "compasify" {
        let latest = client
            .live_issue(conflict.source_id)
            .await
            .map_err(|_| laravel::abort(502))?;
        let update = match conflict.field.as_str() {
            "subject" => LiveIssueUpdate {
                subject: Some(conflict.local_value.clone()),
                lock_version: latest.lock_version,
                ..Default::default()
            },
            "status" => {
                let remote_status: i64 = conflict.local_value.parse().map_err(|_| laravel::abort(422))?;
                LiveIssueUpdate {
                    status_id: Some(remote_status),
                    lock_version: latest.lock_version,
                    ..Default::default()
                }
            }
            _ => return Err(laravel::abort(422)),
        };
        client
            .update_issue(conflict.source_id, &update)
            .await
            .map_err(|_| laravel::abort(409))?;
    }

    db::transaction(async |_| {
        let cfg = load_config(actor, id).await?;
        abort_unless(cfg.mode == "bidirectional" && cfg.generation == generation, 409)?;
        let mut issue = Issue::find_or_fail(conflict.issue_id as u64).await?;
        let user = User::find_or_fail(actor.user as u64).await?;

        let winning_hash = if choice == "source" {
            match conflict.field.as_str() {
                "subject" => {
                    user.authorize(IssuePolicy::update, &issue).await?;
                    update_summary_in_tx(&mut issue, user.id, &conflict.source_value).await?;
                    hash(&conflict.source_value)
                }
                "status" => {
                    let remote_st: i64 = conflict.source_value.parse().map_err(|_| laravel::abort(422))?;
                    let local_st = *status_map.get(&remote_st).or_abort(409)? as u64;
                    if issue.status_id != local_st {
                        user.authorize(IssuePolicy::transition, &issue).await?;
                        let transition = TransitionInput {
                            to_status_id: Some(local_st),
                            ..Default::default()
                        };
                        let _ = Box::pin(WorkflowEngine::execute_transition_in_tx(issue, &user, transition))
                            .await
                            .map_err(|_| laravel::abort(409))?;
                    }
                    hash(&remote_st.to_string())
                }
                _ => return Err(laravel::abort(422)),
            }
        } else {
            hash(&conflict.local_value)
        };

        let issue_id = conflict.issue_id;
        let field = &conflict.field;
        db::query!(
            "UPDATE sync_live_exchange_baselines
             SET subject_hash = CASE WHEN {field} = 'subject' THEN {winning_hash} ELSE subject_hash END,
                 status_hash = CASE WHEN {field} = 'status' THEN {winning_hash} ELSE status_hash END
             WHERE connection_id = {id} AND issue_id = {issue_id}"
        )
        .update()
        .await?;

        let approver = actor.user;
        let cid = conflict.id;
        let updated = db::query!(
            "UPDATE sync_live_exchange_conflicts
             SET state = 'resolved', choice = {choice}, approver_id = {approver}, resolved_at = clock_timestamp()
             WHERE id = {cid} AND state = 'review' AND seal = {seal}"
        )
        .update()
        .await?;
        abort_unless(updated == 1, 409)?;

        AuditLogger::record(
            actor.org as u64,
            Some(actor.user as u64),
            "sync",
            "live_exchange.resolved",
            Some("sync_connection"),
            Some(id as u64),
            format!("Resolved live Redmine conflict #{cid} choosing {choice}"),
            json!({
                "conflict_id": cid,
                "field": conflict.field,
                "choice": choice,
                "generation": generation,
            }),
            None,
        )
        .await?;
        Ok(())
    })
    .await
}
