use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "DO $$
         BEGIN
             BEGIN
                 CREATE EXTENSION IF NOT EXISTS unaccent;
             EXCEPTION
                 WHEN insufficient_privilege OR undefined_file OR feature_not_supported THEN
                     NULL;
             END;

             IF NOT EXISTS (SELECT 1 FROM pg_ts_config WHERE cfgname = 'compasify_search') THEN
                 CREATE TEXT SEARCH CONFIGURATION compasify_search (COPY = pg_catalog.simple);
                 IF EXISTS (SELECT 1 FROM pg_ts_dict WHERE dictname = 'unaccent') THEN
                     ALTER TEXT SEARCH CONFIGURATION compasify_search
                         ALTER MAPPING FOR hword, hword_part, word
                         WITH unaccent, simple;
                 END IF;
             END IF;
         END $$",
    )
    .statement()
    .await?;

    for statement in [
        "DROP INDEX IF EXISTS pages_search_tsv_gin_idx",
        "ALTER TABLE pages DROP COLUMN IF EXISTS search_tsv",
        "ALTER TABLE pages ADD COLUMN search_tsv tsvector GENERATED ALWAYS AS (
             setweight(to_tsvector('compasify_search', coalesce(title, '')), 'A') ||
             setweight(to_tsvector('compasify_search', coalesce(content_stripped, '')), 'B')
         ) STORED",
        "CREATE INDEX pages_search_tsv_gin_idx ON pages USING GIN (search_tsv)",
        "ALTER TABLE page_comments ADD COLUMN IF NOT EXISTS search_tsv tsvector GENERATED ALWAYS AS (
             setweight(to_tsvector('compasify_search', coalesce(body_text, '')), 'C')
         ) STORED",
        "CREATE INDEX IF NOT EXISTS page_comments_search_tsv_gin_idx ON page_comments USING GIN (search_tsv)",
    ] {
        tx.query(statement).statement().await?;
    }

    tx.schema()
        .create("page_asset_search_texts", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table
                .foreign_id("page_asset_id")
                .unique()
                .constrained()
                .cascade_on_delete();
            table.text("extracted_text").default("");
            table.string("extraction_status").length(24).default("pending");
            table.text("error_message").nullable();
            table.timestamp("extracted_at").nullable();
            table.timestamps();

            table.index(["page_id"]);
            table.index(["organization_id", "extraction_status"]);
        })
        .await?;

    for statement in [
        "ALTER TABLE page_asset_search_texts ADD COLUMN search_tsv tsvector GENERATED ALWAYS AS (
             setweight(to_tsvector('compasify_search', coalesce(extracted_text, '')), 'C')
         ) STORED",
        "CREATE INDEX page_asset_search_texts_tsv_gin_idx ON page_asset_search_texts USING GIN (search_tsv)",
    ] {
        tx.query(statement).statement().await?;
    }

    Ok(())
}
