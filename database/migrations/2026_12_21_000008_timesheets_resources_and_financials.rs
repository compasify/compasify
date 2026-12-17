use laravel::db::Transaction;

/// Adds Timesheets Hub & Live Timer (activity_types, timesheet_periods, worklog_timers,
/// worklogs extensions), Org Resource Management (job_roles, placeholder_users,
/// resource_bookings), and Dual Rate Cards / Project Budgets (capacity_rates extensions,
/// project_budgets, project_budget_items).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE activity_types (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            is_billable_default boolean NOT NULL DEFAULT true,
            is_active boolean NOT NULL DEFAULT true,
            position integer NOT NULL DEFAULT 0,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (organization_id, name)
        )",
        "CREATE TABLE timesheet_periods (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            period_start date NOT NULL,
            period_end date NOT NULL,
            status text NOT NULL DEFAULT 'draft'
                CHECK (status IN ('draft', 'submitted', 'approved', 'rejected', 'locked')),
            submitted_at timestamptz,
            reviewed_by bigint REFERENCES users(id) ON DELETE SET NULL,
            reviewed_at timestamptz,
            review_note text,
            locked_at timestamptz,
            total_minutes integer NOT NULL DEFAULT 0,
            billable_minutes integer NOT NULL DEFAULT 0,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (organization_id, user_id, period_start, period_end)
        )",
        "CREATE INDEX idx_timesheet_periods_org_status ON timesheet_periods (organization_id, status, period_start DESC)",
        "ALTER TABLE worklogs
            ADD COLUMN activity_type_id bigint REFERENCES activity_types(id) ON DELETE SET NULL,
            ADD COLUMN is_billable boolean NOT NULL DEFAULT true,
            ADD COLUMN timesheet_period_id bigint REFERENCES timesheet_periods(id) ON DELETE SET NULL,
            ADD COLUMN approval_status text NOT NULL DEFAULT 'draft'
                CHECK (approval_status IN ('draft', 'submitted', 'approved', 'rejected', 'locked')),
            ADD COLUMN cost_rate_cents integer,
            ADD COLUMN bill_rate_cents integer,
            ADD COLUMN currency_code text NOT NULL DEFAULT 'USD'",
        "CREATE INDEX idx_worklogs_period ON worklogs (timesheet_period_id)",
        "CREATE TABLE worklog_timers (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            activity_type_id bigint REFERENCES activity_types(id) ON DELETE SET NULL,
            is_billable boolean NOT NULL DEFAULT true,
            description text,
            started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            stopped_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_worklog_timers_active ON worklog_timers (user_id) WHERE stopped_at IS NULL",
        "CREATE TABLE job_roles (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            default_cost_rate_cents bigint NOT NULL DEFAULT 0,
            default_bill_rate_cents bigint NOT NULL DEFAULT 0,
            currency_code text NOT NULL DEFAULT 'USD',
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (organization_id, name)
        )",
        "CREATE TABLE placeholder_users (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            job_role_id bigint REFERENCES job_roles(id) ON DELETE SET NULL,
            name text NOT NULL,
            skills jsonb NOT NULL DEFAULT '[]'::jsonb,
            daily_capacity_minutes integer NOT NULL DEFAULT 480,
            replaced_by_user_id bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_placeholder_users_org ON placeholder_users (organization_id)",
        "CREATE TABLE resource_bookings (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            user_id bigint REFERENCES users(id) ON DELETE CASCADE,
            placeholder_user_id bigint REFERENCES placeholder_users(id) ON DELETE CASCADE,
            job_role_id bigint REFERENCES job_roles(id) ON DELETE SET NULL,
            booking_type text NOT NULL DEFAULT 'hard'
                CHECK (booking_type IN ('soft', 'hard')),
            allocation_mode text NOT NULL DEFAULT 'basic'
                CHECK (allocation_mode IN ('basic', 'daily', 'flexible')),
            start_date date NOT NULL,
            end_date date NOT NULL,
            total_minutes integer NOT NULL DEFAULT 0,
            daily_minutes jsonb NOT NULL DEFAULT '{}'::jsonb,
            notes text,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            CHECK (user_id IS NOT NULL OR placeholder_user_id IS NOT NULL)
        )",
        "CREATE INDEX idx_resource_bookings_org_dates ON resource_bookings (organization_id, start_date, end_date)",
        "CREATE INDEX idx_resource_bookings_project ON resource_bookings (project_id)",
        "ALTER TABLE capacity_rates
            ADD COLUMN cost_rate_cents integer,
            ADD COLUMN bill_rate_cents integer,
            ADD COLUMN currency_code text NOT NULL DEFAULT 'USD',
            ADD COLUMN job_role_id bigint REFERENCES job_roles(id) ON DELETE SET NULL",
        "CREATE TABLE project_budgets (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            name text NOT NULL,
            currency_code text NOT NULL DEFAULT 'USD',
            budget_type text NOT NULL DEFAULT 'time_and_materials'
                CHECK (budget_type IN ('time_and_materials', 'fixed_price', 'capex', 'opex')),
            planned_labor_cents bigint NOT NULL DEFAULT 0,
            planned_non_labor_cents bigint NOT NULL DEFAULT 0,
            alert_threshold_pcts jsonb NOT NULL DEFAULT '[75, 90, 100]'::jsonb,
            last_alert_pct integer NOT NULL DEFAULT 0,
            fiscal_year integer,
            notes text,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_project_budgets_project ON project_budgets (project_id)",
        "CREATE TABLE project_budget_items (
            id bigserial PRIMARY KEY,
            project_budget_id bigint NOT NULL REFERENCES project_budgets(id) ON DELETE CASCADE,
            category text NOT NULL DEFAULT 'material'
                CHECK (category IN ('labor', 'material', 'fixed', 'unit')),
            cost_class text NOT NULL DEFAULT 'opex'
                CHECK (cost_class IN ('capex', 'opex')),
            description text NOT NULL,
            quantity double precision NOT NULL DEFAULT 1,
            unit_cost_cents bigint NOT NULL DEFAULT 0,
            planned_cents bigint NOT NULL DEFAULT 0,
            actual_cents bigint NOT NULL DEFAULT 0,
            incurred_on date,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_project_budget_items_budget ON project_budget_items (project_budget_id)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
