use laravel::db::Transaction;

/// Gives the new memory permissions to whoever could already do the same work: people who edit issues could propose
/// entries, and project administrators reviewed them.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "INSERT INTO permission_scheme_grants
            (permission_scheme_id, permission, grantee_type, grantee_id, created_at, updated_at)
         SELECT DISTINCT held.permission_scheme_id, added.permission, held.grantee_type, held.grantee_id, NOW(), NOW()
         FROM permission_scheme_grants held
         JOIN (VALUES
            ('edit_issues', 'create_memories'),
            ('administer_projects', 'create_memories'),
            ('administer_projects', 'edit_memories'),
            ('administer_projects', 'delete_memories'),
            ('administer_projects', 'approve_memories')
         ) AS added(held_permission, permission) ON added.held_permission = held.permission",
    )
    .statement()
    .await?;
    Ok(())
}
