use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS properties JSONB NOT NULL DEFAULT '{}'::jsonb",
        "CREATE INDEX IF NOT EXISTS pages_properties_gin_idx ON pages USING GIN (properties)",
        "ALTER TABLE page_versions ADD COLUMN IF NOT EXISTS version_name VARCHAR(160) NULL",
        "ALTER TABLE page_versions ADD COLUMN IF NOT EXISTS version_note TEXT NULL",
    ] {
        tx.query(statement).statement().await?;
    }

    Ok(())
}
