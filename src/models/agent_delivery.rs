use laravel::db;
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;

use super::{ActivityAction, IssueActivity};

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
                WHERE d.available_at <= {now} AND (
                    d.acked_at <= {cutoff} OR (d.acked_at IS NULL AND (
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
        db::query!(
            "INSERT INTO agent_deliveries
            (agent_subscription_id, issue_activity_id, issue_id, attempts, available_at, created_at, updated_at)
            SELECT s.id, h.id, i.id, 0, {now}, {now}, {now}
            FROM issue_activities h JOIN issues i ON i.id = h.issue_id
            JOIN agent_accounts a ON a.user_id = i.assignee_id AND a.project_id = i.project_id
                AND a.organization_id = i.organization_id AND a.revoked_at IS NULL
            JOIN agent_subscriptions s ON s.agent_account_id = a.id AND s.event_kind = {kind}
            WHERE h.id = {id} AND h.created_at > {cutoff} AND h.created_at >= s.created_at AND i.deleted_at IS NULL AND i.archived_at IS NULL
                AND NOT EXISTS (SELECT 1 FROM issue_activities later WHERE later.issue_id = i.id
                    AND later.field_name = 'assignee_id' AND later.id > h.id)
            FOR KEY SHARE OF s
            ON CONFLICT (agent_subscription_id, issue_activity_id) DO NOTHING"
        )
        .insert()
        .await?;
        Ok(())
    }
}
