use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE IF NOT EXISTS agent_signal_deliveries (
            id BIGINT PRIMARY KEY DEFAULT nextval('agent_deliveries_id_seq'),
            agent_subscription_id BIGINT NOT NULL REFERENCES agent_subscriptions(id) ON DELETE CASCADE,
            organization_id BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id BIGINT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            event_kind VARCHAR(32) NOT NULL,
            event_key VARCHAR(160) NOT NULL,
            issue_id BIGINT NULL REFERENCES issues(id) ON DELETE CASCADE,
            page_id BIGINT NULL REFERENCES pages(id) ON DELETE CASCADE,
            payload_json JSONB NOT NULL DEFAULT '{}'::jsonb,
            attempts INTEGER NOT NULL DEFAULT 0,
            attempt_cap INTEGER NOT NULL DEFAULT 5,
            available_at TIMESTAMPTZ NOT NULL,
            receipt_hash VARCHAR(64) NULL,
            acked_at TIMESTAMPTZ NULL,
            terminal_at BIGINT NULL,
            terminal_reason VARCHAR(64) NULL,
            created_at TIMESTAMPTZ NOT NULL,
            updated_at TIMESTAMPTZ NOT NULL,
            CONSTRAINT agent_signal_deliveries_sub_event_key_unique UNIQUE (agent_subscription_id, event_key)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX IF NOT EXISTS agent_signal_deliveries_ready_idx
         ON agent_signal_deliveries (agent_subscription_id, acked_at, terminal_at, available_at, id)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE IF NOT EXISTS agent_webhook_endpoints (
            id BIGSERIAL PRIMARY KEY,
            agent_account_id BIGINT NOT NULL UNIQUE REFERENCES agent_accounts(id) ON DELETE CASCADE,
            organization_id BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            project_id BIGINT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            url VARCHAR(1024) NOT NULL,
            secret_ciphertext TEXT NOT NULL,
            ssrf_allowlist JSONB NOT NULL DEFAULT '[]'::jsonb,
            enabled BOOLEAN NOT NULL DEFAULT TRUE,
            last_delivery_status INTEGER NULL,
            last_delivered_at TIMESTAMPTZ NULL,
            last_error TEXT NULL,
            created_at TIMESTAMPTZ NOT NULL,
            updated_at TIMESTAMPTZ NOT NULL
        )",
    )
    .statement()
    .await?;

    Ok(())
}
