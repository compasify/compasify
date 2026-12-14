use laravel::db::Transaction;

/// Encrypted canonical records and native projection handles. Reuse the existing
/// mapping, run, conflict and checkpoint tables; do not build a parallel ledger.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "CREATE TABLE sync_catalog_entries (
            id bigserial PRIMARY KEY,
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            source_kind varchar(64) NOT NULL,
            source_id text NOT NULL,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            issue_id bigint UNIQUE REFERENCES issues(id) ON DELETE CASCADE,
            payload_cipher text NOT NULL,
            UNIQUE (connection_id, source_kind, source_id),
            CHECK ((source_kind = 'issue') = (issue_id IS NOT NULL))
        )",
        "CREATE TRIGGER sync_catalog_identity BEFORE UPDATE OF id, connection_id, source_kind,
            source_id, project_id, issue_id ON sync_catalog_entries
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TABLE sync_catalog_reports (
            run_id bigint PRIMARY KEY REFERENCES sync_runs(id) ON DELETE CASCADE,
            high_water timestamptz,
            report jsonb NOT NULL CHECK (jsonb_typeof(report) = 'object')
        )",
        "CREATE TRIGGER sync_catalog_report_immutable BEFORE UPDATE ON sync_catalog_reports
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
