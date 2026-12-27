use laravel::db::Transaction;

/// Which designs publish a library, so that others can be offered it without reading every file.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE page_interfaces ADD COLUMN library_revision varchar(255)")
        .statement()
        .await?;
    Ok(())
}
