use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        // The approved mapping and issue list are fixed when the run starts, so a
        // resumed run never imports something the administrator did not preview.
        "CREATE TABLE sync_redmine_import_runs (
            id bigserial PRIMARY KEY,
            connection_id bigint NOT NULL REFERENCES sync_redmine_connections(connection_id) ON DELETE CASCADE,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            actor_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            kind text NOT NULL CHECK (kind IN ('issues','extras')),
            state text NOT NULL DEFAULT 'queued' CHECK (state IN ('queued','running','complete','failed')),
            mapping jsonb NOT NULL,
            source_ids jsonb NOT NULL,
            phase text NOT NULL,
            position bigint NOT NULL DEFAULT 0 CHECK (position >= 0),
            memo jsonb NOT NULL,
            report jsonb NOT NULL,
            attempt bigint NOT NULL DEFAULT 1,
            stalls integer NOT NULL DEFAULT 0,
            error_code text,
            lease_until timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            finished_at timestamptz
        )",
        "CREATE UNIQUE INDEX sync_redmine_import_runs_active ON sync_redmine_import_runs (connection_id)
            WHERE state IN ('queued','running')",
        "CREATE INDEX sync_redmine_import_runs_latest ON sync_redmine_import_runs (connection_id, id DESC)",
        // Resume point of a listing that is read in date windows. It only counts
        // while the scan still has the same upper bound.
        "ALTER TABLE sync_redmine_projects
            ADD COLUMN listing_walk jsonb,
            ADD COLUMN listing_upper timestamptz",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
