//! A binary is evidence of what this host can call, not a release approval.
//! Keep existing signed-package ledgers and their foreign keys intact.
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE app_native_builds (
            digest text PRIMARY KEY CHECK(digest ~ '^[0-9a-f]{64}$'),
            app text NOT NULL, publisher text NOT NULL, version text NOT NULL,
            manifest jsonb NOT NULL, panel_sha256 text, observed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            FOREIGN KEY(app,publisher) REFERENCES app_products(app,publisher),
            CHECK(manifest->>'id'=app AND manifest->>'version'=version),
            CHECK(panel_sha256 IS NULL OR panel_sha256 ~ '^[0-9a-f]{64}$')
        )",
        "CREATE INDEX app_native_by_app ON app_native_builds(app,observed_at)",
        "CREATE TRIGGER app_native_identity BEFORE UPDATE OR DELETE ON app_native_builds
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TABLE app_native_restore_checks (
            digest text PRIMARY KEY REFERENCES app_native_builds(digest), checked_by text NOT NULL DEFAULT current_user,
            checked_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            backup_sha256 text NOT NULL CHECK(backup_sha256 ~ '^[0-9a-f]{64}$'),
            restored_sha256 text NOT NULL CHECK(backup_sha256=restored_sha256)
        )",
        "ALTER TABLE app_wasm_migrations
            ADD COLUMN native_digest text REFERENCES app_native_builds(digest),
            ALTER COLUMN digest DROP NOT NULL,
            ADD CONSTRAINT app_migration_one_source CHECK(num_nonnulls(native_digest,digest)=1)",
        "CREATE TABLE app_bundled_inventory (
            digest text PRIMARY KEY CHECK(digest ~ '^[0-9a-f]{64}$'),
            app text NOT NULL, version text NOT NULL, public_key text NOT NULL CHECK(public_key ~ '^[0-9a-f]{64}$'),
            observed_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TRIGGER app_bundled_identity BEFORE UPDATE OR DELETE ON app_bundled_inventory
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
