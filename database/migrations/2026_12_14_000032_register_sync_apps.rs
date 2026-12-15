use laravel::db::Transaction;

/// Registry rows attest the native contract shipped in this release. Actor 0
/// denotes the binary, not a user or permission to install it for a tenant.
/// Forward-only. Do NOT backfill a binding, a grant or a connection.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "DO $$ DECLARE n bigint; BEGIN
            SELECT count(*) INTO n FROM sync_connections WHERE provider <> 'sample';
            IF n > 0 THEN
              RAISE WARNING '% non-sample sync connections retained without authorization. Reconcile before use.', n;
            END IF;
        END $$",
        "CREATE TABLE sync_app_products(
            provider text PRIMARY KEY, app text UNIQUE NOT NULL REFERENCES app_products(app),
            release bigint UNIQUE NOT NULL, FOREIGN KEY(app,release) REFERENCES app_releases(app,id),
            CHECK(app='sync-'||provider)
        )",
        r#"DO $$ DECLARE provider text; product text; rid bigint; manifest jsonb;
           BEGIN
            FOREACH provider IN ARRAY ARRAY['redmine','jira','linear','github','gitlab',
                'trello','asana','clickup','monday','youtrack','openproject','plane'] LOOP
                product := 'sync-'||provider;
                IF EXISTS(SELECT FROM plugin_installations WHERE translate(btrim(plugin_id, U&'\0009\000A\000B\000C\000D\0020\0085\00A0\1680\2000\2001\2002\2003\2004\2005\2006\2007\2008\2009\200A\2028\2029\202F\205F\3000'),'ABCDEFGHIJKLMNOPQRSTUVWXYZ','abcdefghijklmnopqrstuvwxyz')=product) THEN
                    RAISE EXCEPTION 'Review existing legacy installation before reserving %', product;
                END IF;
                manifest := jsonb_build_object('manifest_version',1,'id',product,'version','1.0.0',
                    'targets','["native","wasm"]'::jsonb,
                    'contract','{"entry":"scan","input":"scan-v1","output":"report-v1"}'::jsonb,
                    'capabilities','["sync:read"]'::jsonb,
                    'config','[{"key":"source_verified","kind":"boolean","required":true}]'::jsonb);
                INSERT INTO app_products(app,publisher) VALUES(product,'compasify');
                INSERT INTO app_schema_contracts(app,schema_version,definition) VALUES(product,0,'null'::jsonb);
                INSERT INTO app_releases(app,publisher,origin,runtime,version,digest,manifest,approved_by)
                  VALUES(product,'compasify','official','native','1.0.0',
                    encode(sha256(convert_to('native:sync-v1:'||manifest::text,'UTF8')),'hex'),manifest,0)
                  RETURNING id INTO rid;
                INSERT INTO app_deployments(release,state,schema_version,kv_version,reconciled)
                    VALUES(rid,'ready',0,1,true);
                INSERT INTO app_deployment_history(release,state,schema_version,kv_version,actor)
                    VALUES(rid,'ready',0,1,0);
                INSERT INTO sync_app_products(provider,app,release) VALUES(provider,product,rid);
                UPDATE app_products SET offered=rid,distributing=true WHERE app=product;
            END LOOP;
           END $$"#,
        // Resolve first; a disabled project override never falls back to an enabled root.
        // Only the bundled implementation can execute these host entry points.
        r#"CREATE FUNCTION sync_app_effective(tenant bigint, product text, target bigint)
            RETURNS TABLE(installation bigint,generation bigint,scope bigint,revision bigint)
            LANGUAGE sql STABLE AS $$
            SELECT b.installation,b.generation,b.scope,COALESCE(s.revision,0)
            FROM app_bindings b
            JOIN sync_app_products a ON a.app=b.app AND a.release=b.release
            JOIN plugin_installations i ON i.id=b.installation
            JOIN app_deployments d ON d.release=b.release
            JOIN app_regions r ON r.id=b.region
            LEFT JOIN app_scopes s ON s.org=tenant AND s.scope=target AND s.app=product
            WHERE b.app=product AND b.org=tenant
              AND b.scope=CASE
                WHEN EXISTS(SELECT FROM app_bindings x WHERE x.org=tenant AND x.app=product AND x.scope=0 AND x.required) THEN 0
                WHEN EXISTS(SELECT FROM app_bindings x WHERE x.org=tenant AND x.app=product AND x.scope=target) THEN target
                WHEN s.blocked THEN -1 ELSE 0 END
              AND (target=0 OR EXISTS(SELECT FROM projects p WHERE p.id=target AND p.organization_id=tenant AND p.archived_at IS NULL))
              AND i.enabled AND i.config_json::jsonb='{"source_verified":true}'::jsonb
              AND b.approved_by IS NOT NULL AND b.grants='["sync:read"]'::jsonb
              AND d.state='ready' AND d.reconciled AND d.schema_version=r.schema_version
              AND d.kv_version=r.kv_version AND r.state='attached'
            $$"#,
        // Retain the old execution identity and evidence on uninstall. A link epoch is
        // a separate pin, never a checkpoint, connector, or exchange generation.
        "CREATE TABLE sync_app_links(
            connection_id bigint PRIMARY KEY REFERENCES sync_connections(id),
            installation bigint NOT NULL REFERENCES app_executions(installation),
            generation bigint NOT NULL, scope bigint NOT NULL, targets jsonb NOT NULL,
            epoch bigint UNIQUE NOT NULL DEFAULT nextval('app_revision'),
            CHECK(jsonb_typeof(targets)='object')
        )",
        "CREATE FUNCTION sync_app_eligible(cid bigint) RETURNS boolean
         LANGUAGE sql STABLE AS $$
            SELECT EXISTS(SELECT FROM sync_app_links l
              JOIN sync_connections c ON c.id=l.connection_id
              JOIN sync_app_products a ON a.provider=c.provider
              JOIN LATERAL sync_app_effective(c.organization_id,a.app,l.scope) e ON true
              WHERE l.connection_id=cid
                AND (e.installation,e.generation,e.scope)=(l.installation,l.generation,l.scope)
                AND NOT EXISTS(SELECT FROM jsonb_each_text(l.targets) t WHERE NOT EXISTS(
                  SELECT FROM sync_app_effective(c.organization_id,a.app,t.key::bigint) f
                  WHERE (f.installation,f.generation,f.revision)=(l.installation,l.generation,t.value::bigint))))
         $$",
        "ALTER TABLE sync_mapping_revisions ADD COLUMN app_epoch bigint",
        "ALTER TABLE sync_runs ADD COLUMN app_epoch bigint",
        "ALTER TABLE sync_snapshot_runs ADD COLUMN app_epoch bigint",
        "CREATE TABLE sync_absence_reviews (
            operation bigint PRIMARY KEY REFERENCES sync_exchange_intents(id),
            submitter bigint NOT NULL, evidence text NOT NULL, sent_hash text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
        "CREATE TRIGGER sync_absence_immutable BEFORE UPDATE OR DELETE ON sync_absence_reviews
            FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        "ALTER TABLE sync_exchange_modes ADD COLUMN app_epoch bigint",
        "CREATE OR REPLACE FUNCTION sync_exchange_queue(target bigint, kind text, note bigint, body text)
        RETURNS void LANGUAGE plpgsql AS $body$
        DECLARE session_row sync_exchange_modes; carry boolean:=false;
        BEGIN
            IF NOT EXISTS(SELECT FROM sync_exchange_baselines WHERE issue_id=target) THEN RETURN; END IF;
            PERFORM pg_advisory_xact_lock_shared(131313,hashtext('sync-redmine'));
            SELECT m.* INTO session_row FROM sync_exchange_modes m
                JOIN sync_exchange_baselines b USING(connection_id)
                JOIN sync_app_links l ON l.connection_id=m.connection_id AND l.epoch=m.app_epoch
                WHERE sync_app_eligible(m.connection_id) AND b.issue_id=target AND m.mode='bidirectional' FOR SHARE OF m NOWAIT;
            IF NOT FOUND OR session_row.applying=pg_current_xact_id() THEN RETURN; END IF;
            IF note IS NULL THEN
                SELECT EXISTS(SELECT FROM sync_exchange_intents WHERE connection_id=session_row.connection_id
                    AND issue_id=target AND field=kind AND force_review
                    AND state IN ('pending','review','blocked','uncertain')) INTO carry;
                UPDATE sync_exchange_intents SET state='cancelled'
                WHERE connection_id=session_row.connection_id AND issue_id=target AND field=kind
                  AND state IN ('pending','review','blocked');
            END IF;
            INSERT INTO sync_exchange_intents(connection_id,generation,revision_id,issue_id,comment_id,
                origin,field,audience,original,force_review)
                VALUES(session_row.connection_id,session_row.generation,session_row.revision_id,target,note,
                    'local',kind,sync_exchange_audience(target),encode(sha256(convert_to(body,'UTF8')),'hex'),carry);
        END $body$",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
