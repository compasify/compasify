use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        // The transport checkpoint tracks complete reads, not domain writes. No
        // partial inventory is treated as a successful external entity mapping.
        "CREATE TABLE sync_redmine_connections (
            connection_id bigint PRIMARY KEY REFERENCES sync_connections(id) ON DELETE CASCADE,
            settings_cipher text NOT NULL,
            discovery_cipher text,
            state varchar(16) NOT NULL CHECK (state IN ('ready','queued','running','paused','denied','failed','complete')),
            reauth_required boolean NOT NULL DEFAULT false,
            scheduled boolean NOT NULL DEFAULT false,
            generation bigint NOT NULL DEFAULT 1 CHECK (generation > 0),
            lease_until timestamptz,
            error_code text,
            retry_at timestamptz,
            due_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            upper_bound timestamptz,
            full_scan boolean NOT NULL DEFAULT true,
            last_full_at timestamptz
        )",
        "CREATE INDEX sync_redmine_due ON sync_redmine_connections (due_at) WHERE scheduled",
        "CREATE TABLE sync_redmine_projects (
            connection_id bigint NOT NULL REFERENCES sync_redmine_connections(connection_id) ON DELETE CASCADE,
            project_id bigint NOT NULL CHECK (project_id > 0),
            scanned_upper timestamptz,
            approved_by bigint NOT NULL,
            approved_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            PRIMARY KEY (connection_id, project_id)
        )",
        "CREATE TABLE sync_redmine_streams (
            connection_id bigint NOT NULL, project_id bigint NOT NULL,
            resource text NOT NULL CHECK (resource IN ('issues','issue_details')),
            watermark timestamptz,
            PRIMARY KEY (connection_id, project_id, resource),
            FOREIGN KEY (connection_id, project_id) REFERENCES sync_redmine_projects(connection_id, project_id) ON DELETE CASCADE
        )",
        "CREATE TABLE sync_redmine_inventory (
            connection_id bigint NOT NULL, project_id bigint NOT NULL, source_id bigint NOT NULL CHECK (source_id > 0),
            source_updated_at timestamptz NOT NULL,
            summary_cipher text NOT NULL,
            detail_cipher text,
            detail_updated_at timestamptz,
            verified boolean NOT NULL DEFAULT true,
            pending_detail boolean NOT NULL DEFAULT true,
            PRIMARY KEY (connection_id, project_id, source_id),
            FOREIGN KEY (connection_id, project_id) REFERENCES sync_redmine_projects(connection_id, project_id) ON DELETE CASCADE
        )",
        "CREATE INDEX sync_redmine_details_due ON sync_redmine_inventory
            (connection_id, project_id, source_updated_at, source_id) WHERE pending_detail",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
