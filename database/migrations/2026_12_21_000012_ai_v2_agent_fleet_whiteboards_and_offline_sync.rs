use laravel::db::Transaction;

/// Adds Workspace Semantic AI Index, Project AI Token Budgets & Autofill,
/// Live Agent Sessions, Bidirectional External MCP Server Registry,
/// Markdown-Defined Safe Agentic Workflows, Visual Whiteboards, and
/// PWA Offline-First Idempotency Sync Receipts.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE workspace_semantic_indices (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint REFERENCES projects(id) ON DELETE CASCADE,
            entity_type text NOT NULL
                CHECK (entity_type IN ('issue', 'comment', 'project_memory', 'idea', 'crm_deal', 'page')),
            entity_id bigint NOT NULL,
            title text NOT NULL,
            content_text text NOT NULL,
            embedding_vector jsonb NOT NULL DEFAULT '[]'::jsonb,
            provider text NOT NULL DEFAULT 'local',
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (organization_id, entity_type, entity_id)
        )",
        "CREATE INDEX idx_semantic_index_org_type ON workspace_semantic_indices (organization_id, entity_type)",
        "CREATE TABLE project_ai_budgets (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL UNIQUE REFERENCES projects(id) ON DELETE CASCADE,
            monthly_token_limit bigint NOT NULL DEFAULT 500000,
            tokens_used bigint NOT NULL DEFAULT 0,
            max_requests_per_hour integer NOT NULL DEFAULT 100,
            requests_this_hour integer NOT NULL DEFAULT 0,
            provider text NOT NULL DEFAULT 'ollama',
            model_name text NOT NULL DEFAULT 'llama3.2',
            is_enabled boolean NOT NULL DEFAULT true,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE ai_autofill_results (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            field_key text NOT NULL,
            prompt_template text NOT NULL,
            generated_value text NOT NULL,
            tokens_used integer NOT NULL DEFAULT 0,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE agent_sessions (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            issue_id bigint NOT NULL REFERENCES issues(id) ON DELETE CASCADE,
            agent_user_id bigint REFERENCES users(id) ON DELETE SET NULL,
            status text NOT NULL DEFAULT 'thinking'
                CHECK (status IN ('thinking', 'reading_docs', 'running_tools', 'waiting_approval', 'paused', 'completed', 'rolled_back')),
            current_step text,
            steps_log jsonb NOT NULL DEFAULT '[]'::jsonb,
            tokens_used bigint NOT NULL DEFAULT 0,
            started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            completed_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_agent_sessions_issue ON agent_sessions (issue_id, id DESC)",
        "CREATE TABLE external_mcp_servers (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            name text NOT NULL,
            endpoint_url text NOT NULL,
            auth_mode text NOT NULL DEFAULT 'none'
                CHECK (auth_mode IN ('none', 'bearer', 'header')),
            allowed_tools jsonb NOT NULL DEFAULT '[]'::jsonb,
            require_approval boolean NOT NULL DEFAULT true,
            is_enabled boolean NOT NULL DEFAULT true,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE agentic_markdown_workflows (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            name text NOT NULL,
            page_id bigint REFERENCES pages(id) ON DELETE SET NULL,
            markdown_spec text NOT NULL,
            read_only_default boolean NOT NULL DEFAULT true,
            require_approval_for_writes boolean NOT NULL DEFAULT true,
            is_active boolean NOT NULL DEFAULT true,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE whiteboards (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            title text NOT NULL,
            elements_json jsonb NOT NULL DEFAULT '[]'::jsonb,
            viewport_json jsonb NOT NULL DEFAULT '{}'::jsonb,
            version integer NOT NULL DEFAULT 1,
            created_by bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            updated_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE INDEX idx_whiteboards_project ON whiteboards (project_id, id DESC)",
        "CREATE TABLE offline_sync_receipts (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            idempotency_key text NOT NULL,
            operation_kind text NOT NULL,
            response_json jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            UNIQUE (user_id, idempotency_key)
        )",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
