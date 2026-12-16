use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE automation_rule_runs ADD COLUMN IF NOT EXISTS trigger_page_id BIGINT NULL REFERENCES pages(id) ON DELETE SET NULL",
        "CREATE INDEX IF NOT EXISTS idx_automation_rule_runs_rule_page_started ON automation_rule_runs (automation_rule_id, trigger_page_id, started_at)",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
