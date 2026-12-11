use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("pages", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("owned_by_id").references("users");
            table.foreign_id("parent_id").nullable().references("pages").null_on_delete();
            table.string("sort_order").length(128).default("0|hzzzzz:");
            table.string("title").length(500).default("Untitled");
            table.string("slug").length(160);
            table.string("icon_emoji").length(64).nullable();
            table.jsonb("logo_props").default("{}");
            table.string("cover_color").length(32).nullable();
            table.string("access").length(16).default("public");
            table.boolean("is_locked").default(false);
            table.boolean("is_global").default(false);
            table.string("scope").length(16).default("project");
            table.jsonb("view_props").default(r#"{"full_width":false}"#);
            table
                .jsonb("content_json")
                .default(r#"{"type":"doc","content":[{"type":"paragraph"}]}"#);
            table.text("content_html").default("<p></p>");
            table.text("content_stripped").nullable();
            table.integer("content_version").default(1);
            table.big_integer("moved_to_page_id").nullable();
            table.big_integer("moved_to_project_id").nullable();
            table.string("external_id").length(64).nullable();
            table.string("external_source").length(32).nullable();
            table.timestamp("archived_at").nullable();
            table.foreign_id("created_by_id").references("users");
            table.foreign_id("updated_by_id").nullable().references("users").null_on_delete();
            table.timestamps();
            table.soft_deletes();
        })
        .await?;

    tx.schema()
        .create("project_pages", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("project_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.timestamps();

            table.unique(["project_id", "page_id"]);
            table.index(["organization_id", "project_id"]);
            table.index(["page_id"]);
        })
        .await?;

    tx.schema()
        .create("page_versions", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.integer("version_number");
            table.string("title").length(500);
            table.jsonb("content_json");
            table.text("content_html");
            table.text("content_stripped").nullable();
            table.string("snapshot_reason").length(32).default("auto");
            table.foreign_id("created_by_id").references("users");
            table.timestamp("created_at").use_current();

            table.unique(["page_id", "version_number"]);
            table.index(["page_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("page_logs", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.string("entity_type").length(32);
            table.string("entity_identifier").length(64).nullable();
            table.big_integer("entity_id").nullable();
            table.foreign_id("target_issue_id").nullable().references("issues").cascade_on_delete();
            table.foreign_id("target_page_id").nullable().references("pages").cascade_on_delete();
            table.foreign_id("created_by_id").nullable().references("users").null_on_delete();
            table.timestamp("created_at").use_current();

            table.index(["page_id", "entity_type"]);
            table.index(["target_issue_id"]);
            table.index(["target_page_id"]);
            table.index(["organization_id", "entity_type", "entity_id"]);
        })
        .await?;

    tx.schema()
        .create("page_labels", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.string("name").length(80);
            table.string("color").length(24).default("#0C66E4");
            table.timestamps();

            table.unique(["organization_id", "name"]);
        })
        .await?;

    tx.schema()
        .create("page_label_assignments", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.foreign_id("page_label_id").constrained().cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.unique(["page_id", "page_label_id"]);
        })
        .await?;

    tx.schema()
        .create("page_favorites", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.timestamp("created_at").use_current();

            table.unique(["page_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .create("page_shares", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.string("subject_type").length(24);
            table.big_integer("subject_id");
            table.string("role").length(16).default("viewer");
            table.foreign_id("created_by_id").references("users");
            table.timestamps();

            table.unique(["page_id", "subject_type", "subject_id"]);
            table.index(["subject_type", "subject_id"]);
        })
        .await?;

    tx.schema()
        .create("page_comments", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.foreign_id("author_id").references("users");
            table
                .foreign_id("parent_comment_id")
                .nullable()
                .references("page_comments")
                .cascade_on_delete();
            table.string("anchor_id").length(64).nullable();
            table.text("anchor_quote").nullable();
            table.jsonb("body_json");
            table.text("body_text");
            table.timestamp("resolved_at").nullable();
            table.foreign_id("resolved_by_id").nullable().references("users").null_on_delete();
            table.timestamp("edited_at").nullable();
            table.timestamps();

            table.index(["page_id", "anchor_id", "created_at"]);
            table.index(["parent_comment_id"]);
        })
        .await?;

    tx.schema()
        .create("page_comment_reactions", |table| {
            table.id();
            table.foreign_id("page_comment_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("emoji").length(32);
            table.timestamp("created_at").use_current();

            table.unique(["page_comment_id", "user_id", "emoji"]);
        })
        .await?;

    tx.schema()
        .create("page_assets", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.foreign_id("uploader_id").references("users");
            table.string("filename").length(255);
            table.string("storage_disk").length(32).default("local");
            table.string("storage_path").length(500);
            table.string("mime_type").length(120);
            table.big_integer("size_bytes");
            table.string("kind").length(16);
            table.timestamp("created_at").use_current();

            table.index(["page_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("page_templates", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table.string("slug").length(100);
            table.string("name").length(160);
            table.string("description").length(500).nullable();
            table.string("category").length(64).default("custom");
            table.string("icon_emoji").length(64).nullable();
            table.string("cover_color").length(32).nullable();
            table.jsonb("content_json");
            table.boolean("is_system").default(false);
            table.foreign_id("created_by_id").nullable().references("users").null_on_delete();
            table.timestamps();
        })
        .await?;

    tx.query("CREATE EXTENSION IF NOT EXISTS pg_trgm")
        .statement()
        .await?;

    tx.query(
        "ALTER TABLE pages
         ADD COLUMN search_tsv tsvector GENERATED ALWAYS AS (
             setweight(to_tsvector('english', coalesce(title, '')), 'A') ||
             setweight(to_tsvector('english', coalesce(content_stripped, '')), 'B')
         ) STORED",
    )
    .statement()
    .await?;

    for statement in [
        "CREATE INDEX pages_search_tsv_gin_idx ON pages USING GIN (search_tsv)",
        "CREATE INDEX pages_title_trgm_idx ON pages USING GIN (title gin_trgm_ops)",
        "CREATE INDEX pages_stripped_trgm_idx ON pages USING GIN ((coalesce(content_stripped, '')) gin_trgm_ops)",
        "CREATE INDEX pages_org_scope_parent_rank_idx ON pages (organization_id, scope, parent_id, sort_order) WHERE deleted_at IS NULL",
        "CREATE INDEX pages_org_external_idx ON pages (organization_id, external_source, external_id) WHERE external_id IS NOT NULL",
        "CREATE UNIQUE INDEX page_templates_org_slug_unique ON page_templates ((coalesce(organization_id, 0)), slug)",
    ] {
        tx.query(statement).statement().await?;
    }

    Ok(())
}
