use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // No backfill: a pre-existing proposal has no trustworthy target snapshot.
    tx.query(
        "ALTER TABLE agent_run_approvals
         ADD COLUMN transition_from_status_id bigint,
         ADD COLUMN transition_to_status_id bigint,
         ADD CONSTRAINT agent_approval_status_pair CHECK (
            (transition_from_status_id IS NULL AND transition_to_status_id IS NULL)
            OR (action_kind = 'transition' AND transition_from_status_id IS NOT NULL
                AND transition_to_status_id IS NOT NULL)
         )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX agent_run_approvals_due ON agent_run_approvals (expires_at,run_id)
         WHERE state IN ('pending','approved')",
    )
    .statement()
    .await?;
    Ok(())
}
