use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE TABLE agent_action_policy_locks (project_id bigint PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE)")
        .statement().await?;
    tx.query(
        "CREATE TABLE agent_action_policies (
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            agent_account_id bigint NOT NULL CHECK (agent_account_id >= 0),
            action_kind varchar(24) NOT NULL CHECK (action_kind IN ('summary','comment','transition')),
            mode smallint NOT NULL CHECK (mode BETWEEN 0 AND 2),
            version bigint NOT NULL CHECK (version > 0),
            changed_by bigint NOT NULL,
            changed_at bigint NOT NULL,
            PRIMARY KEY (project_id, agent_account_id, action_kind)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_run_controls (
            run_id bigint PRIMARY KEY REFERENCES agent_runs(id),
            state varchar(24) NOT NULL CHECK (state IN ('waiting','paused','resume_queued','cancelled')),
            changed_by bigint NOT NULL,
            changed_at bigint NOT NULL
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_run_approvals (
            id bigserial PRIMARY KEY,
            run_id bigint NOT NULL REFERENCES agent_runs(id),
            project_id bigint NOT NULL,
            issue_id bigint NOT NULL,
            requesting_user_id bigint NOT NULL,
            sponsor_id bigint NOT NULL,
            operation_key varchar(96) NOT NULL,
            action_kind varchar(24) NOT NULL CHECK (action_kind IN ('summary','comment','transition')),
            payload_digest varchar(64) NOT NULL,
            issue_revision varchar(64) NOT NULL,
            evidence_ids jsonb NOT NULL DEFAULT '[]'::jsonb CHECK (jsonb_typeof(evidence_ids) = 'array'),
            project_policy_version bigint NOT NULL,
            agent_policy_version bigint NOT NULL,
            state varchar(24) NOT NULL CHECK (state IN
                ('pending','approved','rejected','changes_requested','expired','cancelled','stale')),
            version bigint NOT NULL DEFAULT 1 CHECK (version > 0),
            opened_at bigint NOT NULL,
            expires_at bigint NOT NULL CHECK (expires_at > opened_at),
            reviewer_id bigint,
            decided_at bigint,
            decision_reason varchar(500),
            UNIQUE (run_id, operation_key)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE UNIQUE INDEX agent_run_approval_one_pending ON agent_run_approvals (run_id) WHERE state = 'pending'",
    )
    .statement()
    .await?;
    tx.query("CREATE INDEX agent_run_approval_queue ON agent_run_approvals (project_id, state, id DESC)")
        .statement()
        .await?;
    // Deliberately not in the event/ledger table or serialized model.
    tx.query(
        "CREATE TABLE agent_run_approval_payloads (
            approval_id bigint PRIMARY KEY REFERENCES agent_run_approvals(id) ON DELETE CASCADE,
            payload jsonb NOT NULL
        )",
    )
    .statement()
    .await?;
    // Phase 3 will provide scoped claim, checkpoint, retry and settlement.
    tx.query(
        "CREATE TABLE agent_run_continuations (
            run_id bigint PRIMARY KEY REFERENCES agent_runs(id),
            approval_id bigint UNIQUE REFERENCES agent_run_approvals(id),
            available_at bigint NOT NULL,
            state varchar(24) NOT NULL CHECK (state IN ('blocked','cancelled'))
        )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE TABLE agent_summary_compensations (
            run_id bigint NOT NULL REFERENCES agent_runs(id),
            operation_key varchar(96) NOT NULL,
            preimage varchar(255) NOT NULL,
            post_revision varchar(64) NOT NULL,
            created_at bigint NOT NULL,
            restored_by bigint,
            restored_at bigint,
            PRIMARY KEY (run_id, operation_key)
        )",
    )
    .statement()
    .await?;
    Ok(())
}
