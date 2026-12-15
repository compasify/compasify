use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("page_watchers", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.boolean("include_subpages").default(false);
            table.timestamp("created_at").use_current();

            table.unique(["page_id", "user_id"]);
            table.index(["organization_id", "user_id"]);
            table.index(["page_id"]);
        })
        .await?;

    tx.schema()
        .create("page_mutes", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.unique(["page_id", "user_id"]);
            table.index(["user_id", "organization_id"]);
        })
        .await?;

    tx.schema()
        .create("page_notification_cooldowns", |table| {
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.timestamp("last_updated_notified_at");

            table.primary(["page_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("page_inline_tasks", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.string("task_key").length(64);
            table.text("body_text");
            table.boolean("checked").default(false);
            table
                .foreign_id("assignee_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("due_date").length(16).nullable();
            table.integer("position").default(0);
            table.timestamps();

            table.unique(["page_id", "task_key"]);
            table.index(["organization_id", "assignee_id", "checked"]);
            table.index(["page_id", "position"]);
        })
        .await?;

    Ok(())
}
