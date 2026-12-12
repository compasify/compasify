use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("projects", |table| {
            table.string("background").length(64).nullable();
            table.jsonb("view_config").default("{}");
        })
        .await?;

    tx.schema()
        .alter("issues", |table| {
            table.timestamp("archived_at").nullable();
            table
                .foreign_id("archived_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.index(["project_id", "archived_at"]);
        })
        .await?;

    tx.schema()
        .create("project_teams", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("team_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("created_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.unique(["project_id", "team_id"]);
            table.index(["organization_id", "project_id"]);
        })
        .await?;

    tx.schema()
        .create("project_favorites", |table| {
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("user_id")
                .constrained()
                .cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.primary(["project_id", "user_id"]);
            table.index(["user_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("project_feedback", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("user_id")
                .constrained()
                .cascade_on_delete();
            table.string("category").length(32).default("improvement");
            table.integer("rating").nullable();
            table.text("message");
            table.string("page_url").length(500).nullable();
            table.timestamps();

            table.index(["project_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("project_shortcuts", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table.string("name").length(120);
            table.string("url").length(1000);
            table.string("description").length(255).nullable();
            table.string("icon").length(48).default("link");
            table.integer("position").default(0);
            table
                .foreign_id("created_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.index(["project_id", "position"]);
        })
        .await
}
