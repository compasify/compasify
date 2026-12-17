use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("issue_web_links", |table| {
            table.id();
            table.foreign_id("issue_id").constrained().cascade_on_delete();
            table.text("url");
            table.string("title");
            table.foreign_id("created_by").references("users");
            table.timestamp("created_at").use_current();

            table.index(["issue_id"]);
        })
        .await?;
    Ok(())
}
