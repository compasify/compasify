use laravel::db::Transaction;

/// Repairs PMO approval requests stored before their target was checked: a project of another
/// organization is dropped, a phase gate or budget request without a project takes the one of its
/// item, a phase gate request that points at no gate of its project is marked as orphaned, and a
/// gate with exactly one request is linked to it. Gate results stay as they are. Running it again
/// changes nothing.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let cleared = tx
        .query(
            "WITH foreign_project AS (
                 SELECT r.id, r.project_id
                 FROM approval_requests r
                 JOIN projects p ON p.id = r.project_id
                 WHERE r.entity_type IN ('issue', 'attachment', 'change_request', 'phase_gate', 'budget')
                   AND p.organization_id <> r.organization_id
             ), history AS (
                 INSERT INTO approval_events (approval_request_id, kind, payload)
                 SELECT id, 'migrated', jsonb_build_object('cleared_project_id', project_id)
                 FROM foreign_project
                 ORDER BY id
             )
             UPDATE approval_requests r
             SET project_id = NULL
             FROM foreign_project f
             WHERE r.id = f.id",
        )
        .update()
        .await?;

    // Access to these follows their project, so without one no reviewer could open them.
    let filled = tx
        .query(
            "WITH item_project AS (
                 SELECT r.id, s.project_id
                 FROM approval_requests r
                 JOIN project_lifecycle_stages s
                   ON s.id = r.entity_id AND s.organization_id = r.organization_id
                 WHERE r.entity_type = 'phase_gate' AND r.project_id IS NULL
                 UNION ALL
                 SELECT r.id, b.project_id
                 FROM approval_requests r
                 JOIN project_budgets b ON b.id = r.entity_id AND b.organization_id = r.organization_id
                 WHERE r.entity_type = 'budget' AND r.project_id IS NULL
             ), history AS (
                 INSERT INTO approval_events (approval_request_id, kind, payload)
                 SELECT id, 'migrated', jsonb_build_object('filled_project_id', project_id)
                 FROM item_project
                 ORDER BY id
             )
             UPDATE approval_requests r
             SET project_id = i.project_id
             FROM item_project i
             WHERE r.id = i.id",
        )
        .update()
        .await?;

    let orphaned = tx
        .query(
            "INSERT INTO approval_events (approval_request_id, kind, payload)
             SELECT r.id, 'migrated', jsonb_build_object('orphan', true)
             FROM approval_requests r
             WHERE r.entity_type = 'phase_gate'
               AND NOT EXISTS (
                   SELECT 1 FROM project_lifecycle_stages s
                   WHERE s.id = r.entity_id AND s.project_id = r.project_id
                     AND s.organization_id = r.organization_id AND s.is_gate)
               AND NOT EXISTS (
                   SELECT 1 FROM approval_events e
                   WHERE e.approval_request_id = r.id AND e.kind = 'migrated' AND e.payload->>'orphan' = 'true')
             ORDER BY r.id",
        )
        .update()
        .await?;

    let linked = tx
        .query(
            "UPDATE project_lifecycle_stages s
             SET approval_request_id = sole.request_id
             FROM (
                 SELECT entity_id AS stage_id, project_id, organization_id, MIN(id) AS request_id
                 FROM approval_requests
                 WHERE entity_type = 'phase_gate'
                 GROUP BY entity_id, project_id, organization_id
                 HAVING COUNT(*) = 1
             ) sole
             WHERE s.id = sole.stage_id AND s.project_id = sole.project_id
               AND s.organization_id = sole.organization_id AND s.is_gate
               AND s.approval_request_id IS NULL",
        )
        .update()
        .await?;

    tracing::info!(cleared, filled, orphaned, linked, "Repaired project approval links");
    Ok(())
}
