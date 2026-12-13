use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE saved_filter_shares (
            id bigserial PRIMARY KEY,
            saved_filter_id bigint NOT NULL REFERENCES saved_filters(id) ON DELETE CASCADE,
            share_type varchar(32) NOT NULL,
            target_id bigint NULL,
            permission varchar(16) NOT NULL DEFAULT 'view',
            created_at timestamptz NOT NULL DEFAULT NOW()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_saved_filter_shares_filter ON saved_filter_shares (saved_filter_id)",
    )
    .statement()
    .await?;

    Ok(())
}
