use laravel::db::Transaction;

/// The query language is called CQL, so columns and saved data use that name too. Tables that refuse
/// changes to their rows keep what they recorded.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE board_quick_filters RENAME COLUMN jql TO cql",
        "ALTER TABLE saved_filters RENAME COLUMN jql TO cql",
        "ALTER TABLE boards RENAME COLUMN filter_jql TO filter_cql",
        "ALTER TABLE custom_field_state_machines RENAME COLUMN guard_jql TO guard_cql",
        "ALTER TABLE service_queues RENAME COLUMN jql_filter TO cql_filter",
        // Only keys, condition types and block names change, never what people wrote.
        r#"DO $$
        DECLARE
            col record;
        BEGIN
            FOR col IN
                SELECT c.table_name, c.column_name, c.data_type
                FROM information_schema.columns c
                INNER JOIN information_schema.tables t
                    ON t.table_schema = c.table_schema AND t.table_name = c.table_name
                WHERE c.table_schema = current_schema() AND t.table_type = 'BASE TABLE'
                  AND c.is_generated = 'NEVER' AND c.data_type IN ('jsonb', 'text')
                  AND NOT EXISTS (
                      SELECT 1 FROM pg_trigger g
                      WHERE g.tgrelid = format('%I.%I', c.table_schema, c.table_name)::regclass
                        AND g.tgname LIKE '%immutable%'
                  )
            LOOP
                IF col.data_type = 'jsonb' THEN
                    EXECUTE format(
                        $q$UPDATE %1$I SET %2$I = replace(regexp_replace(regexp_replace(%2$I::text,
                               '"([A-Za-z_]*)jql([A-Za-z_]*)"(\s*:)', '"\1cql\2"\3', 'g'),
                               '("type"\s*:\s*)"jql"', '\1"cql"', 'g'),
                               '"jqlIssuesBlock"', '"cqlIssuesBlock"')::jsonb
                           WHERE %2$I::text ~ '"[A-Za-z_]*jql[A-Za-z_]*"'$q$,
                        col.table_name, col.column_name);
                ELSE
                    EXECUTE format(
                        $q$UPDATE %1$I SET %2$I = replace(replace(replace(%2$I,
                               'jqlIssuesBlock', 'cqlIssuesBlock'),
                               'data-jql', 'data-cql'),
                               'macro-jql-issues-block', 'macro-cql-issues-block')
                           WHERE %2$I ~ 'jqlIssuesBlock|data-jql|macro-jql-issues-block'$q$,
                        col.table_name, col.column_name);
                END IF;
            END LOOP;
        END $$"#,
        // Shared editing data stores each name after its length, and the new names are as long as the old.
        r"CREATE FUNCTION pg_temp.rename_jql(data bytea) RETURNS bytea LANGUAGE plpgsql AS $$
        DECLARE
            old_name bytea;
            at integer;
        BEGIN
            FOREACH old_name IN ARRAY ARRAY['\x036a716c'::bytea, '\x0e6a716c497373756573426c6f636b'::bytea] LOOP
                LOOP
                    at := position(old_name IN data);
                    EXIT WHEN at = 0;
                    data := overlay(data PLACING '\x63'::bytea FROM at + 1);
                END LOOP;
            END LOOP;
            RETURN data;
        END $$",
        r"UPDATE pages SET content_crdt = pg_temp.rename_jql(content_crdt)
          WHERE position('\x6a716c'::bytea IN content_crdt) > 0",
        r"UPDATE page_change_requests SET draft_content_crdt = pg_temp.rename_jql(draft_content_crdt)
          WHERE position('\x6a716c'::bytea IN draft_content_crdt) > 0",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
