use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE EXTENSION IF NOT EXISTS pg_trgm")
        .statement()
        .await?;

    tx.query(
        "ALTER TABLE issues
         ADD COLUMN fts_vector tsvector GENERATED ALWAYS AS (
             setweight(to_tsvector('english', coalesce(key, '')), 'A') ||
             setweight(to_tsvector('english', coalesce(summary, '')), 'A') ||
             setweight(to_tsvector('english', coalesce(description_text, '')), 'B')
         ) STORED",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX issues_fts_vector_gin_idx ON issues USING GIN (fts_vector)")
        .statement()
        .await?;

    tx.query("CREATE INDEX issues_summary_trgm_idx ON issues USING GIN (summary gin_trgm_ops)")
        .statement()
        .await?;

    tx.query("CREATE INDEX issues_key_trgm_idx ON issues USING GIN (key gin_trgm_ops)")
        .statement()
        .await?;

    tx.query("CREATE INDEX issues_custom_fields_gin_idx ON issues USING GIN (custom_fields jsonb_path_ops)")
        .statement()
        .await?;

    tx.query("CREATE INDEX issues_org_project_status_idx ON issues (organization_id, project_id, status_id)")
        .statement()
        .await?;

    tx.query("CREATE INDEX issues_org_assignee_status_idx ON issues (organization_id, assignee_id, status_id)")
        .statement()
        .await?;

    tx.query("CREATE INDEX issues_org_priority_idx ON issues (organization_id, priority_id)")
        .statement()
        .await?;

    tx.query("CREATE INDEX issues_org_resolved_at_idx ON issues (organization_id, resolved_at)")
        .statement()
        .await?;

    Ok(())
}
