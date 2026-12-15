//! Unsigned builds are never package, release, grant or rollout rows.
//! The only cross-reference is to the explicitly selected organization.
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE app_development_settings(
            singleton bool PRIMARY KEY CHECK(singleton), enabled bool NOT NULL DEFAULT false,
            revision bigint NOT NULL DEFAULT nextval('app_revision'), changed_by bigint)",
        "INSERT INTO app_development_settings(singleton) VALUES(true)",
        "CREATE TABLE app_dev_schemas(
            physical text PRIMARY KEY CHECK(physical ~ '^dev_[0-9a-f]{40}$'),
            app text NOT NULL, org bigint NOT NULL CHECK(org>=0), definition jsonb NOT NULL,
            UNIQUE(app,org))",
        "CREATE TABLE app_dev_packages(
            app text NOT NULL, org bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            version text NOT NULL, serial bigint NOT NULL CHECK(serial>0),
            actor bigint NOT NULL, revision bigint NOT NULL UNIQUE DEFAULT nextval('app_revision'),
            epoch bigint NOT NULL, digest text NOT NULL CHECK(digest ~ '^[0-9a-f]{64}$'),
            archive text NOT NULL CHECK(octet_length(archive) BETWEEN 1 AND 5592408),
            has_panel bool NOT NULL, installed bool NOT NULL DEFAULT false, PRIMARY KEY(app,org))",
        "CREATE INDEX app_dev_by_org ON app_dev_packages(org,app)",
        "CREATE TABLE app_dev_frames(
            token_hash text PRIMARY KEY CHECK(token_hash ~ '^[0-9a-f]{64}$'),
            app text NOT NULL, org bigint NOT NULL, actor bigint NOT NULL, revision bigint NOT NULL,
            expires_at timestamptz NOT NULL, FOREIGN KEY(app,org) REFERENCES app_dev_packages(app,org) ON DELETE CASCADE)",
        "CREATE INDEX app_dev_expiry ON app_dev_frames(expires_at)",
        "CREATE TABLE app_dev_audit(
            id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, actor bigint NOT NULL,
            org bigint, app text, digest text, kind text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT clock_timestamp())",
        "CREATE TRIGGER app_dev_audit_identity BEFORE UPDATE OR DELETE ON app_dev_audit
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
    ] {
        tx.query(sql).statement().await?;
    }
    Ok(())
}
