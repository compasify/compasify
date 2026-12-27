use laravel::db::Transaction;

/// The saved states of interface designs. The newest one of a page is what it shows.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("page_interfaces", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.integer("version");
            table.string("name").nullable();
            table.boolean("is_kept").default(false);
            table.string("storage_disk");
            table.string("storage_path");
            table.string("thumbnail_path").nullable();
            table.big_integer("size_bytes");
            table
                .foreign_id("created_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamp("created_at").use_current();

            table.unique(["page_id", "version"]);
        })
        .await
}
