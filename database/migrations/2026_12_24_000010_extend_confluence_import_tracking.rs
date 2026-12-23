use laravel::db::Transaction;

/// Lets a space import run in resumable steps, keeps restricted drafts private, and remembers
/// which page each Confluence page became so later imports and old links find it.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE confluence_import_batches
             ADD COLUMN IF NOT EXISTS total_pages integer,
             ADD COLUMN IF NOT EXISTS next_start bigint NOT NULL DEFAULT 0,
             ADD COLUMN IF NOT EXISTS pages_promoted integer NOT NULL DEFAULT 0,
             ADD COLUMN IF NOT EXISTS options_json jsonb NOT NULL DEFAULT '{}'::jsonb,
             ADD COLUMN IF NOT EXISTS report_json jsonb NOT NULL DEFAULT '{}'::jsonb,
             ADD COLUMN IF NOT EXISTS lease_until timestamptz,
             ADD COLUMN IF NOT EXISTS started_at timestamptz,
             ADD COLUMN IF NOT EXISTS finished_at timestamptz",
    )
    .statement()
    .await?;

    tx.query(
        "ALTER TABLE imported_doc_drafts
             ADD COLUMN IF NOT EXISTS attachments_json jsonb NOT NULL DEFAULT '[]'::jsonb,
             ADD COLUMN IF NOT EXISTS metadata_json jsonb NOT NULL DEFAULT '{}'::jsonb,
             ADD COLUMN IF NOT EXISTS is_restricted boolean NOT NULL DEFAULT FALSE,
             ADD COLUMN IF NOT EXISTS page_id bigint REFERENCES pages(id) ON DELETE SET NULL,
             ADD COLUMN IF NOT EXISTS promotion_status varchar(16) NOT NULL DEFAULT 'pending'",
    )
    .statement()
    .await?;

    tx.query(
        "DELETE FROM imported_doc_drafts older
         USING imported_doc_drafts newer
         WHERE older.batch_id = newer.batch_id
           AND older.external_page_id = newer.external_page_id
           AND older.id < newer.id",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE UNIQUE INDEX IF NOT EXISTS imported_doc_drafts_batch_external_unique
         ON imported_doc_drafts (batch_id, external_page_id)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE IF NOT EXISTS confluence_page_sources (
             id bigserial PRIMARY KEY,
             organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
             page_id bigint NOT NULL UNIQUE REFERENCES pages(id) ON DELETE CASCADE,
             confluence_instance_id bigint REFERENCES confluence_instances(id) ON DELETE SET NULL,
             space_key varchar(255) NOT NULL DEFAULT '',
             external_page_id varchar(64) NOT NULL,
             title varchar(500) NOT NULL,
             fingerprint varchar(64) NOT NULL DEFAULT '',
             imported_content_version integer NOT NULL DEFAULT 1,
             assets_json jsonb NOT NULL DEFAULT '[]'::jsonb,
             comments_json jsonb NOT NULL DEFAULT '{}'::jsonb,
             created_at timestamptz NOT NULL DEFAULT NOW(),
             updated_at timestamptz NOT NULL DEFAULT NOW()
         )",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX IF NOT EXISTS confluence_page_sources_external_index
         ON confluence_page_sources (external_page_id)",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE INDEX IF NOT EXISTS confluence_page_sources_title_index
         ON confluence_page_sources (lower(space_key), lower(title))",
    )
    .statement()
    .await?;

    // Pages imported before this table existed keep working with old links and re-imports.
    tx.query(
        "INSERT INTO confluence_page_sources
             (organization_id, page_id, confluence_instance_id, space_key, external_page_id, title)
         SELECT p.organization_id, p.id, d.confluence_instance_id, COALESCE(d.space_key, ''), p.external_id,
                COALESCE(d.title, p.title)
         FROM pages p
         LEFT JOIN LATERAL (
             SELECT b.confluence_instance_id, b.space_key, dr.title
             FROM imported_doc_drafts dr
             JOIN confluence_import_batches b ON b.id = dr.batch_id
             WHERE dr.organization_id = p.organization_id AND dr.external_page_id = p.external_id
             ORDER BY dr.id DESC
             LIMIT 1
         ) d ON TRUE
         WHERE p.external_source = 'confluence' AND p.external_id IS NOT NULL
           AND length(p.external_id) <= 64
         ON CONFLICT (page_id) DO NOTHING",
    )
    .statement()
    .await?;
    Ok(())
}
