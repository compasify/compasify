//! Host metadata only. No runtime roles or app tables are created on install.
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE app_wasm_schemas (
            publisher text NOT NULL, app text NOT NULL, physical text NOT NULL UNIQUE
                CHECK(physical ~ '^app_[0-9a-f]{40}$'),
            version integer NOT NULL DEFAULT 0 CHECK(version BETWEEN 0 AND 2),
            dropped boolean NOT NULL DEFAULT false,
            PRIMARY KEY(publisher,app), FOREIGN KEY(app,publisher) REFERENCES app_products(app,publisher)
        )",
        "CREATE TRIGGER app_schema_identity BEFORE UPDATE OF publisher,app,physical OR DELETE ON app_wasm_schemas
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TABLE app_wasm_migrations (
            physical text NOT NULL REFERENCES app_wasm_schemas(physical),
            version integer NOT NULL, checksum text NOT NULL CHECK(checksum ~ '^[0-9a-f]{64}$'),
            digest text NOT NULL REFERENCES app_packages(digest), actor bigint NOT NULL,
            applied_at timestamptz NOT NULL DEFAULT clock_timestamp(), PRIMARY KEY(physical,version)
        )",
        "CREATE TRIGGER app_migration_immutable BEFORE UPDATE OR DELETE ON app_wasm_migrations
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TABLE app_wasm_restore_checks (
            digest text PRIMARY KEY REFERENCES app_packages(digest), checked_by text NOT NULL DEFAULT current_user,
            checked_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            backup_sha256 text NOT NULL CHECK(backup_sha256 ~ '^[0-9a-f]{64}$'),
            restored_sha256 text NOT NULL CHECK(backup_sha256=restored_sha256)
        )",
        "CREATE TABLE app_wasm_receipts (
            region bigint NOT NULL REFERENCES app_regions(id), installation bigint NOT NULL REFERENCES app_executions(installation),
            generation bigint NOT NULL, actor bigint NOT NULL, scope bigint NOT NULL, issue bigint NOT NULL,
            operation text NOT NULL, request text NOT NULL, result jsonb NOT NULL,
            PRIMARY KEY(region,installation,generation,actor,scope,issue,operation),
            CHECK(octet_length(result::text) <= 131072)
        )",
        "CREATE TABLE app_wasm_frames (
            nonce_hash text PRIMARY KEY, installation bigint NOT NULL REFERENCES app_bindings(installation) ON DELETE CASCADE,
            generation bigint NOT NULL, org bigint NOT NULL, scope bigint NOT NULL,
            actor bigint NOT NULL, issue bigint NOT NULL, digest text NOT NULL, expires_at timestamptz NOT NULL
        )",
        "CREATE INDEX app_wasm_frames_expiry ON app_wasm_frames(expires_at)",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
