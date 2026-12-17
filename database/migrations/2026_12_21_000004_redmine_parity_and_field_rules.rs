use laravel::db::Transaction;

/// Adds project sub-project hierarchy & member inheritance, 5-mode shared
/// versions, field-level workflow permission rules, custom select state
/// machines, shared option bundles, multi-entity custom field values, threaded
/// resolvable & internal comments, checklist due dates & templates, and user
/// working hours / out-of-office deferral support.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE projects
            ADD COLUMN IF NOT EXISTS parent_project_id bigint REFERENCES projects(id) ON DELETE SET NULL,
            ADD COLUMN IF NOT EXISTS inherit_members boolean NOT NULL DEFAULT false",
        "CREATE INDEX IF NOT EXISTS idx_projects_org_parent
            ON projects (organization_id, parent_project_id)",
        "ALTER TABLE versions
            ADD COLUMN IF NOT EXISTS sharing_scope text NOT NULL DEFAULT 'none'
                CHECK (sharing_scope IN ('none', 'descendants', 'hierarchy', 'tree', 'system'))",
        "CREATE TABLE workflow_field_rules (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            workflow_id bigint NOT NULL REFERENCES workflows(id) ON DELETE CASCADE,
            project_role_id bigint REFERENCES project_roles(id) ON DELETE CASCADE,
            issue_type_id bigint REFERENCES issue_types(id) ON DELETE CASCADE,
            status_id bigint NOT NULL REFERENCES statuses(id) ON DELETE CASCADE,
            field_key text NOT NULL,
            rule_mode text NOT NULL DEFAULT 'default'
                CHECK (rule_mode IN ('default', 'required', 'read_only', 'hidden')),
            author_exception_mode text
                CHECK (author_exception_mode IS NULL OR author_exception_mode IN ('default', 'required', 'read_only', 'hidden')),
            assignee_exception_mode text
                CHECK (assignee_exception_mode IS NULL OR assignee_exception_mode IN ('default', 'required', 'read_only', 'hidden')),
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_workflow_field_rules_lookup
            ON workflow_field_rules (workflow_id, status_id, field_key)",
        "CREATE TABLE custom_field_state_machines (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            custom_field_id bigint NOT NULL REFERENCES custom_fields(id) ON DELETE CASCADE,
            from_value text,
            to_value text NOT NULL,
            allowed_role_ids jsonb NOT NULL DEFAULT '[]'::jsonb,
            guard_jql text,
            require_comment boolean NOT NULL DEFAULT false,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_cf_state_machines_field_from
            ON custom_field_state_machines (custom_field_id, from_value)",
        "CREATE TABLE custom_field_option_bundles (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            description text,
            options jsonb NOT NULL DEFAULT '[]'::jsonb,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (organization_id, name)
        )",
        "ALTER TABLE custom_fields
            ADD COLUMN IF NOT EXISTS option_bundle_id bigint REFERENCES custom_field_option_bundles(id) ON DELETE SET NULL,
            ADD COLUMN IF NOT EXISTS entity_scope text NOT NULL DEFAULT 'issue'
                CHECK (entity_scope IN ('issue', 'project', 'version', 'worklog'))",
        "CREATE TABLE entity_custom_field_values (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            entity_type text NOT NULL CHECK (entity_type IN ('project', 'version', 'worklog')),
            entity_id bigint NOT NULL,
            custom_field_id bigint NOT NULL REFERENCES custom_fields(id) ON DELETE CASCADE,
            value_json jsonb,
            value_text text,
            value_number double precision,
            value_date timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (entity_type, entity_id, custom_field_id)
        )",
        "CREATE INDEX idx_entity_cf_values_lookup
            ON entity_custom_field_values (entity_type, entity_id)",
        "ALTER TABLE comments
            ADD COLUMN IF NOT EXISTS parent_comment_id bigint REFERENCES comments(id) ON DELETE CASCADE,
            ADD COLUMN IF NOT EXISTS is_internal boolean NOT NULL DEFAULT false,
            ADD COLUMN IF NOT EXISTS resolved_at timestamptz,
            ADD COLUMN IF NOT EXISTS resolved_by bigint REFERENCES users(id) ON DELETE SET NULL",
        "CREATE INDEX IF NOT EXISTS idx_comments_issue_parent
            ON comments (issue_id, parent_comment_id)",
        "ALTER TABLE issue_checklist_items
            ADD COLUMN IF NOT EXISTS due_date date",
        "CREATE TABLE checklist_templates (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint REFERENCES projects(id) ON DELETE CASCADE,
            issue_type_id bigint REFERENCES issue_types(id) ON DELETE SET NULL,
            name text NOT NULL,
            items jsonb NOT NULL DEFAULT '[]'::jsonb,
            auto_apply boolean NOT NULL DEFAULT false,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "ALTER TABLE users
            ADD COLUMN IF NOT EXISTS work_hours_config jsonb NOT NULL DEFAULT '{}'::jsonb,
            ADD COLUMN IF NOT EXISTS ooo_until timestamptz,
            ADD COLUMN IF NOT EXISTS ooo_message text",
        "CREATE TABLE deferred_notifications (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            issue_id bigint REFERENCES issues(id) ON DELETE CASCADE,
            event_type text NOT NULL,
            title text NOT NULL,
            body text,
            deliver_after timestamptz NOT NULL,
            delivered_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_deferred_notifications_due
            ON deferred_notifications (user_id, delivered_at, deliver_after)",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
