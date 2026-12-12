use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("portfolio_plans", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("owner_id").references("users").cascade_on_delete();
            table.string("name").length(120);
            table.boolean("shared").default(false);
            table.jsonb("project_ids");
            table.jsonb("filters").default("{}");
            table.timestamps();
            table.index(["organization_id", "owner_id"]);
        })
        .await?;

    tx.schema()
        .create("schedule_baselines", |table| {
            table.id();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table.integer("slot");
            table.jsonb("dates");
            table.timestamps();
            table.unique(["project_id", "slot"]);
        })
        .await?;

    tx.schema()
        .create("capacity_rates", |table| {
            table.id();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table.string("resource").length(32);
            table.date("effective_from");
            table.integer("minutes");
            table.integer("points");
            table.integer("hourly_cents").nullable();
            table.timestamps();
            table.unique(["project_id", "resource", "effective_from"]);
        })
        .await?;
    Ok(())
}
