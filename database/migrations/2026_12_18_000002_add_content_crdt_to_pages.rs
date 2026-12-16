use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS content_crdt BYTEA NULL",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS crdt_updated_at TIMESTAMPTZ NULL",
    ] {
        tx.query(statement).statement().await?;
    }

    Ok(())
}
