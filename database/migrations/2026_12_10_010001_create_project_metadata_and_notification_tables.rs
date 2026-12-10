use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("project_categories", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.timestamps();

            table.unique(["organization_id", "name"]);
        })
        .await?;

    tx.schema()
        .create("notification_schemes", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.boolean("is_default").default(false);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("notification_scheme_rules", |table| {
            table.id();
            table
                .foreign_id("notification_scheme_id")
                .constrained()
                .cascade_on_delete();
            table.string("event_type");
            table.string("recipient_type");
            table.big_integer("recipient_id").nullable();
            table.string("channel").default("both");
            table.timestamps();

            table.index(["notification_scheme_id", "event_type"]);
        })
        .await?;

    tx.schema()
        .alter("projects", |table| {
            table
                .foreign_id("category_id")
                .nullable()
                .references("project_categories")
                .null_on_delete();
            table
                .foreign_id("notification_scheme_id")
                .nullable()
                .references("notification_schemes")
                .null_on_delete();
        })
        .await?;

    tx.schema()
        .create("issue_types", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("slug");
            table.text("description").nullable();
            table.string("icon").default("check-square");
            table.string("color").default("#4BADE8");
            table.integer("hierarchy_level").default(1);
            table.boolean("is_subtask").default(false);
            table.boolean("is_system").default(false);
            table.timestamps();

            table.unique(["organization_id", "slug"]);
        })
        .await?;

    tx.schema()
        .create("statuses", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("slug");
            table.string("category").default("to_do");
            table.text("description").nullable();
            table.boolean("is_system").default(false);
            table.timestamps();

            table.unique(["organization_id", "slug"]);
        })
        .await?;

    tx.schema()
        .create("priorities", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("slug");
            table.integer("rank").default(0);
            table.string("color").default("#E56910");
            table.string("icon").default("equal");
            table.boolean("is_default").default(false);
            table.timestamps();

            table.unique(["organization_id", "slug"]);
        })
        .await?;

    tx.schema()
        .create("resolutions", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("slug");
            table.text("description").nullable();
            table.boolean("is_default").default(false);
            table.timestamps();

            table.unique(["organization_id", "slug"]);
        })
        .await
}
