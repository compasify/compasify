use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("saved_filters", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("owner_id")
                .references("users")
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.text("jql");
            table.jsonb("columns").default("[]");
            table.string("share_scope").length(32).default("private");
            table.big_integer("share_target_id").nullable();
            table.timestamps();

            table.index(["organization_id", "owner_id"]);
        })
        .await?;

    tx.schema()
        .create("filter_favorites", |table| {
            table
                .foreign_id("saved_filter_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("user_id")
                .constrained()
                .cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.primary(["saved_filter_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("filter_subscriptions", |table| {
            table.id();
            table
                .foreign_id("saved_filter_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("created_by")
                .references("users")
                .cascade_on_delete();
            table.string("frequency").length(32).default("daily");
            table.string("cron_expr").nullable();
            table.string("recipient_type").length(32).default("self");
            table.jsonb("recipient_ids").default("[]");
            table.boolean("email_when_empty").default(false);
            table.timestamp("last_run_at").nullable();
            table.timestamp("next_run_at").nullable();
            table.boolean("is_active").default(true);
            table.timestamps();

            table.index(["is_active", "next_run_at"]);
        })
        .await
}
