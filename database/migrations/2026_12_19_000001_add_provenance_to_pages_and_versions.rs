use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE page_versions ADD COLUMN IF NOT EXISTS actor_type VARCHAR(32) NOT NULL DEFAULT 'human' CHECK (actor_type IN ('human', 'agent', 'automation', 'sync'))",
        "ALTER TABLE page_versions ADD COLUMN IF NOT EXISTS correlation_id VARCHAR(128) NULL",
        "ALTER TABLE page_comments ADD COLUMN IF NOT EXISTS actor_type VARCHAR(32) NOT NULL DEFAULT 'human' CHECK (actor_type IN ('human', 'agent', 'automation', 'sync'))",
        "ALTER TABLE page_comments ADD COLUMN IF NOT EXISTS correlation_id VARCHAR(128) NULL",
        "ALTER TABLE page_change_requests ADD COLUMN IF NOT EXISTS actor_type VARCHAR(32) NOT NULL DEFAULT 'human' CHECK (actor_type IN ('human', 'agent', 'automation', 'sync'))",
        "ALTER TABLE page_change_requests ADD COLUMN IF NOT EXISTS correlation_id VARCHAR(128) NULL",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS last_actor_type VARCHAR(32) NOT NULL DEFAULT 'human' CHECK (last_actor_type IN ('human', 'agent', 'automation', 'sync'))",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS last_correlation_id VARCHAR(128) NULL",
        "CREATE INDEX IF NOT EXISTS page_versions_actor_type_idx ON page_versions (page_id, actor_type)",
        "CREATE INDEX IF NOT EXISTS page_comments_actor_type_idx ON page_comments (page_id, actor_type)",
        "CREATE INDEX IF NOT EXISTS page_change_requests_actor_type_idx ON page_change_requests (page_id, actor_type)",
        "CREATE INDEX IF NOT EXISTS pages_last_actor_type_idx ON pages (organization_id, last_actor_type)",
    ] {
        tx.query(statement).statement().await?;
    }

    Ok(())
}
