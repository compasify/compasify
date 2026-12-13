use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("agent_subscriptions", |table| {
            table.id();
            table.foreign_id("agent_account_id").constrained().cascade_on_delete();
            table.string("event_kind").length(32);
            table.timestamps();
            table.unique(["agent_account_id", "event_kind"]);
        })
        .await?;
    tx.schema()
        .create("agent_deliveries", |table| {
            table.id();
            table
                .foreign_id("agent_subscription_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("issue_activity_id")
                .references("issue_activities")
                .cascade_on_delete();
            table.foreign_id("issue_id").constrained().cascade_on_delete();
            table.integer("attempts");
            table.timestamp("available_at");
            table.string("receipt_hash").length(64).nullable();
            table.timestamp("acked_at").nullable();
            table.timestamps();
            table.unique(["agent_subscription_id", "issue_activity_id"]);
            table.index(["agent_subscription_id", "acked_at", "available_at", "id"]);
            table.index(["issue_id"]);
        })
        .await?;
    Ok(())
}
