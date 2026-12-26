use laravel::db::Transaction;

/// The workbook of a spreadsheet page. It is kept apart from the page, as it can be far larger than its other properties.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("page_spreadsheets", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.jsonb("workbook");
            table.integer("version").default(1);
            table
                .foreign_id("updated_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.unique(["page_id"]);
        })
        .await
}
