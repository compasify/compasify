use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE agent_deliveries DROP CONSTRAINT agent_deliveries_terminal_reason_check,
        ADD CONSTRAINT agent_deliveries_terminal_reason_check CHECK
        (terminal_reason IN ('attempts_exhausted','last_retry','checkpoint_closed','runner_unknown','runner_stopped'))",
    )
    .statement()
    .await?;
    tx.query(
        "ALTER TABLE agent_budget_reservations DROP CONSTRAINT agent_budget_reservations_outcome_check,
        ADD CONSTRAINT agent_budget_reservations_outcome_check CHECK
        (outcome IS NULL OR outcome IN ('success','failed','unknown','aborted'))",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_runner_bindings (
            subscription_id bigint PRIMARY KEY REFERENCES agent_subscriptions(id) ON DELETE CASCADE,
            organization_id bigint NOT NULL,
            project_id bigint NOT NULL,
            account_id bigint NOT NULL,
            provider varchar(16) NOT NULL CHECK (provider IN ('ollama','vllm','openai')),
            model varchar(128) NOT NULL,
            secret_ciphertext text,
            enabled boolean NOT NULL DEFAULT false,
            version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
            CHECK (secret_ciphertext IS NULL OR provider = 'openai')
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_runner_steps (
            delivery_id bigint PRIMARY KEY,
            subscription_id bigint NOT NULL,
            project_id bigint NOT NULL,
            account_id bigint NOT NULL,
            credential_id bigint NOT NULL,
            work_lease_id bigint NOT NULL,
            delivery_attempt integer NOT NULL,
            settings_project_generation bigint NOT NULL,
            settings_sponsor_generation bigint NOT NULL,
            binding_version bigint NOT NULL,
            issue_revision varchar(64) NOT NULL,
            phase varchar(24) NOT NULL CHECK (phase IN ('reserved','suggested','no_action','failed','unknown','stopped')),
            started_at bigint NOT NULL,
            finished_at bigint,
            reported_tokens bigint
        )",
    ).statement().await?;
    tx.query(
        "CREATE TABLE agent_runner_suggestions (
            delivery_id bigint PRIMARY KEY REFERENCES agent_runner_steps(delivery_id),
            payload jsonb NOT NULL,
            admission_mode smallint NOT NULL CHECK (admission_mode BETWEEN 0 AND 2)
        )",
    )
    .statement()
    .await?;
    Ok(())
}
