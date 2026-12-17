use laravel::db::Transaction;

/// Extends issues and issue_links with full CPM scheduling metadata, 4-type
/// dependencies (FS/SS/FF/SF) with lag/lead & elapsed basis, enriched baseline
/// snapshots, project scheduling configuration, transactional schedule commit
/// batches with undo tokens, and live schedule import run reports.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE issues
            ADD COLUMN scheduling_mode text NOT NULL DEFAULT 'auto'
                CHECK (scheduling_mode IN ('auto', 'manual')),
            ADD COLUMN constraint_type text NOT NULL DEFAULT 'asap'
                CHECK (constraint_type IN ('asap', 'alap', 'mso', 'mfo', 'snet', 'snlt', 'fnet', 'fnlt')),
            ADD COLUMN constraint_date date,
            ADD COLUMN deadline_date date,
            ADD COLUMN task_type text NOT NULL DEFAULT 'fixed_units'
                CHECK (task_type IN ('fixed_units', 'fixed_duration', 'fixed_work')),
            ADD COLUMN effort_driven boolean NOT NULL DEFAULT false,
            ADD COLUMN is_inactive boolean NOT NULL DEFAULT false,
            ADD COLUMN percent_complete_mode text NOT NULL DEFAULT 'status_based'
                CHECK (percent_complete_mode IN ('work_based', 'status_based', 'manual')),
            ADD COLUMN manual_percent_complete integer
                CHECK (manual_percent_complete IS NULL OR (manual_percent_complete >= 0 AND manual_percent_complete <= 100)),
            ADD COLUMN duration_minutes integer
                CHECK (duration_minutes IS NULL OR duration_minutes >= 0),
            ADD COLUMN duration_unit text NOT NULL DEFAULT 'day'
                CHECK (duration_unit IN ('minute', 'hour', 'day', 'week', 'month')),
            ADD COLUMN duration_basis text NOT NULL DEFAULT 'working'
                CHECK (duration_basis IN ('working', 'elapsed')),
            ADD COLUMN is_milestone boolean NOT NULL DEFAULT false,
            ADD COLUMN leveling_delay_minutes integer NOT NULL DEFAULT 0
                CHECK (leveling_delay_minutes >= 0)",
        "ALTER TABLE issue_links DROP CONSTRAINT IF EXISTS issue_links_delay",
        "ALTER TABLE issue_links
            ADD COLUMN dependency_type text NOT NULL DEFAULT 'fs'
                CHECK (dependency_type IN ('fs', 'ss', 'ff', 'sf')),
            ADD COLUMN lag_value double precision NOT NULL DEFAULT 0,
            ADD COLUMN lag_unit text NOT NULL DEFAULT 'day'
                CHECK (lag_unit IN ('minute', 'hour', 'day', 'week', 'percent')),
            ADD COLUMN lag_basis text NOT NULL DEFAULT 'working'
                CHECK (lag_basis IN ('working', 'elapsed'))",
        "UPDATE issue_links SET lag_value = delay_days::double precision WHERE delay_days <> 0",
        "ALTER TABLE schedule_baselines
            ADD COLUMN name text,
            ADD COLUMN captured_by bigint REFERENCES users(id) ON DELETE SET NULL,
            ADD COLUMN summary_json jsonb NOT NULL DEFAULT '{}'::jsonb",
        "CREATE TABLE project_scheduling_configs (
            id bigserial PRIMARY KEY,
            project_id bigint NOT NULL UNIQUE REFERENCES projects(id) ON DELETE CASCADE,
            auto_shift_mode text NOT NULL DEFAULT 'manual_warning'
                CHECK (auto_shift_mode IN ('strict', 'shift_on_overlap', 'manual_warning')),
            working_days jsonb NOT NULL DEFAULT '[1,2,3,4,5]'::jsonb,
            hours_per_day integer NOT NULL DEFAULT 8 CHECK (hours_per_day BETWEEN 1 AND 24),
            holidays jsonb NOT NULL DEFAULT '[]'::jsonb,
            advanced_controls_enabled boolean NOT NULL DEFAULT false,
            updated_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE schedule_commit_batches (
            id bigserial PRIMARY KEY,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            actor_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            source_kind text NOT NULL CHECK (source_kind IN ('what_if', 'level_resources', 'auto_shift')),
            undo_token text NOT NULL UNIQUE,
            changes_json jsonb NOT NULL DEFAULT '[]'::jsonb,
            summary text,
            undone_at timestamptz,
            undone_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX schedule_commit_batches_project_idx
            ON schedule_commit_batches(project_id, created_at DESC)",
        "CREATE TABLE schedule_import_runs (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            actor_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            source_format text NOT NULL CHECK (source_format IN ('mpp', 'mpt', 'mspdi', 'xer', 'pdf')),
            filename text NOT NULL,
            mode text NOT NULL CHECK (mode IN ('create_project', 'append_to_project')),
            status text NOT NULL DEFAULT 'completed'
                CHECK (status IN ('queued', 'running', 'completed', 'failed')),
            report_json jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            completed_at timestamptz
        )",
        "CREATE INDEX schedule_import_runs_project_idx
            ON schedule_import_runs(project_id, created_at DESC)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
