use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("issues", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("issue_type_id").constrained();
            table.foreign_id("status_id").constrained();
            table.foreign_id("priority_id").constrained();
            table
                .foreign_id("resolution_id")
                .nullable()
                .references("resolutions")
                .null_on_delete();
            table.string("key").length(32);
            table.big_integer("issue_number");
            table.string("summary").length(500);
            table.jsonb("description_json").nullable();
            table.text("description_text").nullable();
            table.integer("description_version").default(1);
            table
                .foreign_id("assignee_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table
                .foreign_id("team_id")
                .nullable()
                .references("teams")
                .null_on_delete();
            table.foreign_id("reporter_id").references("users");
            table
                .foreign_id("parent_id")
                .nullable()
                .references("issues")
                .null_on_delete();
            table
                .foreign_id("epic_id")
                .nullable()
                .references("issues")
                .null_on_delete();
            table.string("rank").length(128).default("0|hzzzzz:");
            table.double("story_points").nullable();
            table.integer("original_estimate_minutes").nullable();
            table.integer("remaining_estimate_minutes").nullable();
            table.integer("time_spent_minutes").default(0);
            table.date("start_date").nullable();
            table.date("due_date").nullable();
            table.timestamp("resolved_at").nullable();
            table.jsonb("custom_fields").default("{}");
            table.timestamps();

            table.unique(["organization_id", "key"]);
            table.unique(["project_id", "issue_number"]);
            table.index(["project_id", "status_id", "rank"]);
            table.index(["organization_id", "assignee_id"]);
            table.index(["epic_id"]);
            table.index(["parent_id"]);
            table.index(["organization_id", "updated_at"]);
            table.index(["organization_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("issue_key_redirects", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("old_key").length(32);
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.unique(["organization_id", "old_key"]);
        })
        .await?;

    tx.schema()
        .create("labels", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("color").nullable();

            table.unique(["organization_id", "name"]);
        })
        .await?;

    tx.schema()
        .create("issue_labels", |table| {
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("label_id")
                .constrained()
                .cascade_on_delete();

            table.primary(["issue_id", "label_id"]);
        })
        .await?;

    tx.schema()
        .create("components", |table| {
            table.id();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table
                .foreign_id("lead_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("default_assignee_type").default("project_default");
            table.timestamps();

            table.unique(["project_id", "name"]);
        })
        .await?;

    tx.schema()
        .create("issue_components", |table| {
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("component_id")
                .constrained()
                .cascade_on_delete();

            table.primary(["issue_id", "component_id"]);
        })
        .await?;

    tx.schema()
        .create("versions", |table| {
            table.id();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.string("status").default("unreleased");
            table.date("start_date").nullable();
            table.date("release_date").nullable();
            table.timestamp("released_at").nullable();
            table.timestamps();

            table.unique(["project_id", "name"]);
        })
        .await?;

    tx.schema()
        .create("issue_fix_versions", |table| {
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("version_id")
                .constrained()
                .cascade_on_delete();

            table.primary(["issue_id", "version_id"]);
        })
        .await?;

    tx.schema()
        .create("issue_affects_versions", |table| {
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("version_id")
                .constrained()
                .cascade_on_delete();

            table.primary(["issue_id", "version_id"]);
        })
        .await
}
