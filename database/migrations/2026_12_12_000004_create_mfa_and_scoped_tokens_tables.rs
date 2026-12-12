use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.text("two_factor_secret").nullable();
            table.timestamp("two_factor_confirmed_at").nullable();
            table.jsonb("two_factor_recovery_codes").nullable();
        })
        .await?;

    tx.schema()
        .alter("organizations", |table| {
            table.boolean("require_two_factor").default(false);
        })
        .await?;

    tx.schema()
        .create("user_sessions", |table| {
            table.id();
            table.string("session_id").length(128).unique();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("ip_address").length(45).nullable();
            table.text("user_agent").nullable();
            table.timestamp("last_active_at").use_current();
            table.timestamp("revoked_at").nullable();
            table.timestamps();

            table.index(["user_id", "revoked_at"]);
        })
        .await?;

    tx.schema()
        .alter("personal_api_tokens", |table| {
            table.jsonb("project_ids").nullable();
        })
        .await
}
