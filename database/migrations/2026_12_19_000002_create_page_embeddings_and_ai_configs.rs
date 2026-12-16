use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "DO $$
         BEGIN
             BEGIN
                 CREATE EXTENSION IF NOT EXISTS vector;
             EXCEPTION
                 WHEN insufficient_privilege OR undefined_file OR feature_not_supported THEN
                     NULL;
             END;
         END $$",
    )
    .statement()
    .await?;

    tx.schema()
        .create("page_embeddings", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.integer("chunk_index");
            table.string("heading_anchor").length(255).nullable();
            table.text("heading_path").default("");
            table.text("chunk_text");
            table.string("content_hash").length(64);
            table.integer("embedding_dim").default(0);
            table.string("model_name").length(128).nullable();
            table.timestamps();

            table.unique(["page_id", "chunk_index"]);
            table.index(["organization_id", "page_id"]);
            table.index(["page_id"]);
        })
        .await?;

    for statement in [
        "ALTER TABLE page_embeddings ADD COLUMN IF NOT EXISTS embedding DOUBLE PRECISION[] NULL",
        "CREATE INDEX IF NOT EXISTS page_embeddings_org_dim_idx ON page_embeddings (organization_id, embedding_dim)",
        "DO $$
         BEGIN
             IF EXISTS (SELECT 1 FROM pg_type WHERE typname = 'vector') THEN
                 ALTER TABLE page_embeddings ADD COLUMN IF NOT EXISTS embedding_vec vector;
             END IF;
         END $$",
        "DO $$
         BEGIN
             IF EXISTS (SELECT 1 FROM pg_opclass WHERE opcname = 'gin_trgm_ops') THEN
                 CREATE INDEX IF NOT EXISTS page_embeddings_chunk_text_trgm_idx
                     ON page_embeddings USING GIN (chunk_text gin_trgm_ops);
             END IF;
         EXCEPTION
             WHEN insufficient_privilege OR undefined_object OR feature_not_supported THEN
                 NULL;
         END $$",
    ] {
        tx.query(statement).statement().await?;
    }

    tx.schema()
        .create("ai_provider_configs", |table| {
            table.id();
            table
                .foreign_id("organization_id")
                .nullable()
                .constrained()
                .cascade_on_delete();
            table.string("scope").length(16);
            table.boolean("enabled").default(false);
            table.string("provider").length(32);
            table.string("base_url").length(500).nullable();
            table.string("chat_model").length(128).nullable();
            table.string("embedding_model").length(128).nullable();
            table.text("api_key_ciphertext").nullable();
            table.boolean("allow_local_endpoint").default(false);
            table.jsonb("ssrf_allowlist").default("[]");
            table
                .foreign_id("updated_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();
        })
        .await?;

    for statement in [
        "CREATE UNIQUE INDEX IF NOT EXISTS ai_provider_configs_system_scope_uidx
         ON ai_provider_configs (scope)
         WHERE scope = 'system'",
        "CREATE UNIQUE INDEX IF NOT EXISTS ai_provider_configs_org_uidx
         ON ai_provider_configs (organization_id)
         WHERE scope = 'organization' AND organization_id IS NOT NULL",
    ] {
        tx.query(statement).statement().await?;
    }

    Ok(())
}
