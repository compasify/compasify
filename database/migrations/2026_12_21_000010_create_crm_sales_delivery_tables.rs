use laravel::db::Transaction;

/// Adds Opt-In CRM & Sales-to-Delivery Pipeline tables:
/// crm_workspace_settings, crm_contacts, crm_leads, crm_pipelines, crm_pipeline_stages,
/// crm_products, crm_deals, crm_deal_line_items, crm_activities.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE crm_workspace_settings (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL UNIQUE REFERENCES organizations(id) ON DELETE CASCADE,
            is_enabled boolean NOT NULL DEFAULT false,
            default_currency text NOT NULL DEFAULT 'USD',
            updated_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE crm_contacts (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            customer_account_id bigint REFERENCES customer_accounts(id) ON DELETE SET NULL,
            first_name text NOT NULL,
            last_name text,
            email text,
            phone text,
            job_title text,
            owner_id bigint REFERENCES users(id) ON DELETE SET NULL,
            metadata jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_crm_contacts_org ON crm_contacts (organization_id, customer_account_id)",
        "CREATE TABLE crm_pipelines (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            currency_code text NOT NULL DEFAULT 'USD',
            is_default boolean NOT NULL DEFAULT false,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE crm_pipeline_stages (
            id bigserial PRIMARY KEY,
            pipeline_id bigint NOT NULL REFERENCES crm_pipelines(id) ON DELETE CASCADE,
            name text NOT NULL,
            stage_order integer NOT NULL DEFAULT 0,
            win_probability integer NOT NULL DEFAULT 20 CHECK (win_probability BETWEEN 0 AND 100),
            rotting_days integer,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_crm_stages_pipeline ON crm_pipeline_stages (pipeline_id, stage_order)",
        "CREATE TABLE crm_products (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            sku text,
            name text NOT NULL,
            description text,
            unit_price_cents bigint NOT NULL DEFAULT 0,
            currency_code text NOT NULL DEFAULT 'USD',
            billing_cycle text NOT NULL DEFAULT 'one_time'
                CHECK (billing_cycle IN ('one_time', 'monthly', 'annual')),
            blueprint_id bigint REFERENCES project_blueprints(id) ON DELETE SET NULL,
            is_active boolean NOT NULL DEFAULT true,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE crm_deals (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            pipeline_id bigint NOT NULL REFERENCES crm_pipelines(id) ON DELETE CASCADE,
            stage_id bigint NOT NULL REFERENCES crm_pipeline_stages(id) ON DELETE RESTRICT,
            customer_account_id bigint REFERENCES customer_accounts(id) ON DELETE SET NULL,
            contact_id bigint REFERENCES crm_contacts(id) ON DELETE SET NULL,
            title text NOT NULL,
            value_cents bigint NOT NULL DEFAULT 0,
            currency_code text NOT NULL DEFAULT 'USD',
            status text NOT NULL DEFAULT 'open'
                CHECK (status IN ('open', 'won', 'lost')),
            lost_reason text,
            expected_close_date date,
            stage_entered_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            won_at timestamptz,
            owner_id bigint REFERENCES users(id) ON DELETE SET NULL,
            delivery_project_id bigint REFERENCES projects(id) ON DELETE SET NULL,
            delivery_blueprint_id bigint REFERENCES project_blueprints(id) ON DELETE SET NULL,
            smart_doc_page_id bigint REFERENCES pages(id) ON DELETE SET NULL,
            notes text,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_crm_deals_pipeline_stage ON crm_deals (pipeline_id, stage_id, status)",
        "CREATE TABLE crm_leads (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            title text NOT NULL,
            customer_account_id bigint REFERENCES customer_accounts(id) ON DELETE SET NULL,
            contact_id bigint REFERENCES crm_contacts(id) ON DELETE SET NULL,
            source text NOT NULL DEFAULT 'inbound',
            expected_value_cents bigint NOT NULL DEFAULT 0,
            currency_code text NOT NULL DEFAULT 'USD',
            status text NOT NULL DEFAULT 'new'
                CHECK (status IN ('new', 'working', 'qualified', 'archived')),
            owner_id bigint REFERENCES users(id) ON DELETE SET NULL,
            converted_deal_id bigint REFERENCES crm_deals(id) ON DELETE SET NULL,
            notes text,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_crm_leads_org ON crm_leads (organization_id, status)",
        "CREATE TABLE crm_deal_line_items (
            id bigserial PRIMARY KEY,
            deal_id bigint NOT NULL REFERENCES crm_deals(id) ON DELETE CASCADE,
            product_id bigint REFERENCES crm_products(id) ON DELETE SET NULL,
            description text NOT NULL,
            quantity double precision NOT NULL DEFAULT 1,
            unit_price_cents bigint NOT NULL DEFAULT 0,
            discount_pct double precision NOT NULL DEFAULT 0,
            total_cents bigint NOT NULL DEFAULT 0,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE crm_activities (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            deal_id bigint REFERENCES crm_deals(id) ON DELETE CASCADE,
            lead_id bigint REFERENCES crm_leads(id) ON DELETE CASCADE,
            customer_account_id bigint REFERENCES customer_accounts(id) ON DELETE SET NULL,
            kind text NOT NULL DEFAULT 'call'
                CHECK (kind IN ('call', 'meeting', 'demo', 'email', 'follow_up')),
            subject text NOT NULL,
            due_at timestamptz NOT NULL,
            completed_at timestamptz,
            owner_id bigint REFERENCES users(id) ON DELETE SET NULL,
            notes text,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_crm_activities_deal ON crm_activities (deal_id, completed_at, due_at)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
