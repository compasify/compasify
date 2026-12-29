use laravel::db::Transaction;

/// An empty storage driver or region now means "use the environment". The old column defaults could
/// not be told apart from a saved choice, so rows still holding them become empty. The environment
/// already won over a saved `local`, so the disk in use does not change.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE system_settings
            ALTER COLUMN storage_driver DROP NOT NULL,
            ALTER COLUMN storage_driver DROP DEFAULT,
            ALTER COLUMN s3_region DROP NOT NULL,
            ALTER COLUMN s3_region DROP DEFAULT",
    )
    .statement()
    .await?;
    // A row with its own bucket was filled in by an administrator, so its region is a real choice.
    tx.query("UPDATE system_settings SET s3_region = NULL WHERE s3_region = 'us-east-1' AND s3_bucket IS NULL")
        .statement()
        .await?;
    tx.query("UPDATE system_settings SET storage_driver = NULL WHERE storage_driver = 'local'")
        .statement()
        .await?;

    Ok(())
}
