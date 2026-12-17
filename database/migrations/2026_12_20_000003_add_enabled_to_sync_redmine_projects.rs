use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE sync_redmine_projects
         ADD COLUMN IF NOT EXISTS enabled boolean NOT NULL DEFAULT true",
    )
    .statement()
    .await?;
    Ok(())
}
