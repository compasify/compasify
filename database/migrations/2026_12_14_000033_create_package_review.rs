use laravel::db::Transaction;

/// The private review inbox is not the catalog. No INSERT here makes an app
/// installable. Signing identities outlive any one uploader or reviewer.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "CREATE TABLE app_package_store (
            singleton boolean PRIMARY KEY DEFAULT true CHECK(singleton), id uuid NOT NULL DEFAULT gen_random_uuid()
        )",
        "INSERT INTO app_package_store DEFAULT VALUES",
        "CREATE TRIGGER app_store_immutable BEFORE UPDATE OR DELETE ON app_package_store
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TABLE app_publishers (
            publisher text PRIMARY KEY, verified_by bigint NOT NULL, verified_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE TABLE app_signers (
            public_key text PRIMARY KEY CHECK(public_key ~ '^[0-9a-f]{64}$'),
            publisher text NOT NULL REFERENCES app_publishers(publisher),
            verified_by bigint NOT NULL, verified_at timestamptz NOT NULL DEFAULT now(),
            revoked boolean NOT NULL DEFAULT false, UNIQUE(publisher,public_key)
        )",
        "CREATE TABLE app_packages (
            id bigserial PRIMARY KEY, app text NOT NULL, version text NOT NULL, publisher text NOT NULL,
            public_key text NOT NULL, manifest jsonb NOT NULL, digest text UNIQUE NOT NULL CHECK(digest ~ '^[0-9a-f]{64}$'),
            channel text NOT NULL CHECK(channel='private'), policy text NOT NULL, scanner text NOT NULL,
            state text NOT NULL CHECK(state IN ('pending','scanned','approved','rejected','revoked')),
            reason text NOT NULL, uploader bigint NOT NULL, reviewer bigint, requested_by bigint, disk text NOT NULL CHECK(disk IN ('local','s3')),
            storage_key text NOT NULL UNIQUE, updated_at timestamptz NOT NULL DEFAULT now(),
            UNIQUE(app,version), FOREIGN KEY(publisher,public_key) REFERENCES app_signers(publisher,public_key),
            CHECK (state <> 'approved' OR reviewer IS NOT NULL)
        )",
        "CREATE TABLE app_package_audit (
            id bigserial PRIMARY KEY, actor bigint NOT NULL, source text NOT NULL, host text NOT NULL,
            action text NOT NULL, outcome text NOT NULL, app text, version text, digest text, publisher text,
            public_key text, channel text NOT NULL, policy text NOT NULL, scanner text NOT NULL,
            reason text NOT NULL, created_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TRIGGER app_package_audit_immutable BEFORE UPDATE OR DELETE ON app_package_audit
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TRIGGER app_publisher_immutable BEFORE UPDATE OR DELETE ON app_publishers
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TRIGGER app_signer_identity BEFORE UPDATE OF publisher,public_key,verified_by,verified_at OR DELETE ON app_signers
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TRIGGER app_package_identity BEFORE UPDATE OF app,version,publisher,public_key,manifest,digest,channel,uploader,disk,storage_key OR DELETE ON app_packages
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE INDEX app_package_status ON app_packages(state,updated_at)",
    ]{
        tx.query(statement).statement().await?;
    }
    Ok(())
}
