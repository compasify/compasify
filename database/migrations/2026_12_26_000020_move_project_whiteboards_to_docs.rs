use laravel::db::Transaction;

/// Whiteboards live in Docs only: every project whiteboard becomes a page in the project's space, together with
/// its comments, votes and versions, and the project loses its separate whiteboard view.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for statement in [
        // Projects normally have a space already; one made here gets the same defaults.
        "INSERT INTO page_spaces
            (organization_id, key, name, kind, project_id, is_default, sidebar_links, settings, created_by_id, created_at, updated_at)
         SELECT p.organization_id,
                CASE WHEN EXISTS (SELECT 1 FROM page_spaces s
                                  WHERE s.organization_id = p.organization_id AND lower(s.key) = lower(p.key))
                     THEN left(p.key, 12) || '-' || p.id ELSE left(p.key, 32) END,
                left(p.name, 160), 'project', p.id, TRUE, '[]', '{}', COALESCE(p.lead_id, o.created_by), now(), now()
         FROM projects p
         JOIN organizations o ON o.id = p.organization_id
         WHERE EXISTS (SELECT 1 FROM whiteboards w WHERE w.project_id = p.id)
           AND NOT EXISTS (SELECT 1 FROM page_spaces s WHERE s.project_id = p.id)",
        "INSERT INTO space_permissions
            (organization_id, space_id, subject_type, subject_id, permission, created_at, updated_at)
         SELECT s.organization_id, s.id, 'project_role', r.id, granted.permission, now(), now()
         FROM page_spaces s
         JOIN project_roles r ON r.organization_id = s.organization_id
         JOIN (VALUES ('administrators', 'view_space'), ('administrators', 'create_edit_pages'), ('administrators', 'delete_pages'), ('administrators', 'export_pages'), ('administrators', 'comment_pages'), ('administrators', 'restrict_pages'), ('administrators', 'admin_space'),
                      ('developers', 'view_space'), ('developers', 'create_edit_pages'), ('developers', 'export_pages'), ('developers', 'comment_pages'),
                      ('viewers', 'view_space'), ('viewers', 'export_pages'), ('viewers', 'comment_pages')) AS granted (role, permission) ON granted.role = lower(trim(r.name))
         WHERE s.project_id IS NOT NULL
           AND EXISTS (SELECT 1 FROM whiteboards w WHERE w.project_id = s.project_id)
           AND NOT EXISTS (SELECT 1 FROM space_permissions sp WHERE sp.space_id = s.id)
         ON CONFLICT DO NOTHING",
        "ALTER TABLE whiteboards ADD COLUMN page_id bigint",
        "UPDATE whiteboards SET page_id = nextval(pg_get_serial_sequence('pages', 'id'))",
        // After the pages that are there, in the order the boards were made. Ranks only use letters.
        "INSERT INTO pages
            (id, organization_id, space_id, owned_by_id, created_by_id, updated_by_id, sort_order, title, slug, scope,
             content_type, properties, content_stripped, created_at, updated_at)
         SELECT w.page_id, w.organization_id, s.id, owner.id, owner.id, owner.id,
                '0|y' || translate(lpad(w.id::text, 5, '0'), '0123456789', 'bcdefghijk') || ':',
                left(w.title, 500), 'whiteboard-' || w.id, 'project', 'whiteboard',
                jsonb_build_object('whiteboard', w.elements_json, 'whiteboard_version', w.version),
                (SELECT string_agg(said.text, E'\\n' ORDER BY said.position)
                 FROM (SELECT item.position,
                              CASE WHEN jsonb_typeof(item.el -> 'cells') = 'array'
                                   THEN (SELECT string_agg(
                                                    (SELECT string_agg(cell, ' | ')
                                                     FROM jsonb_array_elements_text(line) AS cell), E'\\n')
                                         FROM jsonb_array_elements(item.el -> 'cells') AS line)
                                   ELSE item.el ->> 'text' END AS text
                       FROM jsonb_array_elements(w.elements_json) WITH ORDINALITY AS item (el, position)
                       WHERE item.el ->> 'type' IS DISTINCT FROM 'stamp') AS said
                 WHERE trim(said.text) <> ''),
                w.created_at, w.updated_at
         FROM whiteboards w
         JOIN projects p ON p.id = w.project_id
         JOIN organizations o ON o.id = w.organization_id
         JOIN page_spaces s ON s.project_id = w.project_id
         JOIN users owner ON owner.id = COALESCE(w.created_by, p.lead_id, o.created_by)",
        "INSERT INTO project_pages (organization_id, project_id, page_id, created_at, updated_at)
         SELECT organization_id, project_id, page_id, created_at, updated_at FROM whiteboards",
        "UPDATE whiteboard_rooms r SET whiteboard_id = NULL, page_id = w.page_id
         FROM whiteboards w WHERE w.id = r.whiteboard_id",
        "ALTER TABLE whiteboard_rooms DROP COLUMN whiteboard_id",
        "ALTER TABLE whiteboard_rooms ALTER COLUMN page_id SET NOT NULL",
        "DROP TABLE whiteboards",
        "UPDATE projects SET enabled_views = enabled_views - 'whiteboard'
         WHERE jsonb_typeof(enabled_views) = 'array' AND enabled_views ? 'whiteboard'",
        "UPDATE governance_bundles
         SET bundle_config = jsonb_set(bundle_config, '{enabled_views}', (bundle_config -> 'enabled_views') - 'whiteboard')
         WHERE jsonb_typeof(bundle_config -> 'enabled_views') = 'array' AND bundle_config -> 'enabled_views' ? 'whiteboard'",
    ] {
        tx.query(statement).statement().await?;
    }
    for key in ["hidden_views", "tab_order", "labels"] {
        tx.query(
            "UPDATE projects
             SET view_config = jsonb_set(view_config, ARRAY[$1::text], (view_config -> $1::text) - 'whiteboard')
             WHERE jsonb_typeof(view_config -> $1::text) IN ('array', 'object')
               AND view_config -> $1::text ? 'whiteboard'",
        )
        .bind(key)
        .update()
        .await?;
    }
    Ok(())
}
