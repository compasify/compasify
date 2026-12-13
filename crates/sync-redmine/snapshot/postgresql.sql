-- psql 18: -X -qAt -v ON_ERROR_STOP=1. SELECT-only role on the isolated copy.
BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
SET LOCAL search_path = pg_catalog;
SELECT CASE WHEN octet_length(member) BETWEEN 1 AND 100
                  AND member !~ '[^a-z0-9_./]'
                  AND octet_length(payload) BETWEEN 1 AND 16777216
            THEN 'postgresql-18' || chr(9) || member || chr(9) || encode(payload, 'hex')
            ELSE 'invalid' END
FROM public.compasify_snapshot_v1
WHERE current_setting('server_version_num')::integer / 10000 = 18
ORDER BY ordinal
LIMIT 8197; -- leave one extra member visible to the reader, never truncate to success
COMMIT;
