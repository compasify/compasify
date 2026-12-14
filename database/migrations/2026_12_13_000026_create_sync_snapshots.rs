use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE sync_snapshot_runs(
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL,
            connection_id bigint NOT NULL,
            actor_id bigint NOT NULL,
            snapshot_hash text NOT NULL CHECK(snapshot_hash ~ '^[a-f0-9]{64}$'),
            instance_fingerprint text NOT NULL CHECK(instance_fingerprint ~ '^[a-f0-9]{64}$'),
            frozen_at timestamptz NOT NULL,
            seal text NOT NULL CHECK(seal ~ '^[a-f0-9]{64}$'),
            graph_seal text NOT NULL CHECK(graph_seal ~ '^[a-f0-9]{64}$'),
            expected_rows bigint NOT NULL CHECK(expected_rows > 0),
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            state text NOT NULL CHECK(state IN ('staging','ready','queued','running','restored','completed')),
            run_id bigint,
            UNIQUE (connection_id,snapshot_hash,seal),
            UNIQUE (id,snapshot_hash),
            FOREIGN KEY (connection_id,organization_id) REFERENCES sync_connections(id,organization_id) ON DELETE CASCADE,
            FOREIGN KEY (connection_id,run_id) REFERENCES sync_runs(connection_id,id),
            CHECK((state='completed')=(run_id IS NOT NULL))
        )",
        "CREATE UNIQUE INDEX sync_snapshot_single_cutover ON sync_snapshot_runs(connection_id)
             WHERE state IN ('queued','running','completed')",
        "CREATE TABLE sync_snapshot_rows(
            operation_id bigint NOT NULL,
            snapshot_hash text NOT NULL,
            source_table text NOT NULL,
            source_key bigint NOT NULL CHECK(source_key > 0),
            ordinal bigint NOT NULL CHECK(ordinal >= 0),
            payload_cipher text NOT NULL,
            PRIMARY KEY(operation_id,snapshot_hash,source_table,source_key),
            UNIQUE(operation_id,ordinal),
            FOREIGN KEY(operation_id,snapshot_hash) REFERENCES sync_snapshot_runs(id,snapshot_hash) ON DELETE CASCADE
        )",
        "CREATE TRIGGER sync_snapshot_row_immutable BEFORE UPDATE ON sync_snapshot_rows
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TRIGGER sync_snapshot_approval_immutable BEFORE UPDATE OF id,organization_id,actor_id,connection_id,
            snapshot_hash,instance_fingerprint,frozen_at,seal,graph_seal,expected_rows,created_at ON sync_snapshot_runs
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
