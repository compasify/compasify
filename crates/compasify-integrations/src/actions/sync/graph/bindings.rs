use std::collections::{BTreeMap, BTreeSet};

use laravel::{abort_unless, db, prelude::*};
use sync_redmine::graph::Manifest;

use super::{Bindings, Context, Evidence, Ids, Placement};
use crate::models::{Organization, OrganizationPolicy, Project, ProjectPolicy, User};
use crate::services::workflow_engine::WorkflowEngine;

fn coverage(map: &Ids, ids: impl Iterator<Item = i64>, partial: bool) -> laravel::Result<()> {
    let known = ids.collect::<BTreeSet<_>>();
    abort_unless(
        (partial || map.len() == known.len())
            && map.keys().all(|k| known.contains(k))
            && map.values().all(|v| *v > 0)
            && map.values().collect::<BTreeSet<_>>().len() == map.len(),
        422,
    )
}

/// Validate an explicit dry-run mapping. Source roles are never translated into
/// grants: a membership maps to existing grants only, with exact group membership.
pub(super) async fn check(
    ctx: &Context,
    m: &Manifest,
    map: &Bindings,
) -> laravel::Result<(Vec<Evidence>, BTreeMap<i64, Vec<i64>>)> {
    let org = ctx.org;
    let actor = User::find_or_fail(ctx.actor as u64).await?;
    let organization = Organization::find_or_fail(org as u64).await?;
    actor
        .authorize(OrganizationPolicy::manage_schemes, &organization)
        .await?;
    let mut evidence = vec![];
    coverage(&ctx.projects, m.projects.iter().map(|p| p.id), false)?;
    coverage(&ctx.users, m.users.iter().map(|p| p.id), true)?;
    coverage(&map.groups, m.groups.iter().map(|p| p.id), false)?;
    coverage(&map.categories, m.categories.iter().map(|p| p.id), false)?;
    for p in m.ordered_projects().map_err(|_| laravel::abort(422))? {
        let id = ctx.projects[&p.id];
        let version = db::query!(
            "SELECT md5((to_jsonb(p)-'issue_counter')::text) FROM projects p
            WHERE p.id={id} AND p.organization_id={org} AND p.archived_at IS NULL FOR UPDATE"
        )
        .scalar::<String>()
        .await?
        .or_abort(422)?;
        let project = Project::find_or_fail(id as u64).await?;
        actor.authorize(ProjectPolicy::administer, &project).await?;
        actor.authorize(ProjectPolicy::browse, &project).await?;
        actor.authorize(ProjectPolicy::create_issues, &project).await?;
        evidence.push(ctx.evidence("project", p.id, p, "project", id, version));
    }
    for (kind, labels, bindings, target) in [
        ("tracker", &m.trackers, &map.trackers, "issue_type"),
        ("status", &m.statuses, &map.statuses, "status"),
        ("priority", &m.priorities, &map.priorities, "priority"),
        ("role", &m.roles, &map.roles, "project_role"),
    ] {
        coverage(bindings, labels.iter().map(|p| p.id), false)?;
        for item in labels {
            let id = bindings[&item.id];
            let version=match kind {
                "tracker"=>db::query!("SELECT md5(to_jsonb(t)::text) FROM issue_types t WHERE organization_id={org}
                    AND id={id} AND NOT is_subtask AND hierarchy_level>0 FOR SHARE").scalar::<String>().await?,
                "status"=>db::query!("SELECT md5(to_jsonb(s)::text) FROM statuses s WHERE organization_id={org}
                    AND id={id} FOR SHARE").scalar::<String>().await?,
                "priority"=>db::query!("SELECT md5(to_jsonb(q)::text) FROM priorities q WHERE organization_id={org}
                    AND id={id} FOR SHARE").scalar::<String>().await?,
                _=>db::query!("SELECT md5(to_jsonb(r)::text) FROM project_roles r WHERE organization_id={org}
                    AND id={id} AND name IN ('Viewers','Developers') AND is_system AND NOT EXISTS
                        (SELECT 1 FROM permission_scheme_grants g WHERE g.grantee_type='project_role' AND g.grantee_id=r.id
                            AND g.permission='administer_projects') FOR SHARE OF r").scalar::<String>().await?
            }.or_abort(422)?;
            evidence.push(ctx.evidence(kind, item.id, item, target, id, version));
        }
    }
    for n in &m.users {
        if let Some(&id) = ctx.users.get(&n.id) {
            let version=db::query!("SELECT md5(m.id::text || ':' || m.role) FROM users u JOIN organization_members m ON m.user_id=u.id
                WHERE u.id={id} AND m.organization_id={org} AND u.suspended_at IS NULL AND u.auth_source<>'agent' FOR SHARE OF u,m")
                .scalar::<String>().await?.or_abort(403)?;
            evidence.push(ctx.evidence("user", n.id, n, "user", id, version));
        }
    }
    for g in &m.groups {
        let id = map.groups[&g.id];
        let version = db::query!(
            "SELECT md5(to_jsonb(g)::text) FROM groups g WHERE organization_id={org}
            AND id={id} AND NOT is_system FOR UPDATE"
        )
        .scalar::<String>()
        .await?
        .or_abort(403)?;
        #[derive(db::FromRow)]
        struct Member {
            user_id: i64,
        }
        let members = db::query!("SELECT user_id FROM group_members WHERE group_id={id} FOR SHARE")
            .select_as::<Member>()
            .await?
            .into_iter()
            .map(|r| r.user_id)
            .collect::<BTreeSet<_>>();
        let expected = g
            .user_ids
            .iter()
            .map(|id| ctx.users.get(id).copied().or_abort(422))
            .collect::<laravel::Result<BTreeSet<_>>>()?;
        abort_unless(members == expected, 409)?;
        evidence.push(ctx.evidence("group", g.id, g, "group", id, version));
    }
    let mut memberships = BTreeMap::new();
    for row in &m.memberships {
        let project = ctx.projects[&row.project_id];
        let (kind, subject) = match (row.user_id, row.group_id) {
            (Some(u), None) => ("user", ctx.users.get(&u).copied().or_abort(422)?),
            (None, Some(g)) => ("group", map.groups[&g]),
            _ => return Err(laravel::abort(422)),
        };
        let mut grants = vec![];
        for role in &row.role_ids {
            let role = map.roles[role];
            grants.push(
                db::query!(
                    "SELECT id FROM project_role_assignments WHERE project_id={project} AND project_role_id={role}
                AND subject_type={kind} AND subject_id={subject} FOR SHARE"
                )
                .scalar::<i64>()
                .await?
                .or_abort(403)?,
            );
        }
        memberships.insert(row.id, grants);
    }
    abort_unless(map.versions.len() == m.versions.len(), 422)?;
    for row in &m.versions {
        let project = ctx.projects[&row.project_id];
        let (kind, id, version) = match map.versions.get(&row.id).copied().or_abort(422)? {
            Placement::Release(id) => (
                "version",
                id,
                db::query!(
                    "SELECT md5(to_jsonb(v)::text) FROM versions v
                WHERE id={id} AND project_id={project} FOR SHARE"
                )
                .scalar::<String>()
                .await?,
            ),
            Placement::Sprint(id) => {
                let p = Project::find_or_fail(project as u64).await?;
                actor.authorize(ProjectPolicy::manage_sprints, &p).await?;
                (
                    "sprint",
                    id,
                    db::query!(
                        "SELECT md5(to_jsonb(s)::text) FROM sprints s
                    WHERE id={id} AND project_id={project} AND state<>'closed' FOR SHARE"
                    )
                    .scalar::<String>()
                    .await?,
                )
            }
        };
        evidence.push(ctx.evidence("version", row.id, row, kind, id, version.or_abort(422)?));
    }
    for row in &m.categories {
        let project = ctx.projects[&row.project_id];
        let id = map.categories[&row.id];
        let version = db::query!(
            "SELECT md5(to_jsonb(c)::text) FROM components c
            WHERE id={id} AND project_id={project} FOR SHARE"
        )
        .scalar::<String>()
        .await?
        .or_abort(422)?;
        evidence.push(ctx.evidence("category", row.id, row, "component", id, version));
    }
    for issue in &m.issues {
        let project = Project::find_or_fail(ctx.projects[&issue.project_id] as u64).await?;
        let tracker = map.trackers[&issue.tracker_id] as u64;
        let status = map.statuses[&issue.status_id] as u64;
        abort_unless(project.allows_issue_type(tracker), 422)?;
        let (initial, reachable) = WorkflowEngine::creation_statuses(&project, tracker, true).await?;
        if initial != status {
            actor.authorize(ProjectPolicy::transition_issues, &project).await?;
            abort_unless(reachable.contains(&status), 422)?;
        }
        if !issue.watchers.is_empty() {
            actor.authorize(ProjectPolicy::manage_watchers, &project).await?;
        }
        for source in issue.watchers.iter().copied().chain(issue.assigned_to_id) {
            let id = ctx.users.get(&source).copied().or_abort(422)?;
            let user = User::find_or_fail(id as u64).await?;
            user.authorize(ProjectPolicy::browse, &project).await?;
            if issue.assigned_to_id == Some(source) {
                actor.authorize(ProjectPolicy::assign_issues, &project).await?;
                user.authorize(ProjectPolicy::assignable_user, &project).await?;
            }
        }
    }
    Ok((evidence, memberships))
}
