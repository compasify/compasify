use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("page_import_batches", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("project_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("parent_page_id")
                .nullable()
                .references("pages")
                .null_on_delete();
            table.foreign_id("started_by").references("users");
            table.string("scope").length(16).default("workspace");
            table.string("source_format").length(24);
            table.string("conflict_strategy").length(24).default("create_copy");
            table.boolean("mirror_remote_images").default(false);
            table.string("status").length(24).default("pending");
            table.integer("total_pages").default(0);
            table.integer("processed_pages").default(0);
            table.integer("created_count").default(0);
            table.integer("updated_count").default(0);
            table.integer("skipped_count").default(0);
            table.integer("assets_count").default(0);
            table.string("staged_storage_disk").length(32).nullable();
            table.string("staged_storage_path").length(500).nullable();
            table.jsonb("preview_json").default("{}");
            table.jsonb("summary_json").default("{}");
            table.jsonb("warnings_json").default("[]");
            table.text("error_message").nullable();
            table.timestamp("started_at").nullable();
            table.timestamp("finished_at").nullable();
            table.timestamps();

            table.index(["organization_id", "created_at"]);
            table.index(["started_by", "status"]);
        })
        .await?;

    tx.schema()
        .create("page_redirects", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("source_page_id")
                .references("pages")
                .cascade_on_delete();
            table.big_integer("source_project_id").nullable();
            table
                .foreign_id("target_page_id")
                .references("pages")
                .cascade_on_delete();
            table.big_integer("target_project_id").nullable();
            table
                .foreign_id("created_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamp("created_at").use_current();
        })
        .await?;

    for statement in [
        "CREATE INDEX page_redirects_org_source_idx ON page_redirects (organization_id, source_page_id, created_at DESC)",
        "CREATE INDEX page_redirects_target_idx ON page_redirects (target_page_id)",
        "CREATE INDEX pages_moved_to_idx ON pages (moved_to_page_id) WHERE moved_to_page_id IS NOT NULL",
        "ALTER TABLE confluence_import_batches ALTER COLUMN confluence_instance_id DROP NOT NULL",
        "ALTER TABLE confluence_import_batches ADD COLUMN IF NOT EXISTS storage_disk VARCHAR(32) DEFAULT 'local'",
    ] {
        tx.query(statement).statement().await?;
    }

    Ok(())
}
