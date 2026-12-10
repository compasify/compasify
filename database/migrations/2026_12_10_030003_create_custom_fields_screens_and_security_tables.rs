use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("custom_fields", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.string("field_key");
            table.string("field_type").length(32);
            table.text("description").nullable();
            table.jsonb("options").default("[]");
            table.timestamps();

            table.unique(["organization_id", "field_key"]);
        })
        .await?;

    tx.schema()
        .create("custom_field_contexts", |table| {
            table.id();
            table
                .foreign_id("custom_field_id")
                .constrained()
                .cascade_on_delete();
            table.jsonb("project_ids").nullable();
            table.jsonb("issue_type_ids").nullable();
            table.jsonb("default_value").nullable();
            table.boolean("is_required").default(false);
            table.timestamps();

            table.index(["custom_field_id"]);
        })
        .await?;

    tx.schema()
        .create("issue_custom_field_values", |table| {
            table.id();
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("custom_field_id")
                .constrained()
                .cascade_on_delete();
            table.jsonb("value_json").nullable();
            table.text("value_text").nullable();
            table.double("value_number").nullable();
            table.timestamp("value_date").nullable();
            table.timestamps();

            table.unique(["issue_id", "custom_field_id"]);
            table.index(["custom_field_id", "value_number"]);
            table.index(["custom_field_id", "value_date"]);
        })
        .await?;

    tx.schema()
        .create("field_screens", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.jsonb("fields_config").default("[]");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("field_screen_schemes", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table
                .foreign_id("create_screen_id")
                .nullable()
                .references("field_screens")
                .null_on_delete();
            table
                .foreign_id("edit_screen_id")
                .nullable()
                .references("field_screens")
                .null_on_delete();
            table
                .foreign_id("view_screen_id")
                .nullable()
                .references("field_screens")
                .null_on_delete();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("issue_security_schemes", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("issue_security_levels", |table| {
            table.id();
            table
                .foreign_id("issue_security_scheme_id")
                .constrained()
                .cascade_on_delete();
            table.string("name");
            table.text("description").nullable();
            table.boolean("is_default").default(false);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("issue_security_level_members", |table| {
            table.id();
            table
                .foreign_id("issue_security_level_id")
                .constrained()
                .cascade_on_delete();
            table.string("member_type").length(32);
            table.big_integer("member_id").nullable();
            table.timestamps();

            table.index(["issue_security_level_id"]);
        })
        .await?;

    tx.schema()
        .alter("projects", |table| {
            table
                .foreign_id("field_screen_scheme_id")
                .nullable()
                .references("field_screen_schemes")
                .null_on_delete();
            table
                .foreign_id("issue_security_scheme_id")
                .nullable()
                .references("issue_security_schemes")
                .null_on_delete();
        })
        .await?;

    tx.schema()
        .alter("issues", |table| {
            table
                .foreign_id("security_level_id")
                .nullable()
                .references("issue_security_levels")
                .null_on_delete();

            table.index(["project_id", "security_level_id"]);
        })
        .await?;

    tx.schema()
        .alter("workflow_transitions", |table| {
            table
                .foreign_id("field_screen_id")
                .nullable()
                .references("field_screens")
                .null_on_delete();
        })
        .await
}
