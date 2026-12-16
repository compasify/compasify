use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS approval_status VARCHAR(24) NOT NULL DEFAULT 'draft'",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS edited_after_approval BOOLEAN NOT NULL DEFAULT FALSE",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS verified_at TIMESTAMPTZ NULL",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS verified_by_id BIGINT NULL REFERENCES users(id) ON DELETE SET NULL",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS verified_until TIMESTAMPTZ NULL",
        "ALTER TABLE pages ADD COLUMN IF NOT EXISTS verification_status VARCHAR(24) NOT NULL DEFAULT 'unverified'",
        "CREATE INDEX IF NOT EXISTS pages_verification_expiry_idx ON pages (verification_status, verified_until) WHERE verification_status = 'verified' AND deleted_at IS NULL",
    ] {
        tx.query(statement).statement().await?;
    }

    tx.schema()
        .create("page_approvals", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.string("status").length(24).default("draft");
            table.foreign_id("requested_by_id").references("users");
            table.timestamp("due_at").nullable();
            table.integer("content_version_at_request");
            table.integer("content_version_at_decision").nullable();
            table.boolean("edited_after_approval").default(false);
            table.text("note").nullable();
            table.timestamp("decided_at").nullable();
            table.timestamps();

            table.index(["organization_id", "status"]);
        })
        .await?;

    tx.query("CREATE INDEX page_approvals_page_created_idx ON page_approvals (page_id, created_at DESC)")
        .statement()
        .await?;

    tx.schema()
        .create("page_approval_reviewers", |table| {
            table.id();
            table
                .foreign_id("page_approval_id")
                .references("page_approvals")
                .cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("decision").length(24).default("pending");
            table.text("comment").nullable();
            table.timestamp("decided_at").nullable();
            table.timestamps();

            table.unique(["page_approval_id", "user_id"]);
        })
        .await?;

    for statement in [
        "ALTER TABLE page_templates ADD COLUMN IF NOT EXISTS space_id BIGINT NULL REFERENCES page_spaces(id) ON DELETE CASCADE",
        "ALTER TABLE page_templates ADD COLUMN IF NOT EXISTS project_id BIGINT NULL REFERENCES projects(id) ON DELETE CASCADE",
        "ALTER TABLE page_templates ADD COLUMN IF NOT EXISTS variables_schema JSONB NOT NULL DEFAULT '[]'::jsonb",
        "CREATE INDEX IF NOT EXISTS page_templates_scope_idx ON page_templates (organization_id, space_id, project_id)",
    ] {
        tx.query(statement).statement().await?;
    }

    tx.schema()
        .create("page_view_events", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("space_id")
                .nullable()
                .references("page_spaces")
                .null_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.string("viewer_key").length(64);
            table
                .foreign_id("user_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("source").length(16).default("web");
            table.timestamp("viewed_at").use_current();

            table.index(["page_id", "viewer_key", "viewed_at"]);
        })
        .await?;

    tx.query(
        "CREATE INDEX page_view_events_org_space_viewed_idx ON page_view_events (organization_id, space_id, viewed_at DESC)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("page_analytics_daily", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("space_id")
                .nullable()
                .references("page_spaces")
                .null_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.date("day");
            table.integer("view_count").default(0);
            table.integer("unique_viewers").default(0);

            table.unique(["page_id", "day"]);
        })
        .await?;

    tx.query(
        "CREATE INDEX page_analytics_daily_org_space_day_idx ON page_analytics_daily (organization_id, space_id, day DESC)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("search_zero_results", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("space_id")
                .nullable()
                .references("page_spaces")
                .null_on_delete();
            table
                .foreign_id("user_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.string("query_text").length(255);
            table.string("normalized_query").length(255);
            table.timestamp("created_at").use_current();
        })
        .await?;

    tx.query(
        "CREATE INDEX search_zero_results_org_query_idx ON search_zero_results (organization_id, normalized_query, created_at DESC)",
    )
    .statement()
    .await?;

    tx.schema()
        .create("space_retention_policies", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("space_id")
                .unique()
                .references("page_spaces")
                .cascade_on_delete();
            table.boolean("is_enabled").default(false);
            table.integer("trash_retention_days").nullable();
            table.integer("draft_retention_days").nullable();
            table.integer("archive_stale_days").nullable();
            table
                .foreign_id("updated_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();
        })
        .await?;

    Ok(())
}
