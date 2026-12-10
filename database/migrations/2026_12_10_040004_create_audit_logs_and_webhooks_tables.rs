use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audit_logs", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("actor_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("category").length(64);
            table.string("action").length(96);
            table.string("target_type").length(64).nullable();
            table.big_integer("target_id").nullable();
            table.string("summary").length(500);
            table.jsonb("diff").default("{}");
            table.string("ip_address").length(45).nullable();
            table.timestamp("created_at");

            table.index(["organization_id", "created_at"]);
            table.index(["organization_id", "category"]);
        })
        .await?;

    tx.schema()
        .create("webhooks", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("url").length(1000);
            table.text("secret");
            table.jsonb("events").default("[]");
            table.boolean("is_active").default(true);
            table.foreign_id("created_by").references("users");
            table.timestamps();

            table.index(["organization_id", "is_active"]);
        })
        .await?;

    tx.schema()
        .create("webhook_deliveries", |table| {
            table.id();
            table
                .foreign_id("webhook_id")
                .constrained()
                .cascade_on_delete();
            table.string("event_name").length(96);
            table.jsonb("payload").default("{}");
            table.integer("response_status").nullable();
            table.text("response_body").nullable();
            table.integer("attempt").default(1);
            table.timestamp("delivered_at");
            table.text("error_message").nullable();

            table.index(["webhook_id", "delivered_at"]);
        })
        .await
}
