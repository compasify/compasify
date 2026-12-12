use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("issue_templates", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("project_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("issue_type_id")
                .nullable()
                .references("issue_types")
                .null_on_delete();
            table.string("name").length(160);
            table.string("description").length(500).nullable();
            table.string("summary_prefix").length(120).nullable();
            table.jsonb("description_json").nullable();
            table.text("description_html").nullable();
            table
                .foreign_id("default_priority_id")
                .nullable()
                .references("priorities")
                .null_on_delete();
            table.jsonb("default_labels").default("[]");
            table.boolean("is_default").default(false);
            table
                .foreign_id("created_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.index(["organization_id", "project_id"]);
            table.index(["project_id", "issue_type_id"]);
        })
        .await?;

    tx.schema()
        .create("issue_checklist_items", |table| {
            table.id();
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table.string("title").length(500);
            table.boolean("is_completed").default(false);
            table.integer("position").default(0);
            table
                .foreign_id("assignee_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table
                .foreign_id("converted_issue_id")
                .nullable()
                .references("issues")
                .null_on_delete();
            table
                .foreign_id("created_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();

            table.index(["issue_id", "position"]);
        })
        .await?;

    tx.schema()
        .create("notification_preferences", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.boolean("channel_in_app").default(true);
            table.string("email_mode").length(16).default("instant");
            table.integer("digest_hour_utc").default(9);
            table.timestamps();

            table.unique(["user_id", "organization_id"]);
        })
        .await?;

    tx.schema()
        .create("notification_mutes", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("issue_id").constrained().cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.unique(["user_id", "issue_id"]);
            table.index(["user_id", "organization_id"]);
        })
        .await?;

    tx.schema()
        .alter("issues", |table| {
            table.timestamp("deleted_at").nullable();
            table
                .foreign_id("deleted_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.index(["project_id", "deleted_at"]);
        })
        .await?;

    tx.schema()
        .alter("pages", |table| {
            table
                .foreign_id("deleted_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.index(["organization_id", "deleted_at"]);
        })
        .await?;

    tx.schema()
        .alter("attachments", |table| {
            table.timestamp("deleted_at").nullable();
            table
                .foreign_id("deleted_by")
                .nullable()
                .references("users")
                .null_on_delete();
            table.index(["issue_id", "deleted_at"]);
        })
        .await?;

    tx.schema()
        .alter("system_settings", |table| {
            table.string("storage_driver").length(16).default("local");
            table.string("s3_endpoint").length(500).nullable();
            table.string("s3_bucket").length(255).nullable();
            table.string("s3_region").length(64).default("us-east-1");
            table.string("s3_access_key_id").length(255).nullable();
            table.text("s3_secret_access_key_encrypted").nullable();
            table.boolean("s3_use_path_style").default(false);
            table.string("s3_public_url").length(500).nullable();
            table.big_integer("max_upload_file_bytes").default(16_777_216);
            table.big_integer("default_org_storage_quota_bytes").default(1_073_741_824);
        })
        .await
}
