use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        // An imported author is evidence, not a User, login, membership or role grant.
        "CREATE TABLE sync_historical_authors (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL,
            connection_id bigint NOT NULL,
            source_id text NOT NULL,
            display_name text NOT NULL,
            user_id bigint REFERENCES users(id) ON DELETE SET NULL,
            role_id bigint REFERENCES project_roles(id) ON DELETE SET NULL,
            UNIQUE (connection_id, source_id),
            FOREIGN KEY (connection_id, organization_id) REFERENCES sync_connections(id, organization_id) ON DELETE CASCADE
        )",
        "CREATE TABLE sync_issue_origins (
            issue_id bigint PRIMARY KEY REFERENCES issues(id) ON DELETE CASCADE,
            connection_id bigint NOT NULL REFERENCES sync_connections(id) ON DELETE CASCADE,
            source_id text NOT NULL,
            author_id bigint NOT NULL REFERENCES sync_historical_authors(id) ON DELETE CASCADE,
            UNIQUE (connection_id, source_id)
        )",
        // The approved source inventory is never reconstructed from successes. Expected
        // state, in contrast, advances after each committed, verified destination write.
        "CREATE TABLE sync_wizard_runs (
            id bigint PRIMARY KEY REFERENCES sync_runs(id) ON DELETE CASCADE,
            active_run_id bigint NOT NULL UNIQUE REFERENCES sync_runs(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            manifest jsonb NOT NULL,
            expected jsonb NOT NULL,
            processed integer NOT NULL DEFAULT 0 CHECK (processed >= 0),
            state varchar(16) NOT NULL CHECK (state IN ('running', 'paused', 'blocked', 'completed'))
        )",
        "CREATE TRIGGER sync_wizard_approval_immutable BEFORE UPDATE OF id, project_id, manifest ON sync_wizard_runs
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TABLE sync_wizard_attempts (
            wizard_id bigint NOT NULL REFERENCES sync_wizard_runs(id) ON DELETE CASCADE,
            run_id bigint PRIMARY KEY REFERENCES sync_runs(id) ON DELETE CASCADE
        )",
        "CREATE INDEX sync_wizard_attempt_history ON sync_wizard_attempts (wizard_id, run_id)",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
