use laravel::db::Transaction;

/// Adds organization-configurable N-level work item hierarchy, server-side
/// parent rollup columns on issues, multi-homing issue placements across
/// projects, and multi-board / cross-project / action board capabilities.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE organization_hierarchy_levels (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            level integer NOT NULL CHECK (level BETWEEN 0 AND 7),
            name text NOT NULL,
            slug text NOT NULL,
            is_subtask_level boolean NOT NULL DEFAULT false,
            color text NOT NULL DEFAULT '#0C66E4',
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (organization_id, level),
            UNIQUE (organization_id, slug)
        )",
        "INSERT INTO organization_hierarchy_levels (organization_id, level, name, slug, is_subtask_level, color)
            SELECT id, 0, 'Sub-task', 'sub-task', true, '#4BADE8' FROM organizations
            ON CONFLICT (organization_id, level) DO NOTHING",
        "INSERT INTO organization_hierarchy_levels (organization_id, level, name, slug, is_subtask_level, color)
            SELECT id, 1, 'Standard', 'standard', false, '#0C66E4' FROM organizations
            ON CONFLICT (organization_id, level) DO NOTHING",
        "INSERT INTO organization_hierarchy_levels (organization_id, level, name, slug, is_subtask_level, color)
            SELECT id, 2, 'Epic', 'epic', false, '#8F7EE7' FROM organizations
            ON CONFLICT (organization_id, level) DO NOTHING",
        "ALTER TABLE issues
            ADD COLUMN rolled_up_start_date date,
            ADD COLUMN rolled_up_due_date date,
            ADD COLUMN rolled_up_estimate_minutes integer,
            ADD COLUMN rolled_up_spent_minutes integer,
            ADD COLUMN rolled_up_percent_done integer
                CHECK (rolled_up_percent_done IS NULL OR (rolled_up_percent_done >= 0 AND rolled_up_percent_done <= 100)),
            ADD COLUMN rollup_children_total integer NOT NULL DEFAULT 0,
            ADD COLUMN rollup_children_done integer NOT NULL DEFAULT 0,
            ADD COLUMN rollup_progress_mode text NOT NULL DEFAULT 'weighted'
                CHECK (rollup_progress_mode IN ('weighted', 'average'))",
        "CREATE TABLE issue_project_placements (
            id bigserial PRIMARY KEY,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            board_column_override bigint REFERENCES board_columns(id) ON DELETE SET NULL,
            added_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (issue_id, project_id)
        )",
        "CREATE INDEX issue_project_placements_project_idx
            ON issue_project_placements(project_id, issue_id)",
        "ALTER TABLE boards
            ADD COLUMN organization_id bigint REFERENCES organizations(id) ON DELETE CASCADE,
            ADD COLUMN saved_filter_id bigint REFERENCES saved_filters(id) ON DELETE SET NULL,
            ADD COLUMN filter_jql text,
            ADD COLUMN column_axis text NOT NULL DEFAULT 'status'
                CHECK (column_axis IN ('status', 'assignee', 'fix_version', 'priority', 'parent')),
            ADD COLUMN is_default boolean NOT NULL DEFAULT false,
            ADD COLUMN position integer NOT NULL DEFAULT 0,
            ADD COLUMN created_by bigint REFERENCES users(id) ON DELETE SET NULL",
        "UPDATE boards b SET organization_id = p.organization_id, is_default = true
            FROM projects p WHERE b.project_id = p.id",
        "ALTER TABLE boards ALTER COLUMN organization_id SET NOT NULL",
        "ALTER TABLE boards ALTER COLUMN project_id DROP NOT NULL",
        "CREATE INDEX boards_org_project_idx ON boards(organization_id, project_id, position, id)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
