use laravel::db::Transaction;

/// The approval flow chosen for a part of the product. No row means the sender picks the reviewers.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE approval_flows (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            scope_type text NOT NULL,
            scope_id bigint NOT NULL,
            preset text NOT NULL,
            steps jsonb NOT NULL,
            updated_by_id bigint REFERENCES users(id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            UNIQUE (scope_type, scope_id)
        )",
        "CREATE INDEX idx_approval_flows_organization ON approval_flows (organization_id)",
        "ALTER TABLE approval_stages ADD COLUMN required_by_flow boolean NOT NULL DEFAULT false",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
