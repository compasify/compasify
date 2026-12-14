use laravel::db;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;

use super::{ActivityAction, IssueActivity};
#[cfg(feature = "agent-runtime")]
use crate::services::audit_logger::AuditLogger;
use crate::support::provenance;
#[cfg(feature = "agent-runtime")]
use crate::support::provenance::ActorType;

#[derive(db::FromRow)]
struct DeliveryId {
    id: i64,
}

#[cfg(feature = "agent-runtime")]
#[derive(db::FromRow)]
struct DeliveryOrigin {
    parent: i64,
    root: i64,
    hop: i32,
    organization_id: i64,
    handoffs: i32,
    source_enabled: bool,
}

#[model]
pub struct AgentSubscription {
    pub id: u64,
    pub agent_account_id: u64,
    pub event_kind: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct AgentDelivery {
    pub id: u64,
    pub agent_subscription_id: u64,
    pub issue_activity_id: u64,
    pub issue_id: u64,
    pub attempts: i32,
    #[default]
    pub attempt_cap: i32,
    #[default]
    pub attempt_base: i32,
    #[default]
    pub redrive_generation: i16,
    // Terminal/audit columns are epoch seconds; delivery availability is a native timestamp.
    pub terminal_at: Option<i64>,
    pub terminal_reason: Option<String>,
    pub parked_run_id: Option<u64>,
    pub available_at: Timestamp,
    #[serde(skip)]
    pub receipt_hash: Option<String>,
    pub acked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl AgentDelivery {
    pub const ASSIGNED: &str = "issue.assigned";
    pub const TRANSITIONED: &str = "issue.transitioned";

    // Stop source replay before removing its dedupe row, even if the assignment
    // has not changed. Pending deliveries do not expire at this cutoff.
    fn replay_cutoff() -> Timestamp {
        laravel::now().minus(168.hours()).timestamp()
    }

    /// Examine at most 500 IDs, including retained rows. Both the cursor and
    /// the deletes commit together. Contended deliveries wait for the next pass.
    pub async fn prune_batch() -> laravel::Result<u64> {
        let now = laravel::now();
        let cutoff = Self::replay_cutoff();
        let dead_cutoff = now.clone().minus(720.hours()).timestamp().as_second();
        let removed = db::query!(
            "WITH sweep AS (
                SELECT after_id, CASE WHEN through_id = 0 THEN
                    COALESCE((SELECT MAX(id) FROM agent_deliveries), 0) ELSE through_id END AS until_id
                FROM agent_delivery_sweep WHERE singleton FOR UPDATE SKIP LOCKED
            ), page AS MATERIALIZED (
                SELECT batch.id FROM sweep CROSS JOIN LATERAL (
                    SELECT id FROM agent_deliveries WHERE id > sweep.after_id AND id <= sweep.until_id
                    ORDER BY id LIMIT 500
                ) batch
            ), progress AS (
                SELECT sweep.until_id, COALESCE(MAX(page.id),0) AS last_id,
                    COUNT(page.id) < 500 OR MAX(page.id) = sweep.until_id AS finished
                FROM sweep LEFT JOIN page ON true GROUP BY sweep.until_id
            ), advance AS (
                UPDATE agent_delivery_sweep SET after_id = CASE WHEN finished THEN 0 ELSE last_id END,
                    through_id = CASE WHEN finished THEN 0 ELSE until_id END FROM progress WHERE singleton
            ), victims AS (
                SELECT d.id FROM page JOIN agent_deliveries d ON d.id = page.id
                JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
                JOIN agent_accounts a ON a.id = s.agent_account_id
                WHERE d.parked_run_id IS NULL AND d.available_at <= {now}
                  AND NOT EXISTS (SELECT 1 FROM agent_runner_steps r WHERE r.delivery_id = d.id AND r.phase = 'reserved')
                  AND (
                    d.terminal_at <= {dead_cutoff} OR (d.terminal_at IS NULL AND d.acked_at <= {cutoff}) OR
                    (d.terminal_at IS NULL AND d.acked_at IS NULL AND (
                        a.revoked_at IS NOT NULL OR EXISTS (
                            SELECT 1 FROM issue_activities later WHERE later.issue_id = d.issue_id
                            AND later.field_name = 'assignee_id' AND later.id > d.issue_activity_id
                        )
                    ))
                ) ORDER BY d.id FOR UPDATE OF d SKIP LOCKED
            ) DELETE FROM agent_deliveries d USING victims WHERE d.id = victims.id"
        )
        .delete()
        .await?;
        Ok(removed)
    }

    pub fn exhausted(&self) -> bool {
        self.attempt_cap <= 0 || self.attempts.saturating_sub(self.attempt_base) >= self.attempt_cap
    }

    /// Caller owns the row lock (after the issue lock on request paths).
    pub async fn dead_letter(&self, reason: &str, at: Timestamp) -> laravel::Result<()> {
        let id = self.id as i64;
        let at = at.as_second();
        db::query!(
            "WITH dead AS (
               UPDATE agent_deliveries SET terminal_at = {at}, terminal_reason = {reason},
                  receipt_hash = NULL, parked_run_id = NULL WHERE id = {id}
                  AND terminal_at IS NULL AND acked_at IS NULL RETURNING *
             ) INSERT INTO agent_delivery_terminal_audit
                  (delivery_id,generation,organization_id,project_id,issue_id,queue_attempts,kind,recorded_at)
               SELECT d.id,d.redrive_generation,i.organization_id,i.project_id,d.issue_id,d.attempts,{reason},{at}
               FROM dead d JOIN issues i ON i.id = d.issue_id ON CONFLICT DO NOTHING"
        )
        .insert()
        .await?;
        Ok(())
    }

    /// Expire bounded batches without waiting on a currently running settlement.
    pub async fn sweep_exhausted() -> laravel::Result<u64> {
        let now = laravel::now().timestamp();
        let terminal_at = now.as_second();
        let count = db::query!(
            "WITH due AS (
               SELECT id FROM agent_deliveries WHERE acked_at IS NULL AND terminal_at IS NULL
               AND parked_run_id IS NULL AND (attempts::bigint - attempt_base) >= attempt_cap AND available_at <= {now}
               ORDER BY available_at,id LIMIT 100 FOR UPDATE SKIP LOCKED
             ), dead AS (
               UPDATE agent_deliveries d SET terminal_at = {terminal_at}, receipt_hash = NULL,
                  terminal_reason = CASE WHEN EXISTS (SELECT 1 FROM agent_runner_steps r WHERE r.delivery_id = d.id)
                      THEN 'runner_unknown' ELSE 'attempts_exhausted' END
               FROM due WHERE d.id = due.id RETURNING d.*
             ) INSERT INTO agent_delivery_terminal_audit
               (delivery_id,generation,organization_id,project_id,issue_id,queue_attempts,kind,recorded_at)
             SELECT d.id,d.redrive_generation,i.organization_id,i.project_id,d.issue_id,d.attempts,d.terminal_reason,{terminal_at}
             FROM dead d JOIN issues i ON i.id = d.issue_id ON CONFLICT DO NOTHING"
        ).insert().await?;
        Ok(count.rows_affected())
    }

    /// Use the activity written by the domain transaction, not the best-effort
    /// broadcast. Store only references, never an issue snapshot or history values.
    pub async fn enqueue(activity: &IssueActivity) -> laravel::Result<()> {
        let kind = match (activity.action, activity.field_name.as_deref()) {
            (ActivityAction::Created | ActivityAction::Updated, Some("assignee_id"))
                if activity.new_value.is_some() =>
            {
                Self::ASSIGNED
            }
            (ActivityAction::Updated, Some("status_id")) => Self::TRANSITIONED,
            _ => return Ok(()),
        };
        let id = activity.id as i64;
        let now = laravel::now();
        let cutoff = Self::replay_cutoff();
        #[cfg(feature = "agent-runtime")]
        let lineage = trusted_delivery_origin(activity).await?;
        #[cfg(feature = "agent-runtime")]
        if lineage.as_ref().is_some_and(|origin| !origin.source_enabled) {
            return Ok(());
        }
        #[cfg(feature = "agent-runtime")]
        if let Some(origin) = &lineage {
            let root = origin.root;
            if db::query!(
                "SELECT delivery_id AS id FROM agent_run_delivery_lineage WHERE root_run_id = {root} AND activity_id = {id}"
            )
            .select_one_as::<DeliveryId>()
            .await?
            .is_some()
            {
                return Ok(());
            }
        }

        #[cfg(feature = "agent-runtime")]
        if let Some(origin) = &lineage
            && (!compasify_agent_runtime::handoff_allowed(origin.hop, origin.handoffs))
        {
            let root = origin.root;
            let rows = db::query!(
                "INSERT INTO agent_run_blocked_handoffs (root_run_id, activity_id)
                 VALUES ({root}, {id}) ON CONFLICT DO NOTHING"
            )
            .insert()
            .await?;
            if rows.rows_affected() > 0 {
                AuditLogger::record(
                    origin.organization_id as u64,
                    None,
                    "agents",
                    "agent.handoff_stopped",
                    Some("agent_run"),
                    Some(root as u64),
                    "Stopped a run handoff at the chain limit",
                    serde_json::json!({"reason":"max_handoff_hops","activity_id":id}),
                    None,
                )
                .await?;
            }
            return Ok(());
        }
        #[cfg(not(feature = "agent-runtime"))]
        if provenance::current_correlation_id().is_some_and(|correlation| correlation.starts_with("runline_")) {
            return Ok(());
        }
        #[cfg(feature = "agent-runtime")]
        let runtime_delivery = lineage.is_some();
        #[cfg(not(feature = "agent-runtime"))]
        let runtime_delivery = false;
        let created = db::query!(
            "INSERT INTO agent_deliveries
            (agent_subscription_id, issue_activity_id, issue_id, attempts, available_at, created_at, updated_at)
            SELECT s.id, h.id, i.id, 0, {now}, {now}, {now}
            FROM issue_activities h JOIN issues i ON i.id = h.issue_id
            JOIN agent_accounts a ON a.user_id = i.assignee_id AND a.project_id = i.project_id
                AND a.organization_id = i.organization_id AND a.revoked_at IS NULL
            JOIN agent_subscriptions s ON s.agent_account_id = a.id AND s.event_kind = {kind}
            LEFT JOIN project_agent_runtime_settings ps ON ps.project_id = i.project_id
            LEFT JOIN user_agent_runtime_settings us ON us.user_id = a.sponsor_id
            WHERE (NOT {runtime_delivery} OR (a.sponsor_id IS NOT NULL AND COALESCE(ps.enabled,true) AND COALESCE(us.enabled,true)))
            AND h.id = {id} AND h.created_at > {cutoff} AND h.created_at >= s.created_at AND i.deleted_at IS NULL AND i.archived_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM issue_activities later WHERE later.issue_id = i.id
                    AND later.field_name = 'assignee_id' AND later.id > h.id)
            FOR KEY SHARE OF s
            ON CONFLICT (agent_subscription_id, issue_activity_id) DO NOTHING RETURNING id"
        )
        .select_one_as::<DeliveryId>()
        .await?;
        #[cfg(not(feature = "agent-runtime"))]
        let _legacy_delivery_id = created.map(|row| row.id);
        #[cfg(feature = "agent-runtime")]
        if let (Some(row), Some(origin)) = (created, lineage) {
            let delivery = row.id;
            let root = origin.root;
            let parent = origin.parent;
            let hop = origin.hop + 1;
            let inserted = db::query!(
                "INSERT INTO agent_run_delivery_lineage (delivery_id, activity_id, root_run_id, parent_run_id, hop,
                    target_project_runtime_generation, target_sponsor_runtime_generation)
                 SELECT d.id, {id}, {root}, {parent}, {hop}, COALESCE(ps.generation,0), COALESCE(us.generation,0)
                 FROM agent_deliveries d JOIN agent_subscriptions s ON s.id = d.agent_subscription_id
                 JOIN agent_accounts a ON a.id = s.agent_account_id
                 LEFT JOIN project_agent_runtime_settings ps ON ps.project_id = a.project_id
                 LEFT JOIN user_agent_runtime_settings us ON us.user_id = a.sponsor_id
                 WHERE d.id = {delivery} AND a.sponsor_id IS NOT NULL AND COALESCE(ps.enabled,true) AND COALESCE(us.enabled,true)"
            ).insert().await?;
            if inserted.rows_affected() == 0 {
                db::query!("DELETE FROM agent_deliveries WHERE id = {delivery}")
                    .delete()
                    .await?;
                return Ok(());
            }
            db::query!("UPDATE agent_runs SET handoffs = handoffs + 1 WHERE id = {root}")
                .update()
                .await?;
        }
        Ok(())
    }
}

#[cfg(feature = "agent-runtime")]
async fn trusted_delivery_origin(activity: &IssueActivity) -> laravel::Result<Option<DeliveryOrigin>> {
    if !matches!(
        provenance::current_actor_type(),
        ActorType::Agent | ActorType::Automation
    ) {
        return Ok(None);
    }
    let Some(correlation) = provenance::current_correlation_id().filter(|x| x.starts_with("runline_")) else {
        // Existing delivery behavior is unchanged, but this is not proof of a run lineage.
        return Ok(None);
    };
    let issue = activity.issue_id as i64;
    let row = db::query!(
        "SELECT p.id AS parent, r.id AS root, p.hop, p.organization_id, r.handoffs,
           (a.sponsor_id IS NOT NULL AND a.revoked_at IS NULL AND COALESCE(ps.enabled,true) AND COALESCE(us.enabled,true)
            AND COALESCE(ps.generation,0) = p.project_runtime_generation
            AND COALESCE(us.generation,0) = p.sponsor_runtime_generation) AS source_enabled
         FROM agent_run_effect_origins o JOIN agent_runs p ON p.id = o.run_id
         JOIN agent_runs r ON r.id = COALESCE(p.root_run_id, p.id)
         JOIN issues i ON i.id = {issue}
         JOIN agent_accounts a ON a.id = p.agent_account_id
         LEFT JOIN project_agent_runtime_settings ps ON ps.project_id = p.project_id
         LEFT JOIN user_agent_runtime_settings us ON us.user_id = a.sponsor_id
         WHERE o.correlation_id = {correlation} AND i.organization_id = p.organization_id
         AND r.organization_id = p.organization_id FOR UPDATE OF r"
    )
    .select_one_as::<DeliveryOrigin>()
    .await?;
    row.map(Some)
        .ok_or_else(|| laravel::abort_with(409, "Agent delivery lineage is unavailable."))
}
