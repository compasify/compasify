use laravel::db::Transaction;

/// Adds durable automation delayed steps, native recurring task rules,
/// isolated staging project blueprints, and cross-project governance bundles
/// with dry-run preview, live-sync, and atomic rollback snapshots.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE automation_delayed_steps (
            id bigserial PRIMARY KEY,
            automation_rule_id bigint NOT NULL REFERENCES automation_rules(id) ON DELETE CASCADE,
            automation_rule_run_id bigint REFERENCES automation_rule_runs(id) ON DELETE SET NULL,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            issue_id bigint REFERENCES issues(id) ON DELETE CASCADE,
            resume_at timestamptz NOT NULL,
            remaining_steps jsonb NOT NULL DEFAULT '[]'::jsonb,
            context_json jsonb NOT NULL DEFAULT '{}'::jsonb,
            status text NOT NULL DEFAULT 'pending'
                CHECK (status IN ('pending', 'executed', 'failed')),
            executed_at timestamptz,
            error_message text,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_automation_delayed_steps_due
            ON automation_delayed_steps (status, resume_at)
            WHERE status = 'pending'",
        "CREATE TABLE recurring_task_rules (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            source_issue_id bigint REFERENCES issues(id) ON DELETE SET NULL,
            issue_type_id bigint NOT NULL REFERENCES issue_types(id) ON DELETE RESTRICT,
            summary text NOT NULL,
            description_json jsonb,
            priority_id bigint REFERENCES priorities(id) ON DELETE SET NULL,
            assignee_id bigint REFERENCES users(id) ON DELETE SET NULL,
            schedule_mode text NOT NULL DEFAULT 'weekly'
                CHECK (schedule_mode IN ('daily', 'weekly', 'monthly', 'cron', 'after_completion')),
            cron_expression text,
            interval_days integer,
            reset_subtasks boolean NOT NULL DEFAULT true,
            reset_checklists boolean NOT NULL DEFAULT true,
            auto_assign_active_sprint boolean NOT NULL DEFAULT false,
            enabled boolean NOT NULL DEFAULT true,
            next_run_at timestamptz,
            last_run_at timestamptz,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_recurring_task_rules_due
            ON recurring_task_rules (enabled, schedule_mode, next_run_at)",
        "CREATE INDEX idx_recurring_task_rules_project
            ON recurring_task_rules (project_id, source_issue_id)",
        "CREATE TABLE project_blueprints (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            description text,
            template text NOT NULL DEFAULT 'scrum'
                CHECK (template IN ('scrum', 'kanban')),
            status text NOT NULL DEFAULT 'draft'
                CHECK (status IN ('draft', 'published')),
            staging_data jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_project_blueprints_org
            ON project_blueprints (organization_id, status)",
        "CREATE TABLE governance_bundles (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            description text,
            version integer NOT NULL DEFAULT 1,
            bundle_config jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_governance_bundles_org
            ON governance_bundles (organization_id)",
        "CREATE TABLE governance_bundle_projects (
            id bigserial PRIMARY KEY,
            bundle_id bigint NOT NULL REFERENCES governance_bundles(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            last_synced_version integer,
            last_synced_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (bundle_id, project_id)
        )",
        "CREATE TABLE governance_bundle_sync_runs (
            id bigserial PRIMARY KEY,
            bundle_id bigint NOT NULL REFERENCES governance_bundles(id) ON DELETE CASCADE,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            actor_id bigint REFERENCES users(id) ON DELETE SET NULL,
            bundle_version integer NOT NULL DEFAULT 1,
            is_dry_run boolean NOT NULL DEFAULT false,
            status text NOT NULL DEFAULT 'previewed'
                CHECK (status IN ('previewed', 'applied', 'rolled_back')),
            affected_projects_count integer NOT NULL DEFAULT 0,
            impact_report jsonb NOT NULL DEFAULT '{}'::jsonb,
            rollback_snapshot jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            rolled_back_at timestamptz
        )",
        "CREATE INDEX idx_governance_bundle_sync_runs_bundle
            ON governance_bundle_sync_runs (bundle_id, created_at DESC)",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
