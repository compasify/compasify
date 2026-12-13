use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let project_due = ["project_id", "due_date"];
    let assignee_due = ["assignee_id", "archived_at", "due_date"];
    if !tx.schema().has_index("issues", project_due).await? {
        tx.schema()
            .alter("issues", |table| {
                table.index(project_due);
            })
            .await?;
    }
    if !tx.schema().has_index("issues", assignee_due).await? {
        tx.schema()
            .alter("issues", |table| {
                table.index(assignee_due);
            })
            .await?;
    }

    tx.schema()
        .create("table_views", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("created_by").references("users");
            table.string("name").length(120);
            table.boolean("is_default").default(false);
            table.boolean("is_shared").default(true);
            table.jsonb("columns_config").default("[]");
            table.jsonb("formula_columns").default("[]");
            table.jsonb("rollup_columns").default("[]");
            table.string("group_by").length(64).nullable();
            table.jsonb("sort_config").default("[]");
            table.jsonb("conditional_rules").default("[]");
            table.jsonb("filters_config").default("{}");
            table.timestamps();

            table.index(["project_id", "is_default"]);
            table.index(["organization_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("goals", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_id")
                .nullable()
                .references("projects")
                .cascade_on_delete();
            table
                .foreign_id("parent_goal_id")
                .nullable()
                .references("goals")
                .null_on_delete();
            table.foreign_id("owner_id").references("users");
            table.string("title").length(255);
            table.text("description").nullable();
            table.string("timeframe").length(64).default("Q1 2027");
            table.string("level").length(32).default("project");
            table.string("status").length(32).default("on_track");
            table.double("target_value").default(100.0);
            table.double("current_value").default(0.0);
            table.double("progress_percent").default(0.0);
            table.boolean("auto_calculate").default(true);
            table.date("due_date").nullable();
            table.timestamps();

            table.index(["organization_id", "timeframe"]);
            table.index(["project_id"]);
            table.index(["parent_goal_id"]);
        })
        .await?;

    tx.schema()
        .create("key_results", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("goal_id").constrained().cascade_on_delete();
            table.foreign_id("owner_id").references("users");
            table.string("title").length(255);
            table.string("metric_type").length(24).default("percentage");
            table.double("start_value").default(0.0);
            table.double("target_value").default(100.0);
            table.double("current_value").default(0.0);
            table.double("weight").default(1.0);
            table.double("progress_percent").default(0.0);
            table.boolean("auto_calculate").default(true);
            table.integer("position").default(0);
            table.timestamps();

            table.index(["goal_id", "position"]);
        })
        .await?;

    tx.schema()
        .create("goal_links", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("goal_id").constrained().cascade_on_delete();
            table
                .foreign_id("key_result_id")
                .nullable()
                .references("key_results")
                .cascade_on_delete();
            table.string("entity_type").length(24);
            table.big_integer("entity_id");
            table.foreign_id("created_by").references("users");
            table.timestamp("created_at").use_current();

            table.index(["entity_type", "entity_id"]);
            table.index(["goal_id", "entity_type", "entity_id"]);
            table.index(["key_result_id"]);
        })
        .await?;

    tx.query(
        "CREATE UNIQUE INDEX goal_links_kr_unique \
         ON goal_links (goal_id, key_result_id, entity_type, entity_id) \
         WHERE key_result_id IS NOT NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE UNIQUE INDEX goal_links_direct_unique \
         ON goal_links (goal_id, entity_type, entity_id) \
         WHERE key_result_id IS NULL",
    )
    .statement()
    .await?;

    tx.schema()
        .create("project_forms", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("created_by").references("users");
            table
                .foreign_id("default_reporter_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.foreign_id("issue_type_id").constrained();
            table.string("title").length(255);
            table.text("description").nullable();
            table.string("slug").length(120);
            table.string("public_token").length(64).unique();
            table.jsonb("fields_config").default("[]");
            table.boolean("allow_attachments").default(true);
            table.boolean("internal_enabled").default(true);
            table.boolean("public_enabled").default(false);
            table.boolean("route_to_inbox").default(false);
            table.boolean("is_active").default(true);
            table.text("confirmation_message").nullable();
            table.timestamps();

            table.unique(["project_id", "slug"]);
            table.index(["organization_id", "project_id"]);
        })
        .await?;

    tx.schema()
        .create("form_submissions", |table| {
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
                .foreign_id("project_form_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("issue_id")
                .nullable()
                .references("issues")
                .null_on_delete();
            table
                .foreign_id("submitted_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("channel").length(16);
            table.string("submitter_name").length(160).nullable();
            table.string("submitter_email").length(255).nullable();
            table.string("routed_to").length(24).default("backlog");
            table.jsonb("payload").default("{}");
            table.integer("attachment_count").default(0);
            table.timestamp("created_at").use_current();

            table.index(["project_form_id", "created_at"]);
        })
        .await
}
