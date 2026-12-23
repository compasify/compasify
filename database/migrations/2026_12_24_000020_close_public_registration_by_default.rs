use laravel::db::Transaction;

/// New installations start with public registration closed. An installation that already has users
/// keeps the setting its administrator is running with.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE system_settings ALTER COLUMN allow_public_registration SET DEFAULT FALSE")
        .statement()
        .await?;
    tx.query(
        "UPDATE system_settings SET allow_public_registration = FALSE
         WHERE NOT EXISTS (SELECT 1 FROM users)",
    )
    .statement()
    .await?;

    Ok(())
}
