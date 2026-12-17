use laravel::db::Transaction;

/// Adds live bi-directional sync tables for Redmine & collaboration connectors
/// plus encrypted DB-managed connector profiles (coexisting with env profiles).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE sync_live_exchange_configs (
            connection_id bigint PRIMARY KEY REFERENCES sync_connections(id) ON DELETE CASCADE,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            mode text NOT NULL DEFAULT 'mirror' CHECK(mode IN ('mirror','bidirectional','paused')),
            strategy text NOT NULL DEFAULT 'queue'
                CHECK(strategy IN ('queue','source_wins','compasify_wins','last_write_wins')),
            generation bigint NOT NULL DEFAULT 1 CHECK(generation > 0),
            status_map jsonb NOT NULL DEFAULT '{}'::jsonb,
            project_map jsonb NOT NULL DEFAULT '{}'::jsonb,
            applying xid8,
            last_synced_at timestamptz,
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE sync_live_exchange_baselines (
            connection_id bigint NOT NULL REFERENCES sync_live_exchange_configs(connection_id) ON DELETE CASCADE,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            source_id bigint NOT NULL,
            project_id bigint NOT NULL,
            source_project bigint NOT NULL,
            subject_hash text NOT NULL,
            status_hash text NOT NULL,
            remote_updated_at timestamptz,
            remote_lock_version bigint,
            last_journal_id bigint NOT NULL DEFAULT 0,
            synced_comment_ids jsonb NOT NULL DEFAULT '[]'::jsonb,
            PRIMARY KEY(connection_id, issue_id),
            UNIQUE(connection_id, source_id)
        )",
        "CREATE TABLE sync_live_exchange_conflicts (
            id bigserial PRIMARY KEY,
            connection_id bigint NOT NULL REFERENCES sync_live_exchange_configs(connection_id) ON DELETE CASCADE,
            generation bigint NOT NULL,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            source_id bigint NOT NULL,
            field text NOT NULL CHECK(field IN ('subject','status')),
            source_value text NOT NULL,
            local_value text NOT NULL,
            seal text NOT NULL,
            state text NOT NULL DEFAULT 'review' CHECK(state IN ('review','resolved','cancelled')),
            choice text CHECK(choice IN ('source','compasify')),
            approver_id bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            resolved_at timestamptz
        )",
        "CREATE INDEX sync_live_exchange_conflicts_open
            ON sync_live_exchange_conflicts(connection_id, generation, state, id)
            WHERE state = 'review'",
        "CREATE TABLE sync_connector_profiles (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            created_by bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            provider text NOT NULL CHECK(provider IN (
                'jira','linear','github','gitlab','trello','asana',
                'clickup','monday','youtrack','openproject','plane'
            )),
            alias text NOT NULL,
            target_project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            mapping_json jsonb NOT NULL,
            settings_cipher text NOT NULL,
            bidirectional_enabled boolean NOT NULL DEFAULT false,
            conflict_strategy text NOT NULL DEFAULT 'queue'
                CHECK(conflict_strategy IN ('queue','source_wins','compasify_wins','last_write_wins')),
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE(organization_id, provider, alias)
        )",
        "CREATE INDEX sync_connector_profiles_org_provider
            ON sync_connector_profiles(organization_id, provider)",
        "CREATE TABLE sync_collab_exchange_state (
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            source_id text NOT NULL,
            status_value text NOT NULL,
            labels_json jsonb NOT NULL DEFAULT '[]'::jsonb,
            synced_comment_hashes jsonb NOT NULL DEFAULT '[]'::jsonb,
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            PRIMARY KEY(connection_id, issue_id),
            UNIQUE(connection_id, source_id)
        )",
        "CREATE TABLE sync_collab_exchange_conflicts (
            id bigserial PRIMARY KEY,
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            source_id text NOT NULL,
            field text NOT NULL CHECK(field IN ('status','labels')),
            source_value text NOT NULL,
            local_value text NOT NULL,
            seal text NOT NULL,
            state text NOT NULL DEFAULT 'review' CHECK(state IN ('review','resolved','cancelled')),
            choice text CHECK(choice IN ('source','compasify')),
            approver_id bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            resolved_at timestamptz
        )",
        "CREATE INDEX sync_collab_exchange_conflicts_open
            ON sync_collab_exchange_conflicts(connection_id, state, id)
            WHERE state = 'review'",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
