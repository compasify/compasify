use laravel::db::Transaction;

/// One branch or merge request may deliver several issues, while a commit or CI run belongs to exactly one.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "DO $$
         DECLARE found record;
         BEGIN
            FOR found IN
                SELECT index_class.relname AS index_name, constraint_row.conname AS constraint_name
                FROM pg_index
                JOIN pg_class index_class ON index_class.oid = pg_index.indexrelid
                LEFT JOIN pg_constraint constraint_row ON constraint_row.conindid = pg_index.indexrelid
                WHERE pg_index.indrelid = 'issue_dev_links'::regclass
                  AND pg_index.indisunique AND NOT pg_index.indisprimary
            LOOP
                IF found.constraint_name IS NOT NULL THEN
                    EXECUTE format('ALTER TABLE issue_dev_links DROP CONSTRAINT %I', found.constraint_name);
                ELSE
                    EXECUTE format('DROP INDEX %I', found.index_name);
                END IF;
            END LOOP;
         END $$",
        "CREATE UNIQUE INDEX issue_dev_links_single_issue_unique
            ON issue_dev_links (dev_integration_id, kind, external_id)
            WHERE kind IN ('commit', 'ci_run')",
        "CREATE UNIQUE INDEX issue_dev_links_many_issues_unique
            ON issue_dev_links (dev_integration_id, kind, external_id, issue_id)
            WHERE kind IN ('branch', 'pull_request')",
        "CREATE TABLE gitlab_user_links (
            id bigserial PRIMARY KEY,
            organization_id bigint NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
            gitlab_instance_id bigint NOT NULL REFERENCES gitlab_instances(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            gitlab_username varchar(255),
            commit_email varchar(320),
            created_at timestamptz NOT NULL DEFAULT now(),
            CHECK (gitlab_username IS NOT NULL OR commit_email IS NOT NULL)
        )",
        "CREATE UNIQUE INDEX gitlab_user_links_username_unique
            ON gitlab_user_links (gitlab_instance_id, lower(gitlab_username))",
        "CREATE UNIQUE INDEX gitlab_user_links_email_unique
            ON gitlab_user_links (gitlab_instance_id, lower(commit_email))",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
