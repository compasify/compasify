-- mysql 8.4: --no-defaults -B -N --raw. Isolated copy, SELECT-only role, InnoDB.
SET TRANSACTION ISOLATION LEVEL REPEATABLE READ;
START TRANSACTION WITH CONSISTENT SNAPSHOT, READ ONLY;
SELECT CASE WHEN OCTET_LENGTH(member) BETWEEN 1 AND 100
                  AND NOT REGEXP_LIKE(member, '[^a-z0-9_./]', 'c')
                  AND OCTET_LENGTH(payload) BETWEEN 1 AND 16777216
            THEN CONCAT('mysql-8.4', CHAR(9), member, CHAR(9), LOWER(HEX(payload)))
            ELSE 'invalid' END
FROM compasify_snapshot_v1
WHERE VERSION() LIKE '8.4.%'
ORDER BY ordinal
LIMIT 8197; -- leave one extra member visible to the reader, never truncate to success
COMMIT;
