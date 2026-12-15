use laravel::db::Transaction;

/// Forward only. Never register an M6 installation as a managed app implicitly.
/// Scope key 0 means organization, not a wildcard. Do not cascade away retained
/// regions when an installation or project disappears.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "CREATE SEQUENCE app_revision",
        "CREATE TABLE app_products (
            app text PRIMARY KEY, publisher text NOT NULL, offered bigint,
            target_org bigint REFERENCES organizations(id), distributing boolean NOT NULL DEFAULT false,
            dropping boolean NOT NULL DEFAULT false,
            revision bigint NOT NULL DEFAULT nextval('app_revision'),
            UNIQUE(app,publisher), CHECK(NOT distributing OR (offered IS NOT NULL AND NOT dropping))
        )",
        "CREATE TABLE app_schema_contracts (
            app text NOT NULL REFERENCES app_products(app), schema_version bigint NOT NULL,
            definition jsonb NOT NULL, PRIMARY KEY(app,schema_version)
        )",
        "CREATE TRIGGER app_schema_immutable BEFORE UPDATE OR DELETE ON app_schema_contracts
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TABLE app_releases (
            id bigserial PRIMARY KEY, app text NOT NULL, publisher text NOT NULL,
            origin text NOT NULL CHECK(origin IN ('official','self','package')),
            runtime text NOT NULL CHECK(runtime IN ('native','wasm')),
            version text NOT NULL, digest text NOT NULL, manifest jsonb NOT NULL,
            approved_by bigint NOT NULL, approved_at timestamptz NOT NULL DEFAULT now(),
            FOREIGN KEY(app,publisher) REFERENCES app_products(app,publisher),
            UNIQUE(app,digest), UNIQUE(app,id)
        )",
        "CREATE TRIGGER app_release_immutable BEFORE UPDATE OR DELETE ON app_releases
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "ALTER TABLE app_products ADD FOREIGN KEY(app,offered) REFERENCES app_releases(app,id)",
        "CREATE TABLE app_deployments (
            release bigint PRIMARY KEY REFERENCES app_releases(id),
            state text NOT NULL CHECK(state IN ('approved','deploying','ready','failed','revoked')),
            schema_version bigint, kv_version bigint, reconciled boolean NOT NULL DEFAULT false
        )",
        "CREATE TABLE app_deployment_history (
            id bigserial PRIMARY KEY, release bigint NOT NULL REFERENCES app_releases(id),
            state text NOT NULL, schema_version bigint, kv_version bigint, actor bigint NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE TABLE app_policies (
            id bigserial PRIMARY KEY, app text NOT NULL UNIQUE, release bigint NOT NULL,
            mode text NOT NULL CHECK(mode IN ('default','required','detach','uninstall','retired')),
            auto_enable boolean NOT NULL, defaults jsonb NOT NULL, grants jsonb NOT NULL,
            actor bigint NOT NULL, executor bigint NOT NULL, revision bigint NOT NULL, generation bigint NOT NULL,
            after_org bigint NOT NULL DEFAULT 0, failed_org bigint, done boolean NOT NULL DEFAULT false,
            FOREIGN KEY(app,release) REFERENCES app_releases(app,id), UNIQUE(app,id)
        )",
        "CREATE TABLE app_rollout (
            policy bigint NOT NULL REFERENCES app_policies(id), revision bigint NOT NULL,
            org bigint NOT NULL, outcome text NOT NULL CHECK(outcome IN ('applied','blocked','independent','skipped')),
            PRIMARY KEY(policy,revision,org)
        )",
        "CREATE UNIQUE INDEX app_project_owner ON projects(organization_id,id)",
        "CREATE TABLE app_scopes (
            org bigint NOT NULL REFERENCES organizations(id), scope bigint NOT NULL CHECK(scope>=0),
            project_id bigint GENERATED ALWAYS AS (NULLIF(scope,0)) STORED,
            app text NOT NULL REFERENCES app_products(app),
            blocked boolean NOT NULL DEFAULT false, revision bigint NOT NULL DEFAULT nextval('app_revision'),
            FOREIGN KEY(org,project_id) REFERENCES projects(organization_id,id),
            PRIMARY KEY(org,scope,app)
        )",
        "CREATE TABLE app_regions (
            id bigserial PRIMARY KEY, org bigint NOT NULL, scope bigint NOT NULL,
            app text NOT NULL, publisher text NOT NULL, schema_version bigint NOT NULL, kv_version bigint NOT NULL,
            state text NOT NULL CHECK(state IN ('attached','retained','purging','purged','locked')),
            revision bigint NOT NULL DEFAULT nextval('app_revision'),
            records bigint NOT NULL DEFAULT 0 CHECK(records>=0),
            bytes_used bigint NOT NULL DEFAULT 0 CHECK(bytes_used>=0),
            FOREIGN KEY(org,scope,app) REFERENCES app_scopes(org,scope,app),
            FOREIGN KEY(app,publisher) REFERENCES app_products(app,publisher),
            FOREIGN KEY(app,schema_version) REFERENCES app_schema_contracts(app,schema_version),
            UNIQUE(org,scope,app,id), UNIQUE(org,scope,app,id,state)
        )",
        "ALTER TABLE plugin_installations ADD COLUMN managed_scope bigint GENERATED ALWAYS AS
            (CASE WHEN category='managed' THEN COALESCE(project_id,0) END) STORED,
            ADD UNIQUE(organization_id,managed_scope,plugin_id,id)",
        "CREATE TABLE app_executions (
            installation bigint PRIMARY KEY, org bigint NOT NULL, scope bigint NOT NULL, app text NOT NULL,
            region bigint NOT NULL,
            FOREIGN KEY(org,scope,app,region) REFERENCES app_regions(org,scope,app,id),
            UNIQUE(org,scope,app,region,installation)
        )",
        "CREATE TRIGGER app_execution_immutable BEFORE UPDATE OR DELETE ON app_executions
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TABLE app_bindings (
            installation bigint PRIMARY KEY, org bigint NOT NULL, scope bigint NOT NULL, app text NOT NULL,
            region bigint NOT NULL UNIQUE, attached text NOT NULL DEFAULT 'attached' CHECK(attached='attached'),
            release bigint NOT NULL, policy bigint, policy_revision bigint,
            required boolean NOT NULL DEFAULT false, grants jsonb NOT NULL, approved_by bigint,
            generation bigint NOT NULL DEFAULT nextval('app_revision'),
            FOREIGN KEY(org,scope,app,region,installation) REFERENCES app_executions(org,scope,app,region,installation),
            FOREIGN KEY(org,scope,app,installation) REFERENCES plugin_installations(organization_id,managed_scope,plugin_id,id),
            FOREIGN KEY(org,scope,app,region,attached) REFERENCES app_regions(org,scope,app,id,state),
            FOREIGN KEY(app,release) REFERENCES app_releases(app,id),
            FOREIGN KEY(app,policy) REFERENCES app_policies(app,id),
            UNIQUE(org,scope,app), CHECK((policy IS NULL)=(policy_revision IS NULL)),
            CHECK(NOT required OR policy IS NOT NULL), CHECK(policy IS NULL OR scope=0)
        )",
        "CREATE INDEX app_bindings_release ON app_bindings(app,release)",
        "CREATE TABLE app_credentials (
            installation bigint NOT NULL REFERENCES app_bindings(installation) ON DELETE CASCADE,
            name text NOT NULL, ciphertext text NOT NULL, PRIMARY KEY(installation,name)
        )",
        "CREATE TABLE app_hooks (
            id bigserial PRIMARY KEY, installation bigint NOT NULL REFERENCES app_bindings(installation) ON DELETE CASCADE
        )",
        "CREATE TABLE app_retention_requests (
            id bigserial PRIMARY KEY, app text NOT NULL REFERENCES app_products(app), org bigint, scope bigint, region bigint,
            operation text NOT NULL CHECK(operation IN ('export','purge','drop_schema')),
            revision bigint NOT NULL, actor bigint NOT NULL, created_at timestamptz NOT NULL DEFAULT now(),
            status text NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','running','done','failed','cancelled')),
            CHECK((operation='drop_schema' AND num_nonnulls(org,scope,region)=0)
                OR (operation<>'drop_schema' AND num_nonnulls(org,scope,region)=3)),
            FOREIGN KEY(org,scope,app,region) REFERENCES app_regions(org,scope,app,id)
        )",
        "CREATE UNIQUE INDEX app_one_pending ON app_retention_requests(region)
            WHERE status IN ('pending','running')",
        "CREATE TABLE app_runs (
            id bigserial PRIMARY KEY, org bigint NOT NULL, scope bigint NOT NULL, app text NOT NULL,
            region bigint NOT NULL, installation bigint NOT NULL, owner_scope bigint NOT NULL,
            release bigint NOT NULL, generation bigint NOT NULL,
            project_id bigint GENERATED ALWAYS AS (NULLIF(scope,0)) STORED,
            CHECK(scope>=0 AND (scope=owner_scope OR owner_scope=0)),
            FOREIGN KEY(org,project_id) REFERENCES projects(organization_id,id),
            FOREIGN KEY(org,owner_scope,app,region,installation) REFERENCES app_executions(org,scope,app,region,installation),
            FOREIGN KEY(app,release) REFERENCES app_releases(app,id),
            actor bigint NOT NULL, request_hash text NOT NULL, operation_hash text NOT NULL,
            status text NOT NULL CHECK(status IN ('queued','running','cancelled','ok','error','expired')),
            reserved_bytes bigint NOT NULL, reserved_ms bigint NOT NULL,
            consumed_bytes bigint NOT NULL DEFAULT 0, elapsed_ms bigint,
            started_at timestamptz NOT NULL DEFAULT clock_timestamp(), deadline timestamptz NOT NULL,
            UNIQUE(org,app,operation_hash)
        )",
        "CREATE INDEX app_run_budget ON app_runs(org,app,started_at)",
        "CREATE INDEX app_running ON app_runs(app,installation) WHERE status IN ('queued','running')",
        "CREATE TABLE app_events (
            id bigserial PRIMARY KEY, app text NOT NULL REFERENCES app_products(app), org bigint, scope bigint,
            installation bigint, actor bigint NOT NULL, kind text NOT NULL, revision bigint NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE INDEX app_recent ON app_events(org,id DESC)",
        "CREATE TRIGGER app_event_immutable BEFORE UPDATE OR DELETE ON app_events
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "CREATE TRIGGER app_history_immutable BEFORE UPDATE OR DELETE ON app_deployment_history
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
