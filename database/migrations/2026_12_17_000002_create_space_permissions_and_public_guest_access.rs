use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("space_permissions", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("space_id")
                .references("page_spaces")
                .cascade_on_delete();
            table.string("subject_type").length(24);
            table.big_integer("subject_id").default(0);
            table.string("permission").length(32);
            table
                .foreign_id("created_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamps();
        })
        .await?;

    for statement in [
        "CREATE UNIQUE INDEX space_permissions_unique ON space_permissions (space_id, subject_type, subject_id, permission)",
        "CREATE INDEX space_permissions_lookup_idx ON space_permissions (space_id, permission, subject_type, subject_id)",
    ] {
        tx.query(statement).statement().await?;
    }

    backfill_default_space_permissions(tx).await?;

    tx.schema()
        .create("page_public_links", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table.string("token").length(128).unique();
            table.string("label").length(120).nullable();
            table.boolean("include_subpages").default(false);
            table.text("password_hash").nullable();
            table.timestamp("expires_at").nullable();
            table.boolean("allow_search_index").default(false);
            table.timestamp("revoked_at").nullable();
            table.timestamp("last_accessed_at").nullable();
            table.foreign_id("created_by_id").references("users");
            table.timestamps();

            table.index(["page_id", "revoked_at"]);
        })
        .await?;

    tx.query("CREATE INDEX page_public_links_org_created_idx ON page_public_links (organization_id, created_at DESC)")
        .statement()
        .await?;

    tx.schema()
        .create("space_guest_memberships", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table
                .foreign_id("space_id")
                .references("page_spaces")
                .cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table
                .foreign_id("page_id")
                .nullable()
                .references("pages")
                .cascade_on_delete();
            table.string("role").length(16).default("viewer");
            table.timestamp("expires_at").nullable();
            table.foreign_id("invited_by_id").references("users");
            table.timestamps();
        })
        .await?;

    for statement in [
        "CREATE UNIQUE INDEX space_guest_memberships_unique ON space_guest_memberships (space_id, user_id, coalesce(page_id, 0))",
        "CREATE INDEX space_guest_memberships_user_idx ON space_guest_memberships (user_id, organization_id)",
    ] {
        tx.query(statement).statement().await?;
    }

    tx.schema()
        .create("public_link_rate_limits", |table| {
            table.string("key_hash").length(64).primary();
            table.integer("attempts").default(0);
            table.timestamp("window_expires_at");
        })
        .await?;

    Ok(())
}

async fn backfill_default_space_permissions(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "WITH target_spaces AS (
             SELECT ps.id, ps.organization_id, ps.kind, ps.project_id
             FROM page_spaces ps
             WHERE NOT EXISTS (
                 SELECT 1 FROM space_permissions sp WHERE sp.space_id = ps.id
             )
         ),
         workspace_member_grants AS (
             INSERT INTO space_permissions
                 (organization_id, space_id, subject_type, subject_id, permission, created_at, updated_at)
             SELECT ts.organization_id, ts.id, 'org_members', 0, perm, NOW(), NOW()
             FROM target_spaces ts
             CROSS JOIN unnest(ARRAY['view_space', 'create_edit_pages', 'export_pages', 'comment_pages']) AS perm
             WHERE ts.project_id IS NULL
             ON CONFLICT (space_id, subject_type, subject_id, permission) DO NOTHING
         ),
         workspace_admin_grants AS (
             INSERT INTO space_permissions
                 (organization_id, space_id, subject_type, subject_id, permission, created_at, updated_at)
             SELECT ts.organization_id, ts.id, 'group', g.id, perm, NOW(), NOW()
             FROM target_spaces ts
             INNER JOIN groups g
                 ON g.organization_id = ts.organization_id
                AND g.slug = 'site-admins'
             CROSS JOIN unnest(ARRAY[
                 'view_space',
                 'create_edit_pages',
                 'delete_pages',
                 'export_pages',
                 'comment_pages',
                 'restrict_pages',
                 'admin_space'
             ]) AS perm
             WHERE ts.project_id IS NULL
             ON CONFLICT (space_id, subject_type, subject_id, permission) DO NOTHING
         ),
         project_admin_grants AS (
             INSERT INTO space_permissions
                 (organization_id, space_id, subject_type, subject_id, permission, created_at, updated_at)
             SELECT ts.organization_id, ts.id, 'project_role', pr.id, perm, NOW(), NOW()
             FROM target_spaces ts
             INNER JOIN project_roles pr
                 ON pr.organization_id = ts.organization_id
                AND lower(pr.name) = 'administrators'
             CROSS JOIN unnest(ARRAY[
                 'view_space',
                 'create_edit_pages',
                 'delete_pages',
                 'export_pages',
                 'comment_pages',
                 'restrict_pages',
                 'admin_space'
             ]) AS perm
             WHERE ts.project_id IS NOT NULL
             ON CONFLICT (space_id, subject_type, subject_id, permission) DO NOTHING
         ),
         project_dev_grants AS (
             INSERT INTO space_permissions
                 (organization_id, space_id, subject_type, subject_id, permission, created_at, updated_at)
             SELECT ts.organization_id, ts.id, 'project_role', pr.id, perm, NOW(), NOW()
             FROM target_spaces ts
             INNER JOIN project_roles pr
                 ON pr.organization_id = ts.organization_id
                AND lower(pr.name) = 'developers'
             CROSS JOIN unnest(ARRAY['view_space', 'create_edit_pages', 'export_pages', 'comment_pages']) AS perm
             WHERE ts.project_id IS NOT NULL
             ON CONFLICT (space_id, subject_type, subject_id, permission) DO NOTHING
         )
         INSERT INTO space_permissions
             (organization_id, space_id, subject_type, subject_id, permission, created_at, updated_at)
         SELECT ts.organization_id, ts.id, 'project_role', pr.id, perm, NOW(), NOW()
         FROM target_spaces ts
         INNER JOIN project_roles pr
             ON pr.organization_id = ts.organization_id
            AND lower(pr.name) = 'viewers'
         CROSS JOIN unnest(ARRAY['view_space', 'export_pages', 'comment_pages']) AS perm
         WHERE ts.project_id IS NOT NULL
         ON CONFLICT (space_id, subject_type, subject_id, permission) DO NOTHING",
    )
    .insert()
    .await?;

    Ok(())
}
