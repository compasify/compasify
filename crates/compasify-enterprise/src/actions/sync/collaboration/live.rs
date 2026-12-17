//! Live bi-directional sync for Linear, GitHub, and GitLab connections
//! covering issue status, labels, and comments with configurable conflict
//! strategies (`queue`, `source_wins`, `compasify_wins`, `last_write_wins`).

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use integration_sync::conflict::{Resolution, Strategy, choose};
use laravel::{abort_unless, db, prelude::*};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Connection, Driver, Fence, Provider};
use crate::models::{Issue, IssuePolicy, SyncPolicy, User};
use crate::services::audit_logger::AuditLogger;
use crate::services::workflow_engine::{TransitionInput, WorkflowEngine};

fn hash(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

fn parse_strategy(raw: &str) -> laravel::Result<Strategy> {
    serde_json::from_value(json!(raw)).map_err(|_| laravel::abort(422))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutboundChange {
    pub status: Option<String>,
    pub labels: Option<Vec<String>>,
    pub comment: Option<String>,
}

/// Outbound writer abstraction (implemented by real Linear/GitHub/GitLab clients
/// and by deterministic test fakes).
#[async_trait]
pub trait Writer: Sync {
    async fn push(&self, gate: &Fence<'_>, source_id: &str, change: &OutboundChange) -> laravel::Result<()>;
}

#[async_trait]
impl Writer for Driver {
    async fn push(&self, gate: &Fence<'_>, source_id: &str, change: &OutboundChange) -> laravel::Result<()> {
        match self {
            Driver::Linear(client) => client
                .push_update(
                    gate,
                    source_id,
                    change.status.as_deref(),
                    change.labels.as_deref(),
                    change.comment.as_deref(),
                )
                .await
                .map_err(|e| super::failure(e.code())),
            Driver::GitHub(client) => client
                .push_update(
                    gate,
                    source_id,
                    change.status.as_deref(),
                    change.labels.as_deref(),
                    change.comment.as_deref(),
                )
                .await
                .map_err(|e| super::failure(e.code())),
            Driver::GitLab(client) => client
                .push_update(
                    gate,
                    source_id,
                    change.status.as_deref(),
                    change.labels.as_deref(),
                    change.comment.as_deref(),
                )
                .await
                .map_err(|e| super::failure(e.code())),
            _ => Err(laravel::abort(422)),
        }
    }
}

#[derive(db::FromRow)]
struct StateRow {
    issue_id: i64,
    source_id: String,
    status_value: String,
    labels_json: Value,
    synced_comment_hashes: Value,
}

#[derive(db::FromRow)]
struct ConflictRow {
    id: i64,
    #[allow(dead_code)]
    issue_id: i64,
    source_id: String,
    issue_key: String,
    field: String,
    source_value: String,
    local_value: String,
    seal: String,
}

fn labels_set(val: &Value) -> BTreeSet<String> {
    val.as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn reverse_status(statuses: &BTreeMap<String, i64>, local_status_id: i64) -> Option<String> {
    statuses
        .iter()
        .find_map(|(remote_key, &local_id)| (local_id == local_status_id).then(|| remote_key.clone()))
}

fn seal_for(connection_id: i64, issue_id: i64, field: &str, source_value: &str, local_value: &str) -> String {
    super::digest(&(
        "collab-bidi-v1",
        connection_id,
        issue_id,
        field,
        source_value,
        local_value,
    ))
}

impl Connection {
    pub async fn bidirectional_status(&self) -> laravel::Result<Value> {
        abort_unless(self.provider.supports_rehearsal(), 422)?;
        db::transaction(async |_| {
            SyncPolicy::authorize(self.actor.user, self.actor.org).await?;
            let Some(catalog) = self.source.open(self.actor, false).await? else {
                return Ok(json!({
                    "available": false,
                    "provider": self.provider.name(),
                    "alias": self.alias,
                    "enrolled": 0,
                    "conflicts": [],
                }));
            };
            let conn_id = catalog.state.connection;
            let enrolled = db::query!(
                "SELECT count(*) FROM sync_collab_exchange_state WHERE connection_id = {conn_id}"
            )
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
            let conflicts = db::query!(
                "SELECT c.id, c.issue_id, c.source_id, i.key AS issue_key,
                        c.field, c.source_value, c.local_value, c.seal
                 FROM sync_collab_exchange_conflicts c
                 JOIN issues i ON i.id = c.issue_id
                 WHERE c.connection_id = {conn_id} AND c.state = 'review'
                 ORDER BY c.id ASC LIMIT 100"
            )
            .select_as::<ConflictRow>()
            .await?;
            let items: Vec<Value> = conflicts
                .into_iter()
                .map(|c| {
                    json!({
                        "id": c.id.to_string(),
                        "issue_key": c.issue_key,
                        "source_id": c.source_id,
                        "field": c.field,
                        "source": c.source_value,
                        "local": c.local_value,
                        "seal": c.seal,
                    })
                })
                .collect();
            Ok(json!({
                "available": true,
                "provider": self.provider.name(),
                "alias": self.alias,
                "enrolled": enrolled,
                "conflicts": items,
            }))
        })
        .await
    }

    pub async fn enroll_bidirectional(&self) -> laravel::Result<Value> {
        abort_unless(self.provider.supports_rehearsal(), 422)?;
        db::transaction(async |_| {
            let catalog = self.source.open(self.actor, false).await?.or_abort(409)?;
            let conn_id = catalog.state.connection;
            #[derive(db::FromRow)]
            struct MappedIssue {
                source_id: String,
                issue_id: i64,
                status_id: i64,
            }
            let mapped = db::query!(
                "SELECT m.source_id, m.compasify_entity_id AS issue_id, i.status_id
                 FROM external_entity_mappings m
                 JOIN issues i ON i.id = m.compasify_entity_id
                 WHERE m.connection_id = {conn_id}
                   AND m.source_entity_type = 'issue'
                   AND m.compasify_entity_type = 'issue'
                   AND i.deleted_at IS NULL AND i.archived_at IS NULL
                 ORDER BY m.compasify_entity_id ASC LIMIT 500"
            )
            .select_as::<MappedIssue>()
            .await?;

            let mut enrolled = 0usize;
            for item in mapped {
                let status_val = reverse_status(&self.source.mapping.statuses, item.status_id)
                    .unwrap_or_else(|| item.status_id.to_string());
                let issue_id = item.issue_id;
                let source_id = item.source_id;
                #[derive(db::FromRow)]
                struct LabelRow {
                    label: String,
                }
                let labels: Vec<String> = db::query!(
                    "SELECT l.name AS label
                     FROM issue_labels il
                     JOIN labels l ON l.id = il.label_id
                     WHERE il.issue_id = {issue_id}
                     ORDER BY l.name ASC"
                )
                .select_as::<LabelRow>()
                .await?
                .into_iter()
                .map(|r| r.label)
                .collect();
                let labels_json = json!(labels).to_string();

                #[derive(db::FromRow)]
                struct CommentBody {
                    body_text: String,
                }
                let comment_hashes: Vec<String> = db::query!(
                    "SELECT body_text FROM comments WHERE issue_id = {issue_id} ORDER BY id ASC"
                )
                .select_as::<CommentBody>()
                .await?
                .into_iter()
                .map(|c| hash(&c.body_text))
                .collect();
                let comments_json = json!(comment_hashes).to_string();

                db::query!(
                    "INSERT INTO sync_collab_exchange_state
                        (connection_id, issue_id, source_id, status_value, labels_json, synced_comment_hashes, updated_at)
                     VALUES ({conn_id}, {issue_id}, {source_id}, {status_val},
                             {labels_json}::text::jsonb, {comments_json}::text::jsonb, clock_timestamp())
                     ON CONFLICT (connection_id, issue_id) DO UPDATE
                     SET status_value = EXCLUDED.status_value,
                         labels_json = EXCLUDED.labels_json,
                         synced_comment_hashes = EXCLUDED.synced_comment_hashes,
                         updated_at = clock_timestamp()"
                )
                .statement()
                .await?;
                enrolled += 1;
            }
            Ok(json!({ "enrolled": enrolled, "provider": self.provider.name(), "alias": self.alias }))
        })
        .await
    }

    pub async fn sync_bidirectional(
        &self,
        writer: &impl Writer,
        strategy_raw: &str,
        remote_snapshot: &BTreeMap<String, (String, BTreeSet<String>)>,
    ) -> laravel::Result<Value> {
        abort_unless(self.provider.supports_rehearsal(), 422)?;
        let strategy = parse_strategy(strategy_raw)?;
        let (state, rows) = db::transaction(async |_| {
            let catalog = self.source.open(self.actor, false).await?.or_abort(409)?;
            let conn_id = catalog.state.connection;
            let rows = db::query!(
                "SELECT issue_id, source_id, status_value, labels_json, synced_comment_hashes
                 FROM sync_collab_exchange_state
                 WHERE connection_id = {conn_id}
                 ORDER BY issue_id ASC LIMIT 500"
            )
            .select_as::<StateRow>()
            .await?;
            Ok((catalog.state, rows))
        })
        .await?;

        let fence = Fence {
            actor: self.actor,
            source: &self.source,
            state,
        };
        let mut pushed = 0usize;
        let mut pulled = 0usize;
        let mut conflicts = 0usize;

        for row in rows {
            let (remote_status, remote_labels) = match remote_snapshot.get(&row.source_id) {
                Some(pair) => pair.clone(),
                None => (row.status_value.clone(), labels_set(&row.labels_json)),
            };

            struct ActionPlan {
                outbound: OutboundChange,
                new_status: String,
                new_labels: BTreeSet<String>,
                new_comment_hashes: Vec<String>,
            }

            let plan = db::transaction(async |_| {
                let issue = Issue::find_or_fail(row.issue_id as u64).await?;
                let user = User::find_or_fail(self.actor.user as u64).await?;
                user.authorize(IssuePolicy::view, &issue).await?;

                let local_status = reverse_status(&self.source.mapping.statuses, issue.status_id as i64)
                    .unwrap_or_else(|| row.status_value.clone());
                let mut outbound = OutboundChange::default();
                let mut next_status = row.status_value.clone();

                // 1. Status diff
                let status_res = choose(
                    strategy,
                    &row.status_value,
                    &remote_status,
                    &local_status,
                    None,
                    None,
                    false,
                );
                match status_res {
                    Resolution::Equal => next_status = local_status,
                    Resolution::Source => {
                        if let Some(&target_local) = self.source.mapping.statuses.get(&remote_status)
                            && issue.status_id != target_local as u64
                        {
                            user.authorize(IssuePolicy::transition, &issue).await?;
                            let tr = TransitionInput {
                                to_status_id: Some(target_local as u64),
                                ..Default::default()
                            };
                            let _ = Box::pin(WorkflowEngine::execute_transition_in_tx(issue.clone(), &user, tr)).await;
                            pulled += 1;
                        }
                        next_status = remote_status.clone();
                    }
                    Resolution::Compasify => {
                        outbound.status = Some(local_status.clone());
                        next_status = local_status;
                    }
                    Resolution::Review => {
                        upsert_collab_conflict(
                            state.connection,
                            row.issue_id,
                            &row.source_id,
                            "status",
                            &remote_status,
                            &local_status,
                        )
                        .await?;
                        conflicts += 1;
                    }
                }

                // 2. Labels diff
                let issue_id = row.issue_id;
                #[derive(db::FromRow)]
                struct LabelRow {
                    label: String,
                }
                let local_labels: BTreeSet<String> = db::query!(
                    "SELECT l.name AS label
                     FROM issue_labels il
                     JOIN labels l ON l.id = il.label_id
                     WHERE il.issue_id = {issue_id}
                     ORDER BY l.name ASC"
                )
                .select_as::<LabelRow>()
                .await?
                .into_iter()
                .map(|r| r.label)
                .collect();
                let base_labels = labels_set(&row.labels_json);
                let mut next_labels = base_labels.clone();
                let labels_res = choose(
                    strategy,
                    &base_labels,
                    &remote_labels,
                    &local_labels,
                    None,
                    None,
                    false,
                );
                match labels_res {
                    Resolution::Equal => next_labels = local_labels,
                    Resolution::Source => {
                        let org_id = self.actor.org;
                        db::query!("DELETE FROM issue_labels WHERE issue_id = {issue_id}")
                            .statement()
                            .await?;
                        for label in &remote_labels {
                            let label_id = db::query!(
                                "INSERT INTO labels (organization_id, name) VALUES ({org_id}, {label})
                                 ON CONFLICT (organization_id, name) DO UPDATE SET name = EXCLUDED.name
                                 RETURNING id"
                            )
                            .scalar::<i64>()
                            .await?
                            .or_abort(500)?;
                            db::query!(
                                "INSERT INTO issue_labels (issue_id, label_id) VALUES ({issue_id}, {label_id})
                                 ON CONFLICT DO NOTHING"
                            )
                            .statement()
                            .await?;
                        }
                        next_labels = remote_labels.clone();
                        pulled += 1;
                    }
                    Resolution::Compasify => {
                        outbound.labels = Some(local_labels.iter().cloned().collect());
                        next_labels = local_labels;
                    }
                    Resolution::Review => {
                        let src_s = serde_json::to_string(&remote_labels).unwrap_or_default();
                        let loc_s = serde_json::to_string(&local_labels).unwrap_or_default();
                        upsert_collab_conflict(
                            state.connection,
                            row.issue_id,
                            &row.source_id,
                            "labels",
                            &src_s,
                            &loc_s,
                        )
                        .await?;
                        conflicts += 1;
                    }
                }

                // 3. New local comments to push outbound
                let mut known_hashes = labels_set(&row.synced_comment_hashes);
                #[derive(db::FromRow)]
                struct CommentRow {
                    body_text: String,
                }
                let comments = db::query!(
                    "SELECT body_text FROM comments WHERE issue_id = {issue_id} ORDER BY id ASC"
                )
                .select_as::<CommentRow>()
                .await?;
                let mut new_hashes = Vec::new();
                for c in comments {
                    let h = hash(&c.body_text);
                    if !known_hashes.contains(&h) && !c.body_text.trim().is_empty() && outbound.comment.is_none() {
                        outbound.comment = Some(c.body_text);
                        known_hashes.insert(h.clone());
                        new_hashes.push(h);
                    }
                }

                Ok(ActionPlan {
                    outbound,
                    new_status: next_status,
                    new_labels: next_labels,
                    new_comment_hashes: known_hashes.into_iter().collect(),
                })
            })
            .await?;

            // Push outbound OUTSIDE DB transaction
            let has_outbound = plan.outbound.status.is_some()
                || plan.outbound.labels.is_some()
                || plan.outbound.comment.is_some();
            if has_outbound {
                writer.push(&fence, &row.source_id, &plan.outbound).await?;
                pushed += 1;
            }

            // Persist updated baseline
            let conn_id = state.connection;
            let issue_id = row.issue_id;
            let new_status = plan.new_status;
            let labels_json = json!(plan.new_labels.into_iter().collect::<Vec<_>>()).to_string();
            let comments_json = json!(plan.new_comment_hashes).to_string();
            db::transaction(async |_| {
                db::query!(
                    "UPDATE sync_collab_exchange_state
                     SET status_value = {new_status},
                         labels_json = {labels_json}::text::jsonb,
                         synced_comment_hashes = {comments_json}::text::jsonb,
                         updated_at = clock_timestamp()
                     WHERE connection_id = {conn_id} AND issue_id = {issue_id}"
                )
                .update()
                .await?;
                Ok(())
            })
            .await?;
        }

        let _ = AuditLogger::record(
            self.actor.org as u64,
            Some(self.actor.user as u64),
            "sync",
            "collaboration.bidirectional_cycle",
            Some("sync_connection"),
            Some(state.connection as u64),
            format!("Ran {} bi-directional sync cycle", self.provider.name()),
            json!({
                "provider": self.provider.name(),
                "alias": self.alias,
                "pushed": pushed,
                "pulled": pulled,
                "conflicts": conflicts,
            }),
            None,
        )
        .await;

        Ok(json!({
            "provider": self.provider.name(),
            "alias": self.alias,
            "pushed": pushed,
            "pulled": pulled,
            "conflicts": conflicts,
        }))
    }
}

async fn upsert_collab_conflict(
    connection_id: i64,
    issue_id: i64,
    source_id: &str,
    field: &str,
    source_value: &str,
    local_value: &str,
) -> laravel::Result<()> {
    let seal = seal_for(connection_id, issue_id, field, source_value, local_value);
    let existing = db::query!(
        "SELECT id FROM sync_collab_exchange_conflicts
         WHERE connection_id = {connection_id} AND issue_id = {issue_id}
           AND field = {field} AND state = 'review'
         LIMIT 1 FOR UPDATE"
    )
    .scalar::<i64>()
    .await?;
    if let Some(cid) = existing {
        db::query!(
            "UPDATE sync_collab_exchange_conflicts
             SET source_value = {source_value}, local_value = {local_value}, seal = {seal}
             WHERE id = {cid}"
        )
        .update()
        .await?;
    } else {
        db::query!(
            "INSERT INTO sync_collab_exchange_conflicts
                (connection_id, issue_id, source_id, field, source_value, local_value, seal)
             VALUES ({connection_id}, {issue_id}, {source_id}, {field}, {source_value}, {local_value}, {seal})"
        )
        .statement()
        .await?;
    }
    Ok(())
}

pub async fn status(actor: super::Actor, provider: Provider, alias: &str) -> laravel::Result<Value> {
    let connection = super::connections(actor, provider, Some(alias))
        .await?
        .into_iter()
        .find(|c| c.alias == alias)
        .or_abort(404)?;
    Box::pin(connection.bidirectional_status()).await
}

pub async fn enroll(actor: super::Actor, provider: Provider, alias: &str) -> laravel::Result<Value> {
    let connection = super::connections(actor, provider, Some(alias))
        .await?
        .into_iter()
        .find(|c| c.alias == alias)
        .or_abort(404)?;
    Box::pin(connection.enroll_bidirectional()).await
}

pub async fn cycle_live(
    actor: super::Actor,
    provider: Provider,
    alias: &str,
    strategy: &str,
) -> laravel::Result<Value> {
    let connection = super::connections(actor, provider, Some(alias))
        .await?
        .into_iter()
        .find(|c| c.alias == alias)
        .or_abort(404)?;
    let empty = BTreeMap::new();
    Box::pin(connection.sync_bidirectional(&connection.driver, strategy, &empty)).await
}
