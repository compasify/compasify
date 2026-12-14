use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Historical ledger identifiers intentionally survive removal of the source entities.
    // An epoch is only stamped by an authorized, explicitly human assignment after migration.
    tx.query(
        "CREATE TABLE agent_run_assignment_epochs (
            activity_id bigint PRIMARY KEY,
            issue_id bigint NOT NULL,
            assigned_user_id bigint NOT NULL,
            actor_user_id bigint NOT NULL,
            created_at bigint NOT NULL
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_runs (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL,
            project_id bigint NOT NULL,
            agent_account_id bigint NOT NULL,
            credential_id bigint NOT NULL,
            issue_id bigint NOT NULL,
            assignment_activity_id bigint NOT NULL,
            delivery_id bigint,
            delivery_attempt integer,
            CHECK ((delivery_id IS NULL) = (delivery_attempt IS NULL)),
            CHECK (delivery_attempt IS NULL OR delivery_attempt > 0),
            lease_id bigint NOT NULL UNIQUE,
            root_run_id bigint REFERENCES agent_runs(id),
            parent_run_id bigint REFERENCES agent_runs(id),
            hop integer NOT NULL DEFAULT 0 CHECK (hop BETWEEN 0 AND 8),
            handoffs integer NOT NULL DEFAULT 0 CHECK (handoffs BETWEEN 0 AND 8),
            trigger_kind varchar(24) NOT NULL CHECK (trigger_kind IN ('assignment', 'handoff')),
            state varchar(24) NOT NULL CHECK (state IN ('running', 'stopped')),
            version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
            started_at bigint NOT NULL,
            ended_at bigint,
            CHECK ((state = 'running') = (ended_at IS NULL)),
            CHECK ((parent_run_id IS NULL) = (hop = 0)),
            CHECK (parent_run_id IS NULL OR root_run_id IS NOT NULL)
        )",
    )
    .statement()
    .await?;
    tx.query("CREATE INDEX agent_runs_project_started ON agent_runs (project_id, started_at DESC, id DESC)")
        .statement()
        .await?;
    tx.query("CREATE UNIQUE INDEX agent_runs_one_running_issue ON agent_runs (issue_id) WHERE state = 'running'")
        .statement()
        .await?;
    tx.query("CREATE INDEX agent_runs_root ON agent_runs (root_run_id, id)")
        .statement()
        .await?;
    tx.query("CREATE UNIQUE INDEX agent_runs_epoch_root ON agent_runs (assignment_activity_id) WHERE root_run_id IS NULL AND trigger_kind = 'assignment'")
        .statement()
        .await?;
    tx.query(
        "CREATE TABLE agent_run_events (
            run_id bigint NOT NULL REFERENCES agent_runs(id),
            sequence bigint NOT NULL CHECK (sequence > 0),
            event_kind varchar(32) NOT NULL CHECK (event_kind IN
                ('trigger', 'state', 'tool_result', 'doc_read', 'memory_read', 'artifact', 'usage')),
            reason_code varchar(32),
            reference_id bigint,
            duration_ms bigint CHECK (duration_ms >= 0),
            estimated_cost_micros bigint CHECK (estimated_cost_micros >= 0),
            estimate_source varchar(32),
            created_at bigint NOT NULL,
            PRIMARY KEY (run_id, sequence),
            CHECK ((estimated_cost_micros IS NULL) = (estimate_source IS NULL))
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_run_effect_origins (
            correlation_id varchar(80) PRIMARY KEY,
            run_id bigint NOT NULL REFERENCES agent_runs(id)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_run_delivery_lineage (
            delivery_id bigint PRIMARY KEY,
            activity_id bigint NOT NULL,
            root_run_id bigint NOT NULL REFERENCES agent_runs(id),
            parent_run_id bigint NOT NULL REFERENCES agent_runs(id),
            hop integer NOT NULL CHECK (hop BETWEEN 1 AND 8),
            UNIQUE (root_run_id, activity_id)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_run_blocked_handoffs (
            root_run_id bigint NOT NULL REFERENCES agent_runs(id),
            activity_id bigint NOT NULL,
            PRIMARY KEY (root_run_id, activity_id)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_run_commands (
            run_id bigint NOT NULL REFERENCES agent_runs(id),
            operation_key varchar(96) NOT NULL,
            payload_digest varchar(64) NOT NULL,
            action_kind varchar(24) NOT NULL CHECK (action_kind IN ('summary', 'comment', 'transition')),
            outcome varchar(24) NOT NULL CHECK (outcome IN ('execution_disabled', 'applied')),
            created_at bigint NOT NULL,
            PRIMARY KEY (run_id, operation_key)
        )",
    )
    .statement()
    .await?;
    Ok(())
}
