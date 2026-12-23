use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE system_settings ADD COLUMN IF NOT EXISTS mail_smtp_custom_ca_pem TEXT")
        .statement()
        .await?;

    Ok(())
}
