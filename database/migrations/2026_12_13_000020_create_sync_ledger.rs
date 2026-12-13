use laravel::db::Transaction;

/// Connections are identities, not mutable endpoint settings. No URL, credential, source
/// payload or private note is stored in the ledger. Every run pins an immutable revision.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "CREATE TABLE sync_connections (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            provider varchar(64) NOT NULL,
            instance_fingerprint varchar(64) NOT NULL,
            can_read boolean NOT NULL,
            can_write boolean NOT NULL,
            created_by bigint NOT NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (organization_id, provider, instance_fingerprint),
            UNIQUE (id, organization_id)
        )",
        "CREATE TABLE sync_mapping_revisions (
            id bigserial PRIMARY KEY,
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            rules jsonb NOT NULL CHECK (jsonb_typeof(rules) = 'object'),
            created_by bigint NOT NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (connection_id, id)
        )",
        "CREATE FUNCTION sync_reject_identity_change() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN RAISE EXCEPTION 'sync identities and mapping revisions are immutable'; END;
        $$",
        "CREATE TRIGGER sync_connection_immutable
            BEFORE UPDATE OF id, organization_id, provider, instance_fingerprint, created_by, created_at
            ON sync_connections FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TRIGGER sync_revision_immutable BEFORE UPDATE ON sync_mapping_revisions
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TABLE sync_checkpoints (
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            scope varchar(256) NOT NULL,
            position bigint NOT NULL DEFAULT 0 CHECK (position >= 0),
            cursor_token text,
            blocked_type varchar(64),
            blocked_id text,
            generation bigint NOT NULL DEFAULT 0,
            lease_until timestamptz,
            sealed boolean NOT NULL DEFAULT false,
            PRIMARY KEY (connection_id, scope),
            CHECK ((blocked_id IS NULL) = (blocked_type IS NULL))
        )",
        "CREATE TABLE sync_runs (
            id bigserial PRIMARY KEY,
            connection_id bigint NOT NULL,
            scope varchar(256) NOT NULL,
            generation bigint NOT NULL,
            revision_id bigint NOT NULL,
            actor_id bigint NOT NULL,
            mode varchar(24) NOT NULL CHECK (mode IN ('cutover', 'mirror', 'bidirectional')),
            state varchar(24) NOT NULL CHECK (state IN ('running', 'expired', 'completed', 'paused')),
            started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            ended_at timestamptz,
            UNIQUE (connection_id, scope, generation),
            UNIQUE (connection_id, id),
            FOREIGN KEY (connection_id, scope) REFERENCES sync_checkpoints(connection_id, scope) ON DELETE CASCADE,
            FOREIGN KEY (connection_id, revision_id) REFERENCES sync_mapping_revisions(connection_id, id) ON DELETE CASCADE
        )",
        "CREATE TABLE external_entity_mappings (
            connection_id bigint NOT NULL,
            organization_id bigint NOT NULL,
            source_entity_type varchar(64) NOT NULL,
            source_id text NOT NULL,
            compasify_entity_type varchar(64) NOT NULL,
            compasify_entity_id bigint NOT NULL,
            source_updated_at timestamptz,
            source_version text NOT NULL,
            checksum varchar(64) NOT NULL,
            target_version text NOT NULL,
            last_run_id bigint NOT NULL,
            PRIMARY KEY (connection_id, source_entity_type, source_id),
            FOREIGN KEY (connection_id, organization_id) REFERENCES sync_connections(id, organization_id) ON DELETE CASCADE,
            FOREIGN KEY (connection_id, last_run_id) REFERENCES sync_runs(connection_id, id) ON DELETE CASCADE
        )",
        // Non-unique: several historical identities may intentionally resolve to the same member.
        "CREATE INDEX external_entity_mappings_reverse ON external_entity_mappings
            (organization_id, connection_id, compasify_entity_type, compasify_entity_id)",
        "CREATE TABLE sync_item_results (
            id bigserial PRIMARY KEY,
            run_id bigint NOT NULL REFERENCES sync_runs(id) ON DELETE CASCADE,
            position bigint NOT NULL CHECK (position > 0),
            source_entity_type varchar(64) NOT NULL,
            source_id text NOT NULL,
            receipt varchar(64) NOT NULL,
            decision varchar(16) NOT NULL CHECK (decision IN ('create', 'update', 'unchanged', 'conflict', 'error')),
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE UNIQUE INDEX sync_success_receipt ON sync_item_results (run_id, position)
            WHERE decision IN ('create', 'update', 'unchanged')",
        "CREATE INDEX sync_results_by_source ON sync_item_results (run_id, source_entity_type, source_id, id)",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
