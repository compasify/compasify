use laravel::db::Transaction;

/// What design pages show, earlier states of them, and the look an organization shares between its designs.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("page_designs", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.jsonb("document");
            table.integer("version").default(1);
            table
                .foreign_id("updated_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.unique(["page_id"]);
        })
        .await?;
    tx.schema()
        .create("page_design_versions", |table| {
            table.id();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.jsonb("document");
            table.integer("version");
            table.string("name").nullable();
            table
                .foreign_id("created_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamp("created_at").use_current();

            table.index(["page_id", "id"]);
        })
        .await?;
    tx.schema()
        .create("design_brands", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.jsonb("kit");
            table.timestamps();

            table.unique(["organization_id"]);
        })
        .await?;
    tx.schema()
        .create("design_brand_files", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("kind");
            table.string("name");
            table.integer("weight").default(400);
            table.boolean("italic").default(false);
            table.string("storage_disk");
            table.string("storage_path");
            table.string("mime_type");
            table.big_integer("size_bytes");
            table
                .foreign_id("uploaded_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamp("created_at").use_current();

            table.index(["organization_id"]);
        })
        .await
}
