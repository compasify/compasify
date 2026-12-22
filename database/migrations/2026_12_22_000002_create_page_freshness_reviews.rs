use laravel::db::Transaction;

/// Remembers when someone last confirmed a page is still accurate despite later work changes.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE IF NOT EXISTS page_freshness_reviews (
            page_id bigint PRIMARY KEY REFERENCES pages(id) ON DELETE CASCADE,
            reviewed_by_id bigint REFERENCES users(id) ON DELETE SET NULL,
            reviewed_at timestamptz NOT NULL
        )",
    )
    .statement()
    .await?;
    Ok(())
}
