-- Run with psql on one reviewed database as its DBA, never from an app.
-- Pass -v app_host=the_actual_application_role. The host must already be
-- authorized to CREATE SCHEMA in this DB. No assignment of login passwords.
\set ON_ERROR_STOP 1
BEGIN;
SELECT 'app_' || left(encode(sha256(convert_to(
    'compasify:wasm:v1:'||id::text||':compasify:test-cases','UTF8')),'hex'),40) AS ns
FROM app_package_store WHERE singleton \gset
-- Do not adopt previously existing roles or silently add their grants.
SELECT format('CREATE ROLE %I NOLOGIN NOINHERIT NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS',
    :'ns'||'_'||suffix)
FROM (VALUES ('owner'),('reader'),('writer')) role_names(suffix) \gexec
SELECT format('GRANT %I TO %I WITH SET TRUE, INHERIT TRUE', :'ns'||'_'||suffix, :'app_host')
FROM (VALUES ('owner'),('reader'),('writer')) role_names(suffix) \gexec
COMMIT;
