use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("project_templates", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name").length(120);
            table.string("slug").length(80);
            table.string("category").length(32).default("custom");
            table.text("description").nullable();
            table.string("icon").length(64).default("folder-kanban");
            table.string("color").length(24).default("#0C66E4");
            table.string("base_template").length(16).default("scrum");
            table.jsonb("blueprint_json").default("{}");
            table
                .foreign_id("created_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.unique(["organization_id", "slug"]);
        })
        .await?;

    tx.schema()
        .alter("projects", |table| {
            table.string("blueprint_key").length(64).nullable();
            table.string("access_level").length(16).default("open");
            table
                .jsonb("enabled_views")
                .default(r#"["board","backlog","issues","releases","components","reports"]"#);
        })
        .await?;

    tx.schema()
        .alter("users", |table| {
            table.string("ui_density").length(16).default("comfortable");
            table.jsonb("onboarding_state").default("{}");
        })
        .await
}
