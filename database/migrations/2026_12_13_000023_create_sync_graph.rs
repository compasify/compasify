use laravel::db::Transaction;

/// Projection metadata lives beside, not in, pre-existing issue rows.
/// In particular the custom value envelope preserves decimal/string lexemes
/// that the native f64 search index cannot reconstruct.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE sync_redmine_connections ADD COLUMN graph_generation bigint, ADD COLUMN graph_checked_at timestamptz",
        "CREATE TABLE sync_graph_imports(
            connection_id bigint PRIMARY KEY REFERENCES sync_connections(id) ON DELETE CASCADE,
            seal text NOT NULL,
            source_version text NOT NULL,
            run_id bigint NOT NULL,
            FOREIGN KEY(connection_id,run_id) REFERENCES sync_runs(connection_id,id) ON DELETE CASCADE
        )",
        "CREATE TABLE sync_graph_projects(
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            source_id bigint NOT NULL,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            parent_id bigint,
            PRIMARY KEY(connection_id,source_id), UNIQUE(connection_id,project_id),
            FOREIGN KEY(connection_id,parent_id) REFERENCES sync_graph_projects(connection_id,source_id)
        )",
        "CREATE TABLE sync_graph_activities(
            id bigserial PRIMARY KEY,
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            source_id bigint NOT NULL,
            name text NOT NULL,
            UNIQUE(connection_id,source_id)
        )",
        "CREATE TABLE sync_graph_memberships(
            id bigserial PRIMARY KEY,
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            source_id bigint NOT NULL,
            project_id bigint NOT NULL,
            assignment_ids jsonb NOT NULL,
            UNIQUE(connection_id,source_id),
            FOREIGN KEY(connection_id,project_id) REFERENCES sync_graph_projects(connection_id,project_id) ON DELETE CASCADE
        )",
        "CREATE TABLE sync_graph_fields(
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            source_id bigint NOT NULL,
            field_id bigint NOT NULL UNIQUE REFERENCES custom_fields(id) ON DELETE CASCADE,
            definition jsonb NOT NULL,
            PRIMARY KEY(connection_id,source_id), UNIQUE(connection_id,field_id)
        )",
        "CREATE TABLE sync_graph_issues(
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            issue_id bigint PRIMARY KEY REFERENCES issues(id) ON DELETE CASCADE,
            done_ratio smallint NOT NULL CHECK(done_ratio BETWEEN 0 AND 100),
            UNIQUE(connection_id,issue_id)
        )",
        "CREATE TABLE sync_graph_values(
            connection_id bigint NOT NULL,
            issue_id bigint NOT NULL,
            field_id bigint NOT NULL,
            original jsonb NOT NULL,
            PRIMARY KEY(issue_id,field_id),
            FOREIGN KEY(connection_id,field_id) REFERENCES sync_graph_fields(connection_id,field_id) ON DELETE CASCADE,
            FOREIGN KEY(connection_id,issue_id) REFERENCES sync_graph_issues(connection_id,issue_id) ON DELETE CASCADE
        )"
    ] { tx.query(statement).statement().await?; }
    Ok(())
}
