use laravel::db::Transaction;

/// Release digests cover the immutable manifest. Store legacy labels separately.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE app_products ADD COLUMN display_name text")
        .statement()
        .await?;
    tx.query(
        "UPDATE app_products AS p
         SET display_name = v.name
         FROM (VALUES
             ('sync-redmine', 'Redmine'),
             ('sync-jira', 'Jira'),
             ('sync-linear', 'Linear'),
             ('sync-github', 'GitHub'),
             ('sync-gitlab', 'GitLab'),
             ('sync-trello', 'Trello'),
             ('sync-asana', 'Asana'),
             ('sync-clickup', 'ClickUp'),
             ('sync-monday', 'Monday.com'),
             ('sync-youtrack', 'YouTrack'),
             ('sync-openproject', 'OpenProject'),
             ('sync-plane', 'Plane')
         ) AS v(app, name)
         WHERE p.app = v.app AND EXISTS (SELECT FROM sync_app_products s WHERE s.app=p.app)",
    )
    .statement()
    .await?;

    Ok(())
}
