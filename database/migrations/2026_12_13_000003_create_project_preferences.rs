use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE project_preferences (
            project_id bigint NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
            user_id bigint NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            settings jsonb NOT NULL,
            PRIMARY KEY (project_id, user_id)
        )",
    )
    .statement()
    .await?;
    Ok(())
}
