use laravel::db::Transaction;

/// Adds project-level feature flags and work type settings JSONB columns,
/// descriptions for board custom filters, project access requests, and
/// project outbound email audit logs.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE projects
            ADD COLUMN IF NOT EXISTS feature_flags jsonb NOT NULL DEFAULT '{}'::jsonb,
            ADD COLUMN IF NOT EXISTS work_type_settings jsonb NOT NULL DEFAULT '{}'::jsonb",
        "ALTER TABLE board_quick_filters
            ADD COLUMN IF NOT EXISTS description text",
        "CREATE TABLE IF NOT EXISTS project_access_requests (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            requested_role_id bigint REFERENCES project_roles(id) ON DELETE SET NULL,
            message text,
            status text NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'approved', 'denied')),
            reviewed_by bigint REFERENCES users(id) ON DELETE SET NULL,
            reviewed_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX IF NOT EXISTS idx_project_access_requests_project_status
            ON project_access_requests (project_id, status, created_at DESC)",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_project_access_requests_pending_unique
            ON project_access_requests (project_id, user_id)
            WHERE status = 'pending'",
        "CREATE TABLE IF NOT EXISTS project_email_audit_logs (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            issue_id bigint REFERENCES issues(id) ON DELETE SET NULL,
            issue_key text,
            recipient_user_id bigint REFERENCES users(id) ON DELETE SET NULL,
            recipient_name text NOT NULL,
            recipient_email text NOT NULL,
            event_type text NOT NULL,
            status text NOT NULL
                CHECK (status IN ('sent', 'actionable', 'blocked', 'non_actionable', 'bounced', 'deferred')),
            details text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX IF NOT EXISTS idx_project_email_audit_logs_project_created
            ON project_email_audit_logs (project_id, created_at DESC)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
