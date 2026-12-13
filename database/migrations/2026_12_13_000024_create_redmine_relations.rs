use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE issue_links ADD COLUMN delay_days integer NOT NULL DEFAULT 0,
            ADD CONSTRAINT issue_links_delay CHECK (delay_days = 0 OR link_type = 'precedes')",
        // Don't add columns to origins: existing wizard receipts hash the entire row.
        "ALTER TABLE sync_issue_origins ADD UNIQUE (connection_id, source_id, issue_id)",
        "CREATE TABLE sync_redmine_issue_redirects (
            connection_id bigint NOT NULL,
            source_id text NOT NULL CHECK (source_id ~ '^[1-9][0-9]*$'),
            issue_id bigint NOT NULL,
            external_key text GENERATED ALWAYS AS ('#' || source_id) STORED,
            PRIMARY KEY (connection_id, source_id),
            FOREIGN KEY (connection_id, source_id, issue_id)
              REFERENCES sync_issue_origins(connection_id, source_id, issue_id) ON DELETE CASCADE
        )",
        // Record the target ID rather than cascading on link deletion. On replay a
        // removed or replaced destination must surface as drift, not be re-created.
        "CREATE TABLE sync_relation_effects (
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            issue_id bigint NOT NULL,
            issue_to_id bigint NOT NULL,
            relation_type text NOT NULL,
            relation_id bigint,
            delay_days integer NOT NULL,
            target_id bigint NOT NULL,
            PRIMARY KEY (connection_id, issue_id, issue_to_id, relation_type),
            UNIQUE (connection_id, relation_id)
        )",
        "CREATE TABLE sync_relation_reports (
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            issue_id bigint NOT NULL,
            issue_to_id bigint NOT NULL,
            relation_type text NOT NULL,
            delay_days integer NOT NULL,
            reason text NOT NULL CHECK (reason IN ('cycle','out_of_scope','parent_conflict','relation_conflict')),
            PRIMARY KEY (connection_id, issue_id, issue_to_id, relation_type)
        )",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
