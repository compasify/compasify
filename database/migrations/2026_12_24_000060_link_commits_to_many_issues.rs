use laravel::db::Transaction;

/// A commit may mention several issues, a removed link stays removed when GitLab repeats the event, and the commands
/// in a commit message run once per issue. Only a CI run still belongs to exactly one issue.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE issue_dev_links
            ADD COLUMN dismissed_at timestamptz,
            ADD COLUMN commands_applied_at timestamptz",
        "UPDATE issue_dev_links SET commands_applied_at = created_at WHERE kind = 'commit'",
        "DROP INDEX issue_dev_links_single_issue_unique",
        "DROP INDEX issue_dev_links_many_issues_unique",
        "CREATE UNIQUE INDEX issue_dev_links_single_issue_unique
            ON issue_dev_links (dev_integration_id, kind, external_id)
            WHERE kind = 'ci_run'",
        "CREATE UNIQUE INDEX issue_dev_links_many_issues_unique
            ON issue_dev_links (dev_integration_id, kind, external_id, issue_id)
            WHERE kind IN ('branch', 'pull_request', 'commit')",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
