use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE system_settings
         ADD COLUMN IF NOT EXISTS show_public_home_page BOOLEAN NOT NULL DEFAULT TRUE",
    )
    .statement()
    .await?;

    Ok(())
}
