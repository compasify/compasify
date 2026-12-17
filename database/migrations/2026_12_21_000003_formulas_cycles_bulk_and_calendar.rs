use laravel::db::Transaction;

/// Adds server-side formula/rollup metadata on custom fields, composite
/// history index for JQL v2, automated cycle cadence settings, on-hold
/// issue state, async bulk operation job tracking, private revocable
/// iCal feeds, and external calendar connections.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE custom_fields
            ADD COLUMN IF NOT EXISTS formula_config jsonb NOT NULL DEFAULT '{}'::jsonb,
            ADD COLUMN IF NOT EXISTS is_computed boolean NOT NULL DEFAULT false",
        "CREATE INDEX IF NOT EXISTS idx_icfv_cf_value_text
            ON issue_custom_field_values (custom_field_id, value_text)",
        "CREATE INDEX IF NOT EXISTS idx_icfv_cf_value_number
            ON issue_custom_field_values (custom_field_id, value_number)",
        "CREATE INDEX IF NOT EXISTS idx_issue_activities_field_issue_created
            ON issue_activities (field_name, issue_id, created_at DESC)",
        "ALTER TABLE sprints
            ADD COLUMN IF NOT EXISTS is_cooldown boolean NOT NULL DEFAULT false,
            ADD COLUMN IF NOT EXISTS cycle_number integer",
        "CREATE TABLE project_cycle_cadences (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL UNIQUE REFERENCES projects(id) ON DELETE CASCADE,
            enabled boolean NOT NULL DEFAULT false,
            duration_days integer NOT NULL DEFAULT 14 CHECK (duration_days BETWEEN 1 AND 90),
            cooldown_days integer NOT NULL DEFAULT 0 CHECK (cooldown_days BETWEEN 0 AND 30),
            upcoming_count integer NOT NULL DEFAULT 2 CHECK (upcoming_count BETWEEN 1 AND 6),
            auto_rollover boolean NOT NULL DEFAULT true,
            name_prefix text NOT NULL DEFAULT 'Cycle',
            next_cycle_number integer NOT NULL DEFAULT 1,
            anchor_start_date date,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "ALTER TABLE issues
            ADD COLUMN IF NOT EXISTS is_on_hold boolean NOT NULL DEFAULT false,
            ADD COLUMN IF NOT EXISTS on_hold_reason text",
        "CREATE TABLE bulk_operation_jobs (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            operation text NOT NULL,
            status text NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'running', 'completed', 'failed')),
            total_count integer NOT NULL DEFAULT 0,
            processed_count integer NOT NULL DEFAULT 0,
            succeeded_count integer NOT NULL DEFAULT 0,
            failed_count integer NOT NULL DEFAULT 0,
            payload jsonb NOT NULL DEFAULT '{}'::jsonb,
            result_summary jsonb NOT NULL DEFAULT '{}'::jsonb,
            error_message text,
            started_at timestamptz,
            completed_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_bulk_operation_jobs_org_user_created
            ON bulk_operation_jobs (organization_id, user_id, created_at DESC)",
        "CREATE TABLE calendar_feed_tokens (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            project_id bigint REFERENCES projects(id) ON DELETE CASCADE,
            name text NOT NULL,
            scope text NOT NULL DEFAULT 'my_tasks'
                CHECK (scope IN ('my_tasks', 'project', 'assigned_and_watching')),
            token_hash text NOT NULL UNIQUE,
            token_prefix text NOT NULL,
            last_accessed_at timestamptz,
            revoked_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_calendar_feed_tokens_user_active
            ON calendar_feed_tokens (user_id, revoked_at)",
        "CREATE TABLE external_calendar_connections (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            provider text NOT NULL CHECK (provider IN ('google', 'outlook', 'caldav')),
            account_email text NOT NULL,
            calendar_id text NOT NULL DEFAULT 'primary',
            sync_direction text NOT NULL DEFAULT 'two_way'
                CHECK (sync_direction IN ('outbound', 'inbound', 'two_way')),
            enabled boolean NOT NULL DEFAULT true,
            access_token_encrypted text,
            refresh_token_encrypted text,
            sync_cursor text,
            last_synced_at timestamptz,
            last_error text,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_external_calendar_connections_org_user
            ON external_calendar_connections (organization_id, user_id)",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
