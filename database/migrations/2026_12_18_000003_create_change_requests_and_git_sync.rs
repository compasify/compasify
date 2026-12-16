use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("page_change_requests", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("space_id")
                .references("page_spaces")
                .cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.string("title").length(240);
            table.text("description").nullable();
            table.string("status").length(24).default("open");
            table.integer("base_content_version");
            table.jsonb("base_content_json");
            table.string("draft_title").length(500);
            table.jsonb("draft_content_json");
            table.integer("draft_version").default(1);
            table.foreign_id("author_id").references("users");
            table
                .foreign_id("reviewer_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table
                .foreign_id("merged_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table
                .foreign_id("merged_version_id")
                .nullable()
                .references("page_versions")
                .null_on_delete();
            table.timestamp("approved_at").nullable();
            table.timestamp("merged_at").nullable();
            table.timestamp("closed_at").nullable();
            table.timestamps();

            table.index(["organization_id", "space_id", "status"]);
        })
        .await?;

    for statement in [
        "ALTER TABLE page_change_requests ADD COLUMN IF NOT EXISTS draft_content_crdt BYTEA NULL",
        "CREATE INDEX IF NOT EXISTS page_change_requests_page_status_created_idx ON page_change_requests (page_id, status, created_at DESC)",
    ] {
        tx.query(statement).statement().await?;
    }

    tx.schema()
        .create("page_change_request_comments", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("change_request_id")
                .references("page_change_requests")
                .cascade_on_delete();
            table.foreign_id("author_id").references("users");
            table.text("body");
            table.timestamps();
        })
        .await?;

    tx.query(
        "CREATE INDEX IF NOT EXISTS page_change_request_comments_cr_created_idx ON page_change_request_comments (change_request_id, created_at ASC)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("space_git_sync_configs", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("space_id")
                .unique()
                .references("page_spaces")
                .cascade_on_delete();
            table.string("provider").length(16);
            table.string("repo_url").length(500);
            table.string("branch").length(120).default("main");
            table.string("docs_root").length(200).default("docs");
            table.boolean("is_enabled").default(false);
            table.boolean("auto_push").default(true);
            table.boolean("auto_pull").default(true);
            table.text("access_token_ciphertext").nullable();
            table.text("webhook_secret_ciphertext").nullable();
            table.jsonb("ssrf_allowlist").default("[]");
            table.string("last_synced_commit_sha").length(64).nullable();
            table.string("last_sync_status").length(24).nullable();
            table.text("last_sync_error").nullable();
            table.timestamp("last_synced_at").nullable();
            table.foreign_id("created_by_id").references("users");
            table
                .foreign_id("updated_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("space_git_sync_runs", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("config_id")
                .references("space_git_sync_configs")
                .cascade_on_delete();
            table
                .foreign_id("space_id")
                .references("page_spaces")
                .cascade_on_delete();
            table.string("direction").length(16);
            table.string("status").length(24);
            table.string("commit_sha").length(64).nullable();
            table.integer("pages_created").default(0);
            table.integer("pages_updated").default(0);
            table.integer("assets_imported").default(0);
            table.jsonb("warnings").default("[]");
            table.text("error_message").nullable();
            table
                .foreign_id("triggered_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamp("created_at").use_current();
        })
        .await?;

    tx.query(
        "CREATE INDEX IF NOT EXISTS space_git_sync_runs_config_created_idx ON space_git_sync_runs (config_id, created_at DESC)",
    )
    .statement()
    .await?;

    Ok(())
}
