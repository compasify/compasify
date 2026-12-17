use laravel::db::Transaction;

/// Adds namespaced app KV storage, org capability/quota policies, Remote
/// Companion Apps (OAuth 3LO + HMAC webhooks + remote MCP), and unified tool
/// invocation observability tables.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE app_kv_entries (
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            app_id text NOT NULL,
            project_id bigint NOT NULL DEFAULT 0,
            key text NOT NULL,
            value_json jsonb NOT NULL,
            byte_size integer NOT NULL CHECK(byte_size >= 0 AND byte_size <= 65536),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            PRIMARY KEY (organization_id, app_id, project_id, key)
        )",
        "CREATE INDEX app_kv_entries_scope_idx ON app_kv_entries(organization_id, app_id, project_id)",
        "CREATE TABLE app_org_policies (
            organization_id bigint PRIMARY KEY REFERENCES organizations(id) ON DELETE CASCADE,
            blocked_capabilities jsonb NOT NULL DEFAULT '[]'::jsonb,
            max_calls_per_minute integer NOT NULL DEFAULT 120 CHECK(max_calls_per_minute BETWEEN 1 AND 10000),
            max_calls_per_day integer NOT NULL DEFAULT 50000 CHECK(max_calls_per_day BETWEEN 1 AND 1000000),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE remote_companion_apps (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            app_id text NOT NULL,
            display_name text NOT NULL,
            description text,
            base_url text NOT NULL,
            mcp_endpoint_url text,
            oauth_app_id bigint REFERENCES oauth_apps(id) ON DELETE SET NULL,
            webhook_secret_cipher text NOT NULL,
            status text NOT NULL DEFAULT 'draft'
                CHECK(status IN ('draft','pending_review','approved','disabled')),
            capabilities jsonb NOT NULL DEFAULT '[]'::jsonb,
            slots_json jsonb NOT NULL DEFAULT '[]'::jsonb,
            tools_json jsonb NOT NULL DEFAULT '[]'::jsonb,
            events_json jsonb NOT NULL DEFAULT '[]'::jsonb,
            automation_actions_json jsonb NOT NULL DEFAULT '[]'::jsonb,
            custom_field_types_json jsonb NOT NULL DEFAULT '[]'::jsonb,
            approved_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_by bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (organization_id, app_id)
        )",
        "CREATE INDEX remote_companion_apps_org_status_idx
            ON remote_companion_apps(organization_id, status)",
        "CREATE TABLE app_tool_invocations (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint,
            app_id text NOT NULL,
            tool_name text NOT NULL,
            runtime text NOT NULL CHECK(runtime IN ('wasm','native','remote_companion')),
            caller_source text NOT NULL CHECK(caller_source IN ('ui','automation','mcp','api')),
            actor_id bigint REFERENCES users(id) ON DELETE SET NULL,
            status text NOT NULL CHECK(status IN ('ok','denied','error','timeout','quota_exceeded')),
            elapsed_ms integer NOT NULL DEFAULT 0,
            error_code text,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX app_tool_invocations_org_app_idx
            ON app_tool_invocations(organization_id, app_id, created_at DESC)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
