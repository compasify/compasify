use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("comments", |table| {
            table.id();
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("author_id").references("users");
            table.jsonb("body_json");
            table.text("body_text");
            table.timestamp("edited_at").nullable();
            table.timestamps();

            table.index(["issue_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("comment_reactions", |table| {
            table.id();
            table
                .foreign_id("comment_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("user_id")
                .constrained()
                .cascade_on_delete();
            table.string("emoji").length(32);
            table.timestamp("created_at").use_current();

            table.unique(["comment_id", "user_id", "emoji"]);
        })
        .await?;

    tx.schema()
        .create("issue_watchers", |table| {
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("user_id")
                .constrained()
                .cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.primary(["issue_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("issue_votes", |table| {
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("user_id")
                .constrained()
                .cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.primary(["issue_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("issue_activities", |table| {
            table.id();
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("actor_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("action");
            table.string("field_name").nullable();
            table.jsonb("old_value").nullable();
            table.jsonb("new_value").nullable();
            table.text("old_display").nullable();
            table.text("new_display").nullable();
            table.timestamp("created_at").use_current();

            table.index(["issue_id", "created_at"]);
            table.index(["issue_id", "field_name", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("attachments", |table| {
            table.id();
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("uploader_id").references("users");
            table.string("filename");
            table.string("storage_disk").default("local");
            table.string("storage_path");
            table.string("mime_type");
            table.big_integer("size_bytes");
            table.timestamp("created_at").use_current();

            table.index(["issue_id"]);
        })
        .await?;

    tx.schema()
        .create("issue_links", |table| {
            table.id();
            table
                .foreign_id("source_issue_id")
                .references("issues")
                .cascade_on_delete();
            table
                .foreign_id("target_issue_id")
                .references("issues")
                .cascade_on_delete();
            table.string("link_type");
            table.foreign_id("created_by").references("users");
            table.timestamp("created_at").use_current();

            table.unique(["source_issue_id", "target_issue_id", "link_type"]);
        })
        .await?;

    tx.schema()
        .create("worklogs", |table| {
            table.id();
            table
                .foreign_id("issue_id")
                .constrained()
                .cascade_on_delete();
            table.foreign_id("author_id").references("users");
            table.integer("time_spent_minutes");
            table.timestamp("started_at");
            table.text("description").nullable();
            table.timestamps();

            table.index(["issue_id", "started_at"]);
        })
        .await?;

    tx.schema()
        .create("notifications", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("user_id")
                .constrained()
                .cascade_on_delete();
            table
                .foreign_id("issue_id")
                .nullable()
                .references("issues")
                .null_on_delete();
            table
                .foreign_id("actor_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("event_type");
            table.string("title");
            table.text("body");
            table.string("url");
            table.timestamp("read_at").nullable();
            table.timestamp("created_at").use_current();

            table.index(["user_id", "read_at", "created_at"]);
        })
        .await
}
