use laravel::db::Transaction;

/// Suspending an account closes it in every organization, so a directory can instead take the
/// people it no longer returns out of its own organization only.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE directory_configs ADD COLUMN remove_missing boolean NOT NULL DEFAULT false")
        .statement()
        .await?;

    Ok(())
}
