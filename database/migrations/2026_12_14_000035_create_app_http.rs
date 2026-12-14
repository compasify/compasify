//! No credentials, URLs with paths, request/response bodies or raw errors
//! in receipts. Never cascade away the operation fence on uninstall.
use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in [
        "CREATE TABLE app_http_policies (
            installation bigint PRIMARY KEY REFERENCES app_bindings(installation) ON DELETE CASCADE,
            origin text NOT NULL CHECK(octet_length(origin)<=320),
            private_ranges jsonb NOT NULL CHECK(jsonb_typeof(private_ranges)='array' AND jsonb_array_length(private_ranges)<=32),
            custom_ca_pem text CHECK(octet_length(custom_ca_pem)<=65536),
            actor bigint NOT NULL,approved_at timestamptz NOT NULL DEFAULT clock_timestamp()
        )",
        "CREATE TABLE app_http_calls (
            run_id bigint NOT NULL REFERENCES app_runs(id), ordinal integer NOT NULL CHECK(ordinal BETWEEN 1 AND 4),
            destination integer NOT NULL CHECK(destination BETWEEN 0 AND 31),
            origin_hash text NOT NULL CHECK(origin_hash ~ '^[0-9a-f]{64}$'),
            method text NOT NULL CHECK(method IN ('GET','POST')),
            request_bytes bigint NOT NULL CHECK(request_bytes BETWEEN 0 AND 16384),
            started_at timestamptz NOT NULL DEFAULT clock_timestamp(),
            budgeted boolean NOT NULL DEFAULT true,
            CHECK(budgeted OR (outcome='limited' AND request_bytes=0 AND response_bytes=0 AND status_code IS NULL)),
            outcome text NOT NULL CHECK(outcome IN ('reserved','in_flight','uncertain','denied','limited','timeout','transport','revoked','ok','redirect','redacted')),
            status_code integer CHECK(status_code BETWEEN 100 AND 599),
            elapsed_ms bigint CHECK(elapsed_ms>=0),
            response_bytes bigint CHECK(response_bytes BETWEEN 0 AND 65536),
            PRIMARY KEY(run_id,ordinal)
        )",
        "CREATE INDEX app_http_recent ON app_http_calls(started_at,run_id)",
        "CREATE UNIQUE INDEX app_http_one_mutation ON app_http_calls(run_id) WHERE method='POST'",
        "CREATE TRIGGER app_http_identity BEFORE UPDATE OF run_id,ordinal,destination,origin_hash,method,request_bytes,started_at,budgeted OR DELETE
            ON app_http_calls FOR EACH ROW EXECUTE FUNCTION sync_reject_identity_change()",
        // The same catalog lock covers configuration, cancellation and the
        // rolling budget. Volatile READ COMMITTED re-reads after any wait.
        "CREATE FUNCTION app_http_reserve(p_run bigint,p_ordinal integer,p_destination integer,p_origin text,p_method text,p_bytes bigint)
        RETURNS boolean LANGUAGE plpgsql VOLATILE SECURITY INVOKER AS $body$
        DECLARE tenant bigint;
        BEGIN
            IF current_setting('transaction_isolation') <> 'read committed' THEN RETURN false; END IF;
            PERFORM pg_advisory_xact_lock(131313,hashtext('http-probe'));
            SELECT r.org INTO tenant FROM app_runs r
            JOIN app_bindings b ON (b.org,b.scope,b.installation,b.release,b.generation,b.app)
                =(r.org,r.owner_scope,r.installation,r.release,r.generation,r.app)
            JOIN plugin_installations i ON i.id=b.installation
            WHERE r.id=p_run AND r.status='running' AND r.deadline>clock_timestamp()
                AND r.app='http-probe' AND i.enabled AND i.category='managed'
                AND b.approved_by IS NOT NULL AND b.grants ? 'http:outbound'
            FOR UPDATE OF r;
            IF tenant IS NULL OR p_ordinal NOT BETWEEN 1 AND 4 OR p_destination<>0 OR
                p_method NOT IN ('GET','POST') OR p_bytes NOT BETWEEN 0 AND 16384 OR
                (p_method='GET' AND p_bytes<>0) THEN RETURN false; END IF;
            IF (SELECT count(*) FROM app_http_calls c JOIN app_runs r ON r.id=c.run_id
                WHERE r.org=tenant AND r.app='http-probe'
                AND c.budgeted AND c.started_at>=clock_timestamp()-interval '1 minute')>=60 THEN
                INSERT INTO app_http_calls(run_id,ordinal,destination,origin_hash,method,request_bytes,
                    outcome,budgeted,elapsed_ms,response_bytes)
                    VALUES(p_run,p_ordinal,p_destination,p_origin,p_method,0,'limited',false,0,0)
                    ON CONFLICT DO NOTHING;
                RETURN false;
            END IF;
            INSERT INTO app_http_calls(run_id,ordinal,destination,origin_hash,method,request_bytes,outcome)
                VALUES(p_run,p_ordinal,p_destination,p_origin,p_method,p_bytes,'reserved')
                ON CONFLICT DO NOTHING;
            RETURN FOUND;
        END;
        $body$",
        "CREATE VIEW app_http_audit AS SELECT r.org,r.app,r.installation,r.generation,r.operation_hash,
            c.run_id,c.ordinal,c.destination,c.origin_hash,c.method,c.request_bytes,c.started_at,c.budgeted,
            CASE WHEN c.outcome IN ('reserved','in_flight') AND r.status='cancelled' THEN 'revoked'
                 WHEN c.outcome IN ('reserved','in_flight') AND r.deadline<=clock_timestamp() THEN 'timeout' ELSE c.outcome END AS outcome,
            c.status_code,c.elapsed_ms,c.response_bytes FROM app_http_calls c JOIN app_runs r ON r.id=c.run_id",
    ]{
        tx.query(sql).statement().await?;
    }
    Ok(())
}
