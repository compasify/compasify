use laravel::db::Transaction;

/// Adds Native Helpdesk/ITSM (service_portals, service_request_types, service_queues,
/// sla_policies, issue_sla_timers, cmdb_assets, issue_cmdb_assets), Sandboxed External Guests
/// (work_item_shares, issues.client_visible/portal_requester_email/itsm_kind), and Enterprise
/// Identity & Compliance (saml_providers, scim_tokens, user_passkeys, siem_streams,
/// org_retention_policies, org_backup_snapshots, cloud_storage_links).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE issues
            ADD COLUMN client_visible boolean NOT NULL DEFAULT false,
            ADD COLUMN portal_requester_email text,
            ADD COLUMN itsm_kind text
                CHECK (itsm_kind IS NULL OR itsm_kind IN ('incident', 'problem', 'change', 'service_request'))",
        "CREATE TABLE service_portals (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            slug text NOT NULL UNIQUE,
            name text NOT NULL,
            description text,
            branding_config jsonb NOT NULL DEFAULT '{}'::jsonb,
            kb_space_id bigint,
            allow_public_signup boolean NOT NULL DEFAULT true,
            is_active boolean NOT NULL DEFAULT true,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE service_request_types (
            id bigserial PRIMARY KEY,
            portal_id bigint NOT NULL REFERENCES service_portals(id) ON DELETE CASCADE,
            name text NOT NULL,
            description text,
            issue_type_id bigint NOT NULL REFERENCES issue_types(id) ON DELETE RESTRICT,
            default_priority_id bigint REFERENCES priorities(id) ON DELETE SET NULL,
            itsm_kind text NOT NULL DEFAULT 'service_request'
                CHECK (itsm_kind IN ('incident', 'problem', 'change', 'service_request')),
            portal_fields jsonb NOT NULL DEFAULT '[]'::jsonb,
            position integer NOT NULL DEFAULT 0,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE service_queues (
            id bigserial PRIMARY KEY,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            name text NOT NULL,
            jql_filter text NOT NULL DEFAULT '',
            position integer NOT NULL DEFAULT 0,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE sla_policies (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            name text NOT NULL,
            metric_kind text NOT NULL DEFAULT 'first_response'
                CHECK (metric_kind IN ('first_response', 'resolution', 'triage')),
            target_minutes integer NOT NULL DEFAULT 240,
            business_hours_only boolean NOT NULL DEFAULT true,
            work_start_hour integer NOT NULL DEFAULT 9,
            work_end_hour integer NOT NULL DEFAULT 17,
            working_days jsonb NOT NULL DEFAULT '[1,2,3,4,5]'::jsonb,
            pause_status_ids jsonb NOT NULL DEFAULT '[]'::jsonb,
            stop_status_ids jsonb NOT NULL DEFAULT '[]'::jsonb,
            priority_filter text,
            customer_tier_filter text,
            is_active boolean NOT NULL DEFAULT true,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE issue_sla_timers (
            id bigserial PRIMARY KEY,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            sla_policy_id bigint NOT NULL REFERENCES sla_policies(id) ON DELETE CASCADE,
            state text NOT NULL DEFAULT 'running'
                CHECK (state IN ('running', 'paused', 'met', 'breached')),
            started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            paused_at timestamptz,
            completed_at timestamptz,
            elapsed_business_minutes integer NOT NULL DEFAULT 0,
            target_minutes integer NOT NULL DEFAULT 240,
            due_at timestamptz,
            breached boolean NOT NULL DEFAULT false,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (issue_id, sla_policy_id)
        )",
        "CREATE TABLE cmdb_assets (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            asset_type text NOT NULL DEFAULT 'service'
                CHECK (asset_type IN ('server', 'application', 'device', 'service', 'contract')),
            name text NOT NULL,
            identifier text,
            status text NOT NULL DEFAULT 'active'
                CHECK (status IN ('active', 'maintenance', 'retired')),
            owner_id bigint REFERENCES users(id) ON DELETE SET NULL,
            attributes jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE issue_cmdb_assets (
            id bigserial PRIMARY KEY,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            asset_id bigint NOT NULL REFERENCES cmdb_assets(id) ON DELETE CASCADE,
            relation_kind text NOT NULL DEFAULT 'affected'
                CHECK (relation_kind IN ('affected', 'caused_by', 'changed_by')),
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (issue_id, asset_id)
        )",
        "CREATE TABLE work_item_shares (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            issue_id bigint REFERENCES issues(id) ON DELETE CASCADE,
            guest_user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            access_level text NOT NULL DEFAULT 'view'
                CHECK (access_level IN ('view', 'comment', 'edit')),
            expires_at timestamptz,
            granted_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_work_item_shares_guest ON work_item_shares (guest_user_id, project_id, issue_id)",
        "CREATE TABLE saml_providers (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            entity_id text NOT NULL,
            sso_url text NOT NULL,
            x509_certificate text NOT NULL,
            attribute_mapping jsonb NOT NULL DEFAULT '{}'::jsonb,
            is_active boolean NOT NULL DEFAULT true,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE scim_tokens (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            token_hash text NOT NULL UNIQUE,
            is_active boolean NOT NULL DEFAULT true,
            last_used_at timestamptz,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE user_passkeys (
            id bigserial PRIMARY KEY,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            credential_id text NOT NULL UNIQUE,
            public_key_cose text NOT NULL,
            name text NOT NULL,
            sign_count bigint NOT NULL DEFAULT 0,
            last_used_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE siem_streams (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            provider text NOT NULL DEFAULT 'webhook'
                CHECK (provider IN ('splunk', 'datadog', 'elastic', 'webhook')),
            endpoint_url text NOT NULL,
            secret_header text,
            is_active boolean NOT NULL DEFAULT true,
            last_shipped_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE org_retention_policies (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            entity_scope text NOT NULL
                CHECK (entity_scope IN ('issues', 'attachments', 'comments', 'audit_logs')),
            retention_days integer,
            legal_hold_enabled boolean NOT NULL DEFAULT false,
            legal_hold_reason text,
            updated_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (organization_id, entity_scope)
        )",
        "CREATE TABLE org_backup_snapshots (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            checksum_sha256 text NOT NULL,
            payload_json jsonb NOT NULL DEFAULT '{}'::jsonb,
            entity_counts jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE cloud_storage_links (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            provider text NOT NULL DEFAULT 'google_drive'
                CHECK (provider IN ('google_drive', 'onedrive', 'nextcloud')),
            external_url text NOT NULL,
            title text NOT NULL,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
