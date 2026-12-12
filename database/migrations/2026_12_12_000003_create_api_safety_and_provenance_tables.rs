use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("audit_logs", |table| {
            table.string("actor_type").length(24).default("human");
            table.string("correlation_id").length(128).nullable();
            table.index(["organization_id", "actor_type"]);
            table.index(["organization_id", "correlation_id"]);
        })
        .await?;

    tx.schema()
        .alter("automation_rule_runs", |table| {
            table.string("actor_type").length(24).default("human");
            table.string("correlation_id").length(128).nullable();
            table.index(["automation_rule_id", "correlation_id"]);
        })
        .await?;

    tx.schema()
        .create("api_idempotency_keys", |table| {
            table.id();
            table.string("actor_scope").length(128);
            table.string("idempotency_key").length(128);
            table.string("method").length(16);
            table.string("path").length(512);
            table.string("request_hash").length(64);
            table.string("state").length(24).default("in_progress");
            table.integer("status_code").nullable();
            table.string("response_content_type").length(128).nullable();
            table.text("response_body").nullable();
            table.timestamp("expires_at");
            table.timestamps();

            table.unique(["actor_scope", "idempotency_key", "method", "path"]);
            table.index(["expires_at"]);
        })
        .await
}
