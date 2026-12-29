use laravel::db::Transaction;

/// Everything that decides who may enter an organization reads `organization_members`. It becomes a
/// view that leaves out disabled organizations, so all of those checks refuse at once. The rows
/// live on in `organization_memberships`, which only the code that lists, restores or removes a
/// disabled organization reads directly.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE organizations
            ADD COLUMN disabled_at timestamptz,
            ADD COLUMN deletion_due_at timestamptz,
            ADD CONSTRAINT organizations_deletion_needs_disabled
                CHECK (deletion_due_at IS NULL OR disabled_at IS NOT NULL)",
        "CREATE INDEX organizations_disabled_index ON organizations (deletion_due_at) WHERE disabled_at IS NOT NULL",
        "ALTER TABLE organization_members RENAME TO organization_memberships",
        "CREATE VIEW organization_members AS
            SELECT m.id, m.organization_id, m.user_id, m.role, m.joined_at
            FROM organization_memberships m
            WHERE EXISTS (SELECT 1 FROM organizations o WHERE o.id = m.organization_id AND o.disabled_at IS NULL)",
        "CREATE OR REPLACE FUNCTION sync_reject_identity_change() RETURNS trigger LANGUAGE plpgsql AS $$
            BEGIN
                IF TG_OP = 'DELETE' AND current_setting('compasify.purging_organization', true) = 'on' THEN
                    RETURN OLD;
                END IF;
                RAISE EXCEPTION 'sync identities and mapping revisions are immutable';
            END;
        $$",
    ] {
        tx.query(statement).statement().await?;
    }

    Ok(())
}
