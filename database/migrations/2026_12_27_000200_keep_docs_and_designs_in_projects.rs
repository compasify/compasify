use std::collections::HashSet;

use laravel::db::Transaction;

/// Docs and designs live in a project or in the organization's shared area. Other knowledge spaces become
/// projects of their own, with the people who could use them.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("issue_pages", |table| {
            table.id();
            table.foreign_id("organization_id").constrained().cascade_on_delete();
            table.foreign_id("issue_id").constrained().cascade_on_delete();
            table.foreign_id("page_id").constrained().cascade_on_delete();
            table
                .foreign_id("created_by_id")
                .nullable()
                .references("users")
                .null_on_delete();
            table.timestamp("created_at").use_current();

            table.unique(["issue_id", "page_id"]);
            table.index(["page_id"]);
        })
        .await?;

    let spaces = tx
        .query(
            "SELECT id, organization_id, key FROM page_spaces
             WHERE project_id IS NULL AND NOT (is_default AND kind = 'workspace')
             ORDER BY id",
        )
        .select()
        .await?;
    for space in spaces {
        let space_id: i64 = space.try_get("id")?;
        let organization_id: i64 = space.try_get("organization_id")?;
        let key: String = space.try_get("key")?;
        become_project(tx, space_id, organization_id, &key).await?;
    }

    for statement in [
        "UPDATE page_spaces AS shared SET key = 'GENERAL'
         WHERE shared.project_id IS NULL AND shared.key LIKE 'WORKSPACE%'
           AND NOT EXISTS (
               SELECT 1 FROM page_spaces AS other
               WHERE other.organization_id = shared.organization_id AND lower(other.key) = 'general'
           )",
        "UPDATE pages SET parent_id = NULL WHERE content_type = 'design'",
    ] {
        tx.query(statement).update().await?;
    }
    Ok(())
}

async fn become_project(
    tx: &mut Transaction<'_>,
    space_id: i64,
    organization_id: i64,
    key: &str,
) -> laravel::Result<()> {
    let taken: HashSet<String> = tx
        .query("SELECT key FROM projects WHERE organization_id = $1")
        .bind(organization_id)
        .select()
        .await?
        .into_iter()
        .map(|row| row.try_get::<String>("key"))
        .collect::<Result<_, _>>()?;
    let project_key = free_project_key(key, &taken);

    let project = tx
        .query(
            "INSERT INTO projects
                (organization_id, key, name, description, template, blueprint_key, access_level, enabled_views,
                 view_config, lead_id, permission_scheme_id, notification_scheme_id, workflow_scheme_id,
                 archived_at, created_at, updated_at)
             SELECT s.organization_id, $2, s.name, s.description, 'kanban', 'documents',
                 CASE WHEN EXISTS (
                     SELECT 1 FROM space_permissions sp
                     WHERE sp.space_id = s.id AND sp.subject_type = 'org_members' AND sp.permission = 'view_space'
                 ) THEN 'open' ELSE 'private' END,
                 '[\"docs\", \"designs\"]'::jsonb,
                 '{\"hidden_views\": [\"summary\", \"memory\", \"deployments\"]}'::jsonb,
                 s.created_by_id,
                 (SELECT id FROM permission_schemes ps WHERE ps.organization_id = s.organization_id
                  ORDER BY ps.is_default DESC, ps.id LIMIT 1),
                 (SELECT id FROM notification_schemes ns WHERE ns.organization_id = s.organization_id AND ns.is_default
                  ORDER BY ns.id LIMIT 1),
                 (SELECT id FROM workflow_schemes ws WHERE ws.organization_id = s.organization_id AND ws.is_default
                  ORDER BY ws.id LIMIT 1),
                 s.archived_at, s.created_at, NOW()
             FROM page_spaces s WHERE s.id = $1
             RETURNING id",
        )
        .bind(space_id)
        .bind(project_key)
        .select()
        .await?;
    let project_id: i64 = project[0].try_get("id")?;

    // The strongest role that covers what someone could do in the space.
    tx.query(
        "INSERT INTO project_role_assignments
            (project_id, project_role_id, subject_type, subject_id, created_at, updated_at)
         SELECT $2, r.id, g.subject_type, g.subject_id, NOW(), NOW()
         FROM (
             SELECT subject_type, subject_id,
                 CASE WHEN bool_or(permission = 'admin_space') THEN 'Administrators'
                      WHEN bool_or(permission = 'create_edit_pages') THEN 'Developers'
                      ELSE 'Viewers' END AS role
             FROM space_permissions
             WHERE space_id = $1 AND subject_type IN ('user', 'group')
             GROUP BY subject_type, subject_id
         ) g
         INNER JOIN project_roles r ON r.organization_id = $3 AND r.name = g.role",
    )
    .bind(space_id)
    .bind(project_id)
    .bind(organization_id)
    .insert()
    .await?;

    for statement in [
        "UPDATE page_spaces SET project_id = $2, kind = 'project', is_default = TRUE WHERE id = $1",
        "UPDATE pages SET scope = 'project', is_global = FALSE WHERE space_id = $1 AND $2::bigint IS NOT NULL",
    ] {
        tx.query(statement).bind(space_id).bind(project_id).update().await?;
    }
    tx.query(
        "INSERT INTO project_pages (organization_id, project_id, page_id, created_at, updated_at)
         SELECT p.organization_id, $2, p.id, NOW(), NOW() FROM pages p
         WHERE p.space_id = $1
           AND NOT EXISTS (SELECT 1 FROM project_pages pp WHERE pp.page_id = p.id)",
    )
    .bind(space_id)
    .bind(project_id)
    .insert()
    .await?;
    Ok(())
}

/// A project key is 2 to 10 letters and digits.
fn free_project_key(space_key: &str, taken: &HashSet<String>) -> String {
    let mut base: String = space_key
        .to_ascii_uppercase()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(10)
        .collect();
    if base.len() < 2 {
        base = "DOCS".to_owned();
    }
    if !taken.contains(&base) {
        return base;
    }
    (2..)
        .map(|number: u32| {
            let suffix = number.to_string();
            format!("{}{suffix}", &base[..base.len().min(10 - suffix.len())])
        })
        .find(|key| !taken.contains(key))
        .expect("numbers do not run out")
}
