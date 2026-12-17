//! The writer holds the organization's NO KEY UPDATE lock, just like the link
//! API. Traverse hidden projects too, but return only whether the edge is safe.
use laravel::db;

use crate::models::{DependencyKind, Issue};

pub async fn closes_cycle(source: &Issue, target: &Issue, parent: bool) -> laravel::Result<bool> {
    closes_cycle_for_kind(source, target, parent, DependencyKind::Fs, None).await
}

pub async fn closes_cycle_for_kind(
    source: &Issue,
    target: &Issue,
    parent: bool,
    kind: DependencyKind,
    ignore_link_id: Option<u64>,
) -> laravel::Result<bool> {
    let org = source.organization_id as i64;
    let from = source.id as i64;
    let to = target.id as i64;
    let ignore_id = ignore_link_id.map_or(-1_i64, |id| id as i64);
    let src_finish = matches!(kind, DependencyKind::Fs | DependencyKind::Ff);
    let dst_finish = matches!(kind, DependencyKind::Ff | DependencyKind::Sf);
    // Two vertices per task: (id, false) = Start, (id, true) = Finish.
    // Supports all four CPM dependency kinds:
    //   FS: (src, true)  -> (dst, false)
    //   SS: (src, false) -> (dst, false)
    //   FF: (src, true)  -> (dst, true)
    //   SF: (src, false) -> (dst, true)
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
             SELECT l.source_issue_id,
                    (l.dependency_type IN ('fs', 'ff')),
                    l.target_issue_id,
                    (l.dependency_type IN ('ff', 'sf'))
               FROM issue_links l
               JOIN issues i ON i.id = l.source_issue_id AND i.organization_id = {org}
               WHERE l.link_type IN ('blocks', 'precedes') AND l.id <> {ignore_id}
         ), reachable(id, finish, goal, goal_finish) AS (
             (SELECT {to}::bigint, {dst_finish}, {from}::bigint, {src_finish} WHERE NOT {parent}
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
