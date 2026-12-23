use laravel::db::{AssertSqlSafe, Transaction};

/// Lets approval requests cover any kind of item and keep their history.
/// Every new column is nullable or has a default, so a previous release can still write rows.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for (table, column, kind) in [
        ("approval_requests", "entity_type", 'c'),
        ("approval_requests", "status", 'c'),
        ("approval_decisions", "decision", 'c'),
        ("approval_decisions", "reviewer_id", 'f'),
    ] {
        tx.query(drop_constraints(table, column, kind)).statement().await?;
    }

    for sql in [
        "ALTER TABLE approval_requests
            ADD CONSTRAINT approval_requests_status_check
                CHECK (status IN ('pending', 'approved', 'changes_requested', 'rejected', 'cancelled', 'superseded')),
            ADD COLUMN subject_revision text,
            ADD COLUMN subject_hash text,
            ADD COLUMN subject_meta jsonb NOT NULL DEFAULT '{}'::jsonb,
            ADD COLUMN exclusive boolean NOT NULL DEFAULT false,
            ADD COLUMN invalidated_at timestamptz,
            ADD COLUMN legacy_page_approval_id bigint UNIQUE,
            ADD COLUMN due_reminder_sent_at timestamptz",
        "CREATE UNIQUE INDEX approval_requests_one_open_per_subject
            ON approval_requests (entity_type, entity_id)
            WHERE status = 'pending' AND exclusive",
        "CREATE INDEX idx_approval_requests_subject ON approval_requests (entity_type, entity_id, id DESC)",
        "ALTER TABLE approval_stages ADD COLUMN action text NOT NULL DEFAULT 'approve'",
        "ALTER TABLE approval_decisions
            ADD CONSTRAINT approval_decisions_decision_check
                CHECK (decision IN
                    ('pending', 'approved', 'changes_requested', 'rejected', 'removed', 'handed_over')),
            ADD CONSTRAINT approval_decisions_reviewer_id_fkey
                FOREIGN KEY (reviewer_id) REFERENCES users(id) ON DELETE RESTRICT,
            ADD COLUMN origin text NOT NULL DEFAULT 'assigned' CHECK (origin IN ('assigned', 'override')),
            ADD COLUMN picked_by text NOT NULL DEFAULT 'submitter' CHECK (picked_by IN ('submitter', 'flow')),
            ADD COLUMN handed_over_from_id bigint REFERENCES approval_decisions(id) ON DELETE SET NULL,
            ADD COLUMN evidence jsonb",
        "CREATE INDEX idx_approval_decisions_reviewer ON approval_decisions (reviewer_id, decision)",
        "CREATE TABLE approval_events (
            id bigserial PRIMARY KEY,
            approval_request_id bigint NOT NULL REFERENCES approval_requests(id) ON DELETE CASCADE,
            approval_stage_id bigint REFERENCES approval_stages(id) ON DELETE CASCADE,
            actor_id bigint REFERENCES users(id) ON DELETE SET NULL,
            kind text NOT NULL,
            payload jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_approval_events_request ON approval_events (approval_request_id, id)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}

/// Drops a column's `CHECK` (`c`) or foreign key (`f`) constraints under whatever names they have.
fn drop_constraints(table: &str, column: &str, kind: char) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!(
        "DO $$
        DECLARE found record;
        BEGIN
            FOR found IN
                SELECT c.conname FROM pg_constraint c
                JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = ANY (c.conkey)
                WHERE c.conrelid = '{table}'::regclass AND c.contype = '{kind}' AND a.attname = '{column}'
            LOOP
                EXECUTE format('ALTER TABLE {table} DROP CONSTRAINT %I', found.conname);
            END LOOP;
        END $$"
    ))
}
