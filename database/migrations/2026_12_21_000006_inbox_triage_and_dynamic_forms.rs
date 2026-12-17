use laravel::db::Transaction;

/// Adds Project Inbox triage lifecycle columns on issues, project triage
/// routing rules, and dynamic branching / blueprint launch / domain-restriction
/// columns on project forms.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE issues
            ADD COLUMN IF NOT EXISTS intake_status text
                CHECK (intake_status IS NULL OR intake_status IN ('pending', 'snoozed', 'accepted', 'declined', 'merged')),
            ADD COLUMN IF NOT EXISTS intake_source text,
            ADD COLUMN IF NOT EXISTS snoozed_until timestamptz,
            ADD COLUMN IF NOT EXISTS declined_reason text,
            ADD COLUMN IF NOT EXISTS merged_into_issue_id bigint REFERENCES issues(id) ON DELETE SET NULL,
            ADD COLUMN IF NOT EXISTS intake_metadata jsonb NOT NULL DEFAULT '{}'::jsonb",
        "CREATE INDEX IF NOT EXISTS idx_issues_project_intake
            ON issues (project_id, intake_status, snoozed_until)
            WHERE intake_status IS NOT NULL",
        "CREATE TABLE project_triage_rules (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            name text NOT NULL,
            is_active boolean NOT NULL DEFAULT true,
            match_keywords jsonb NOT NULL DEFAULT '[]'::jsonb,
            match_source text,
            default_assignee_id bigint REFERENCES users(id) ON DELETE SET NULL,
            default_priority_id bigint REFERENCES priorities(id) ON DELETE SET NULL,
            default_labels jsonb NOT NULL DEFAULT '[]'::jsonb,
            auto_accept boolean NOT NULL DEFAULT false,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_project_triage_rules_project
            ON project_triage_rules (project_id, is_active)",
        "ALTER TABLE project_forms
            ADD COLUMN IF NOT EXISTS blueprint_id bigint REFERENCES project_blueprints(id) ON DELETE SET NULL,
            ADD COLUMN IF NOT EXISTS blueprint_launch_date_field text,
            ADD COLUMN IF NOT EXISTS allowed_email_domains jsonb NOT NULL DEFAULT '[]'::jsonb,
            ADD COLUMN IF NOT EXISTS branding_config jsonb NOT NULL DEFAULT '{}'::jsonb,
            ADD COLUMN IF NOT EXISTS branching_rules jsonb NOT NULL DEFAULT '[]'::jsonb",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
