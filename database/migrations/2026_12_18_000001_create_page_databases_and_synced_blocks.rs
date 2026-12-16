use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("page_databases", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("space_id")
                .references("page_spaces")
                .cascade_on_delete();
            table
                .foreign_id("source_page_id")
                .nullable()
                .references("pages")
                .null_on_delete();
            table.string("title").length(200);
            table.text("description").nullable();
            table.jsonb("columns_schema").default("[]");
            table.foreign_id("created_by_id").references("users");
            table
                .foreign_id("updated_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.index(["organization_id", "space_id"]);
            table.index(["source_page_id"]);
        })
        .await?;

    tx.schema()
        .create("page_database_views", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("database_id")
                .references("page_databases")
                .cascade_on_delete();
            table
                .foreign_id("page_id")
                .nullable()
                .references("pages")
                .cascade_on_delete();
            table.string("name").length(120).default("Default view");
            table.string("layout").length(16).default("table");
            table.string("group_by_column_id").length(64).nullable();
            table.jsonb("filters").default("[]");
            table.jsonb("sorts").default("[]");
            table.jsonb("visible_column_ids").default("[]");
            table.foreign_id("created_by_id").references("users");
            table.timestamps();

            table.index(["database_id"]);
            table.index(["page_id"]);
        })
        .await?;

    tx.schema()
        .create("page_database_rows", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("database_id")
                .references("page_databases")
                .cascade_on_delete();
            table.string("sort_order").length(64).default("0|hzzzzz:");
            table.jsonb("cells").default("{}");
            table
                .foreign_id("linked_page_id")
                .nullable()
                .references("pages")
                .null_on_delete();
            table.foreign_id("created_by_id").references("users");
            table
                .foreign_id("updated_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();
        })
        .await?;

    for statement in [
        "CREATE INDEX page_database_rows_order_idx ON page_database_rows (database_id, sort_order COLLATE \"C\", id)",
        "CREATE INDEX page_database_rows_linked_page_idx ON page_database_rows (linked_page_id) WHERE linked_page_id IS NOT NULL",
    ] {
        tx.query(statement).statement().await?;
    }

    tx.schema()
        .create("page_synced_blocks", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("sync_group_id").length(64).unique();
            table
                .foreign_id("source_page_id")
                .references("pages")
                .cascade_on_delete();
            table.jsonb("content_json").default("[]");
            table.integer("content_version").default(1);
            table.foreign_id("created_by_id").references("users");
            table
                .foreign_id("updated_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.index(["organization_id", "source_page_id"]);
        })
        .await?;

    tx.schema()
        .create("page_synced_block_refs", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").references("pages").cascade_on_delete();
            table.string("sync_group_id").length(64);
            table.timestamp("created_at").use_current();

            table.unique(["page_id", "sync_group_id"]);
            table.index(["sync_group_id"]);
        })
        .await?;

    Ok(())
}
