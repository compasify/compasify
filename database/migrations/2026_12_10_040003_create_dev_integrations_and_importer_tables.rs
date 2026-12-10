use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("dev_integrations", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("provider").length(32);
            table.string("name");
            table.text("webhook_secret");
            table.text("api_token").nullable();
            table.string("repo_filter").nullable();
            table.boolean("smart_transitions_enabled").default(true);
            table.boolean("is_active").default(true);
            table.timestamps();

            table.index(["organization_id", "provider", "is_active"]);
        })
        .await?;

    tx.schema()
        .create("issue_dev_links", |table| {
            table.id();
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("dev_integration_id")
                .constrained()
                .cascade_on_delete();
            table.string("kind").length(32);
            table.string("external_id");
            table.string("title").length(500);
            table.string("url").length(1000);
            table.string("repo_name");
            table.string("branch_name").nullable();
            table.string("status").length(48);
            table.string("author_name").nullable();
            table.jsonb("metadata").default("{}");
            table.timestamp("occurred_at");
            table.timestamps();

            table.unique(["dev_integration_id", "kind", "external_id"]);
            table.index(["issue_id", "kind"]);
        })
        .await?;

    tx.schema()
        .create("import_jobs", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("started_by").references("users");
            table.string("source_type").length(32);
            table.string("status").length(32);
            table.integer("progress_percent").default(0);
            table.string("file_path");
            table.jsonb("mapping_config").default("{}");
            table.jsonb("summary").default("{}");
            table.jsonb("error_log").default("[]");
            table.timestamp("started_at").nullable();
            table.timestamp("finished_at").nullable();
            table.timestamps();

            table.index(["organization_id", "created_at"]);
        })
        .await
}
