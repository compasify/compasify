use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE project_agent_runtime_settings (
            project_id bigint PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
            enabled boolean NOT NULL DEFAULT true,
            generation bigint NOT NULL DEFAULT 0 CHECK (generation >= 0)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE user_agent_runtime_settings (
            user_id bigint PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
            enabled boolean NOT NULL DEFAULT true,
            generation bigint NOT NULL DEFAULT 0 CHECK (generation >= 0)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "ALTER TABLE agent_runs
            ADD COLUMN project_runtime_generation bigint NOT NULL DEFAULT 0,
            ADD COLUMN sponsor_runtime_generation bigint NOT NULL DEFAULT 0",
    )
    .statement()
    .await?;
    tx.query(
        "ALTER TABLE agent_run_delivery_lineage
            ADD COLUMN target_project_runtime_generation bigint NOT NULL DEFAULT 0,
            ADD COLUMN target_sponsor_runtime_generation bigint NOT NULL DEFAULT 0",
    )
    .statement()
    .await?;
    Ok(())
}
