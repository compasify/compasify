use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("dashboards", |table| {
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
            table.string("layout").length(32).default("2_col");
            table.string("share_scope").length(32).default("private");
            table.big_integer("share_target_id").nullable();
            table.boolean("is_favorite").default(false);
            table.timestamps();

            table.index(["organization_id", "owner_id"]);
        })
        .await?;

    tx.schema()
        .create("dashboard_gadgets", |table| {
            table.id();
            table
                .foreign_id("dashboard_id")
                .constrained()
                .cascade_on_delete();
            table.integer("column_index").default(0);
            table.integer("position").default(0);
            table.string("gadget_type").length(48);
            table.string("title");
            table.jsonb("config").default("{}");
            table.timestamps();

            table.index(["dashboard_id", "column_index", "position"]);
        })
        .await
}
