use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE agent_deliveries
         ADD COLUMN attempt_cap integer NOT NULL DEFAULT 5 CHECK (attempt_cap > 0),
         ADD COLUMN attempt_base integer NOT NULL DEFAULT 0 CHECK (attempt_base >= 0),
         ADD COLUMN terminal_at bigint,
         ADD COLUMN terminal_reason varchar(32) CHECK
             (terminal_reason IN ('attempts_exhausted','last_retry','checkpoint_closed')),
         ADD COLUMN redrive_generation smallint NOT NULL DEFAULT 0 CHECK (redrive_generation BETWEEN 0 AND 1),
         ADD COLUMN parked_run_id bigint,
         ADD CONSTRAINT agent_delivery_terminal_pair CHECK ((terminal_at IS NULL) = (terminal_reason IS NULL))",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX agent_deliveries_due_budget ON agent_deliveries (available_at,id)
         WHERE acked_at IS NULL AND terminal_at IS NULL AND parked_run_id IS NULL",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX agent_deliveries_terminal_retention ON agent_deliveries (terminal_at,id)
         WHERE terminal_at IS NOT NULL",
    )
    .statement()
    .await?;
    // This audit survives deletion of the queue, issue, subscription and account.
    tx.query(
        "CREATE TABLE agent_delivery_terminal_audit (
            delivery_id bigint NOT NULL, generation smallint NOT NULL,
            organization_id bigint NOT NULL, project_id bigint NOT NULL, issue_id bigint NOT NULL,
            queue_attempts integer NOT NULL, kind varchar(32) NOT NULL, recorded_at bigint NOT NULL,
            PRIMARY KEY (delivery_id,generation)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_delivery_redrive_audit (
            delivery_id bigint PRIMARY KEY, project_id bigint NOT NULL, actor_id bigint NOT NULL,
            reason varchar(500) NOT NULL, recorded_at bigint NOT NULL
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_logical_delivery_runs (
        delivery_id bigint PRIMARY KEY,
        run_id bigint UNIQUE NOT NULL REFERENCES agent_runs(id)
    )",
    )
    .statement()
    .await?;
    tx.query(
        "INSERT INTO agent_logical_delivery_runs (delivery_id,run_id)
        SELECT DISTINCT ON (delivery_id) delivery_id,id FROM agent_runs WHERE delivery_id IS NOT NULL
        ORDER BY delivery_id,id ON CONFLICT DO NOTHING",
    )
    .statement()
    .await?;
    tx.query(
        "ALTER TABLE agent_run_continuations
         ADD COLUMN claims integer NOT NULL DEFAULT 0 CHECK (claims BETWEEN 0 AND 5),
         ADD COLUMN lease_expires_at bigint,
         ADD COLUMN claim_lease_id bigint,
         ADD COLUMN receipt_digest varchar(64),
         DROP CONSTRAINT agent_run_continuations_state_check,
         ADD CONSTRAINT agent_run_continuations_state_check
            CHECK (state IN ('blocked','ready','claimed','consumed','cancelled'))",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_budget_windows (
            project_id bigint NOT NULL, account_id bigint NOT NULL, window_start bigint NOT NULL,
            charged bigint NOT NULL DEFAULT 0 CHECK (charged >= 0),
            PRIMARY KEY (project_id,account_id,window_start)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_budget_reservations (
            project_id bigint NOT NULL, account_id bigint NOT NULL, operation_key varchar(96) NOT NULL,
            window_start bigint NOT NULL, upper_bound bigint NOT NULL CHECK (upper_bound > 0),
            actual bigint, outcome varchar(16), is_probe boolean NOT NULL, started_at bigint NOT NULL,
            settled_at bigint, PRIMARY KEY (project_id,account_id,operation_key),
            CHECK (actual IS NULL OR actual >= 0),
            CHECK (outcome IS NULL OR outcome IN ('success','failed','unknown'))
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_circuits (
            project_id bigint NOT NULL, account_id bigint NOT NULL,
            failures integer NOT NULL DEFAULT 0 CHECK (failures >= 0),
            failure_started_at bigint, open_until bigint, probe_until bigint,
            probe_key varchar(96), PRIMARY KEY (project_id,account_id)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_circuit_audit (
            id bigserial PRIMARY KEY, project_id bigint NOT NULL, account_id bigint NOT NULL,
            transition varchar(32) NOT NULL, recorded_at bigint NOT NULL
        )",
    )
    .statement()
    .await?;
    Ok(())
}
