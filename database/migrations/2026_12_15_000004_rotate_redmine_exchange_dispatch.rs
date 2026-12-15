use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE sync_exchange_modes ADD COLUMN last_selected_at timestamptz")
        .statement()
        .await?;
    Ok(())
}
