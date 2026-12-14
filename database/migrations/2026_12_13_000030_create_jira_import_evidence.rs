use laravel::db::Transaction;

/// Private, append-only importer receipts. Keep the original native IDs even after
/// a move/deletion: a stale receipt is a conflict, not permission to recreate.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "CREATE TABLE jira_import_evidence (
            job_id bigint NOT NULL REFERENCES import_jobs(id) ON DELETE CASCADE,
            issue_id bigint PRIMARY KEY,
            project_id bigint NOT NULL,
            local_key text NOT NULL,
            source_key_hash varchar(64) NOT NULL,
            instance_fingerprint varchar(64),
            source_project bigint CHECK (source_project > 0),
            source_id bigint CHECK (source_id > 0),
            CHECK (num_nonnulls(instance_fingerprint, source_project, source_id) IN (0, 3))
        )",
        "CREATE INDEX jira_import_job ON jira_import_evidence (job_id)",
        // Do not make the external ID unique: legacy imports may legitimately
        // repeat a file. Both rows must remain visible to the ambiguity check.
        "CREATE INDEX jira_import_source ON jira_import_evidence (instance_fingerprint, source_id)",
        "CREATE TRIGGER jira_import_immutable BEFORE UPDATE ON jira_import_evidence
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
