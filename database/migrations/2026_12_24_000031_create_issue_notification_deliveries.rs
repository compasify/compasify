use laravel::db::Transaction;

/// Remembers who a queued notification already reached, so running the job again skips them.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "CREATE TABLE issue_notification_deliveries (
            job_id varchar(64) NOT NULL,
            event_type varchar(64) NOT NULL,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            channel varchar(16) NOT NULL CHECK (channel IN ('in_app', 'email', 'deferred')),
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            PRIMARY KEY (job_id, event_type, user_id, channel)
        )",
        "CREATE INDEX issue_notification_deliveries_created_idx ON issue_notification_deliveries (created_at)",
    ] {
        tx.query(statement).statement().await?;
    }

    Ok(())
}
