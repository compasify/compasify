-- Disposable, empty local test DB only. Synthetic accounting rows, no
-- runnable code, endpoint, credential, deployable release or user session.
DO $fixture$
DECLARE
    person bigint;
    tenant bigint;
    rev bigint;
    space bigint;
    installation_id bigint;
    job bigint;
    n integer;
BEGIN
    IF inet_server_addr() IS NULL OR inet_server_addr() NOT IN ('127.0.0.1'::inet,'::1'::inet)
        OR EXISTS(SELECT 1 FROM users) OR EXISTS(SELECT 1 FROM app_runs)
        OR EXISTS(SELECT 1 FROM app_http_calls) THEN
        RAISE EXCEPTION 'requires an empty disposable loopback database (server %, users %, runs %, calls %)',
            inet_server_addr(), (SELECT count(*) FROM users), (SELECT count(*) FROM app_runs),
            (SELECT count(*) FROM app_http_calls);
    END IF;
    INSERT INTO users(name,email,password,created_at,updated_at)
        VALUES('Budget fixture','budget@example.invalid','!',now(),now()) RETURNING id INTO person;
    INSERT INTO organizations(name,slug,created_by,created_at,updated_at)
        VALUES('Test quota','test-quota',person,now(),now()) RETURNING id INTO tenant;
    INSERT INTO app_products(app,publisher) VALUES('http-probe','compasify');
    INSERT INTO app_schema_contracts VALUES('http-probe',0,'null');
    INSERT INTO app_releases(app,publisher,origin,runtime,version,digest,manifest,approved_by)
        VALUES('http-probe','compasify','package','wasm','0.0.1',repeat('a',64),'{}',person) RETURNING id INTO rev;
    INSERT INTO app_scopes(org,scope,app) VALUES(tenant,0,'http-probe');
    INSERT INTO app_regions(org,scope,app,publisher,schema_version,kv_version,state)
        VALUES(tenant,0,'http-probe','compasify',0,1,'attached') RETURNING id INTO space;
    INSERT INTO plugin_installations(organization_id,plugin_id,display_name,category,enabled,created_at,updated_at)
        VALUES(tenant,'http-probe','Quota fixture','managed',true,now(),now()) RETURNING id INTO installation_id;
    INSERT INTO app_executions(installation,org,scope,app,region) VALUES(installation_id,tenant,0,'http-probe',space);
    INSERT INTO app_bindings(installation,org,scope,app,region,release,grants,generation,approved_by)
        VALUES(installation_id,tenant,0,'http-probe',space,rev,'["http:outbound"]',17,person);
    FOR n IN 1..17 LOOP
        INSERT INTO app_runs(org,scope,owner_scope,app,region,installation,release,generation,actor,request_hash,
            operation_hash,status,reserved_bytes,reserved_ms,deadline)
            VALUES(tenant,0,0,'http-probe',space,installation_id,rev,17,person,'fixture',
                'budget-' || n,CASE WHEN n<16 THEN 'ok' ELSE 'running' END,0,6000,
                clock_timestamp()+interval '45 seconds') RETURNING id INTO job;
        IF n<=15 THEN
            INSERT INTO app_http_calls(run_id,ordinal,destination,origin_hash,method,request_bytes,outcome)
                SELECT job,i,0,repeat('a',64),'GET',0,'ok'
                FROM generate_series(1,CASE WHEN n<15 THEN 4 ELSE 3 END) i;
        END IF;
    END LOOP;
END;
$fixture$
