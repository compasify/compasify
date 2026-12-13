//! The writer holds the organization's NO KEY UPDATE lock, just like the link
//! API. Traverse hidden projects too, but return only whether the edge is safe.
use laravel::db;

use crate::models::Issue;

pub(crate) async fn closes_cycle(source: &Issue, target: &Issue, parent: bool) -> laravel::Result<bool> {
    let org = source.organization_id as i64;
    let from = source.id as i64;
    let to = target.id as i64;
    // Two vertices per task. A summary gates its children at start and rolls
    // them up at finish. A simple task-ID walk would wrongly reject siblings
    // linked in sequence, or miss cycles through summary tasks. UNION terminates
    // even if the destination already contains an unrelated cycle.
    db::query!(
        "WITH RECURSIVE arcs(src, finish, dst, at_finish) AS NOT MATERIALIZED (
             SELECT id, false, id, true FROM issues WHERE organization_id = {org}
             UNION ALL
             SELECT COALESCE(parent_id,epic_id), false, id, false FROM issues
               WHERE organization_id = {org} AND COALESCE(parent_id,epic_id) IS NOT NULL
             UNION ALL
             SELECT id, true, COALESCE(parent_id,epic_id), true FROM issues
               WHERE organization_id = {org} AND COALESCE(parent_id,epic_id) IS NOT NULL
             UNION ALL
             SELECT l.source_issue_id, true, l.target_issue_id, false FROM issue_links l
               JOIN issues i ON i.id = l.source_issue_id AND i.organization_id = {org}
               WHERE l.link_type IN ('blocks', 'precedes')
         ), reachable(id, finish, goal, goal_finish) AS (
             (SELECT {to}::bigint, false, {from}::bigint, true WHERE NOT {parent}
              UNION ALL SELECT {from}::bigint, false, {to}::bigint, false WHERE {parent}
              UNION ALL SELECT {to}::bigint, true, {from}::bigint, true WHERE {parent})
             UNION
             SELECT a.dst, a.at_finish, r.goal, r.goal_finish FROM reachable r
               JOIN arcs a ON a.src = r.id AND a.finish = r.finish
               JOIN issues i ON i.id = a.dst AND i.organization_id = {org}
         ) SELECT EXISTS (SELECT 1 FROM reachable WHERE id = goal AND finish = goal_finish)"
    )
    .scalar::<bool>()
    .await?
    .ok_or_else(|| laravel::abort(500))
}
