use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE agent_runner_suggestions
         ADD COLUMN issue_id bigint,
         ADD COLUMN run_id bigint REFERENCES agent_runs(id),
         ADD COLUMN approval_id bigint REFERENCES agent_run_approvals(id),
         ADD COLUMN dismissed_by bigint,
         ADD COLUMN dismissed_at bigint,
         ADD CONSTRAINT agent_runner_suggestions_dismiss_pair CHECK ((dismissed_by IS NULL) = (dismissed_at IS NULL))",
    )
    .statement()
    .await?;
    tx.query(
        "UPDATE agent_runner_suggestions s
         SET issue_id = d.issue_id
         FROM agent_deliveries d
         WHERE d.id = s.delivery_id AND s.issue_id IS NULL",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX agent_runner_suggestions_preview_idx
         ON agent_runner_suggestions (delivery_id DESC)
         WHERE admission_mode = 0 AND dismissed_at IS NULL",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX agent_runner_suggestions_run_approval_idx
         ON agent_runner_suggestions (run_id, approval_id)
         WHERE run_id IS NOT NULL AND approval_id IS NOT NULL",
    )
    .statement()
    .await?;
    Ok(())
}
