use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::{Project, Version, VersionSharingScope};

pub const MAX_PROJECT_TREE_DEPTH: usize = 8;

#[derive(Clone, Debug, Serialize)]
pub struct ProjectTreeRollupDto {
    pub project_id: u64,
    pub direct_issue_count: i64,
    pub rolled_up_issue_count: i64,
    pub direct_spent_minutes: i64,
    pub rolled_up_spent_minutes: i64,
    pub subproject_count: usize,
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

#[derive(db::FromRow)]
struct ProjectStatsRow {
    project_id: i64,
    issue_count: i64,
    spent_minutes: i64,
}

/// Validates assigning `parent_project_id` to a project (existing `project_id` or new).
/// Prevents cross-organization links, self-parenting, cycles, and depth > 8.
pub async fn validate_parent_project(
    organization_id: u64,
    project_id: Option<u64>,
    parent_project_id: u64,
) -> laravel::Result<Project> {
    if project_id == Some(parent_project_id) {
        invalid!(parent_project_id => "A project cannot be its own parent.");
    }
    let Some(parent) =
        Project::first_where(Project::id.eq(parent_project_id) & Project::organization_id.eq(organization_id)).await?
    else {
        invalid!(parent_project_id => "Parent project not found in this organization.");
    };

    let ancestors = ancestor_project_ids(parent.id).await?;
    if ancestors.len() + 1 >= MAX_PROJECT_TREE_DEPTH {
        invalid!(parent_project_id => "Maximum project hierarchy depth (8) exceeded.");
    }
    if let Some(pid) = project_id {
        if ancestors.contains(&pid) {
            invalid!(parent_project_id => "Cannot create a cycle in the project hierarchy.");
        }
        let descendants = descendant_project_ids(pid).await?;
        if descendants.contains(&parent.id) {
            invalid!(parent_project_id => "Cannot move a project under one of its own sub-projects.");
        }
    }

    Ok(parent)
}

/// Returns all ancestor project IDs above `project_id` (excluding `project_id`).
pub async fn ancestor_project_ids(project_id: u64) -> laravel::Result<Vec<u64>> {
    let pid = project_id as i64;
    let rows = db::query!(
        "WITH RECURSIVE anc AS (
            SELECT parent_project_id AS id, 1 AS depth, ARRAY[{pid}::bigint] AS visited
            FROM projects WHERE id = {pid} AND parent_project_id IS NOT NULL
            UNION ALL
            SELECT p.parent_project_id AS id, anc.depth + 1, anc.visited || anc.id
            FROM projects p
            JOIN anc ON p.id = anc.id
            WHERE p.parent_project_id IS NOT NULL
              AND anc.depth < 8
              AND NOT (p.parent_project_id = ANY(anc.visited))
        )
        SELECT id FROM anc WHERE id IS NOT NULL"
    )
    .select_as::<IdRow>()
    .await?;
    Ok(rows.into_iter().map(|r| r.id as u64).collect())
}

/// Returns all descendant project IDs below `project_id` (excluding `project_id`).
pub async fn descendant_project_ids(project_id: u64) -> laravel::Result<Vec<u64>> {
    let pid = project_id as i64;
    let rows = db::query!(
        "WITH RECURSIVE desc_tree AS (
            SELECT id, 1 AS depth, ARRAY[{pid}::bigint, id] AS visited
            FROM projects WHERE parent_project_id = {pid}
            UNION ALL
            SELECT p.id, desc_tree.depth + 1, desc_tree.visited || p.id
            FROM projects p
            JOIN desc_tree ON p.parent_project_id = desc_tree.id
            WHERE desc_tree.depth < 8
              AND NOT (p.id = ANY(desc_tree.visited))
        )
        SELECT id FROM desc_tree"
    )
    .select_as::<IdRow>()
    .await?;
    Ok(rows.into_iter().map(|r| r.id as u64).collect())
}

/// Returns all project IDs belonging to the same connected tree as `project_id` (including `project_id`).
pub async fn tree_project_ids(project_id: u64) -> laravel::Result<Vec<u64>> {
    let ancestors = ancestor_project_ids(project_id).await?;
    let root_id = ancestors.last().copied().unwrap_or(project_id);
    let mut all = vec![root_id];
    all.extend(descendant_project_ids(root_id).await?);
    all.sort_unstable();
    all.dedup();
    Ok(all)
}

/// Returns all `Version` rows usable by `project`, implementing all 5 Redmine
/// sharing scopes (`none`, `descendants`, `hierarchy`, `tree`, `system`).
pub async fn shared_versions_for_project(project: &Project) -> laravel::Result<Vec<Version>> {
    let (ancestors, descendants, tree) = tokio::try_join!(
        ancestor_project_ids(project.id),
        descendant_project_ids(project.id),
        tree_project_ids(project.id),
    )?;

    let ancestor_set: HashSet<u64> = ancestors.into_iter().collect();
    let descendant_set: HashSet<u64> = descendants.into_iter().collect();
    let tree_set: HashSet<u64> = tree.into_iter().collect();

    let org_id = project.organization_id as i64;
    let all_org_versions = db::query!(
        "SELECT v.* FROM versions v
         JOIN projects p ON p.id = v.project_id
         WHERE p.organization_id = {org_id}
         ORDER BY v.release_date ASC NULLS LAST, v.name ASC"
    )
    .select_as::<Version>()
    .await?;

    Ok(all_org_versions
        .into_iter()
        .filter(|v| {
            if v.project_id == project.id {
                return true;
            }
            match v.sharing_scope {
                VersionSharingScope::None => false,
                VersionSharingScope::Descendants => ancestor_set.contains(&v.project_id),
                VersionSharingScope::Hierarchy => {
                    ancestor_set.contains(&v.project_id) || descendant_set.contains(&v.project_id)
                }
                VersionSharingScope::Tree => tree_set.contains(&v.project_id),
                VersionSharingScope::System => true,
            }
        })
        .collect())
}

/// Computes direct and sub-project rolled-up issue counts & time spent for a set
/// of browsable projects in an organization.
pub async fn project_tree_rollups(
    organization_id: u64,
    projects: &[Project],
) -> laravel::Result<HashMap<u64, ProjectTreeRollupDto>> {
    if projects.is_empty() {
        return Ok(HashMap::new());
    }
    let org_id = organization_id as i64;
    let stats_rows = db::query!(
        "SELECT project_id, COUNT(*)::bigint AS issue_count,
                COALESCE(SUM(time_spent_minutes), 0)::bigint AS spent_minutes
         FROM issues
         WHERE organization_id = {org_id}
           AND deleted_at IS NULL
           AND archived_at IS NULL
         GROUP BY project_id"
    )
    .select_as::<ProjectStatsRow>()
    .await?;

    let direct: HashMap<u64, (i64, i64)> = stats_rows
        .into_iter()
        .map(|r| (r.project_id as u64, (r.issue_count, r.spent_minutes)))
        .collect();

    let mut children_map: HashMap<u64, Vec<u64>> = HashMap::new();
    let visible_set: HashSet<u64> = projects.iter().map(|p| p.id).collect();
    for p in projects {
        if let Some(parent_id) = p.parent_project_id
            && visible_set.contains(&parent_id)
        {
            children_map.entry(parent_id).or_default().push(p.id);
        }
    }

    let mut out = HashMap::with_capacity(projects.len());
    for p in projects {
        let mut stack = vec![p.id];
        let mut seen = HashSet::new();
        let mut total_issues = 0_i64;
        let mut total_spent = 0_i64;
        let mut sub_count = 0_usize;

        while let Some(cur) = stack.pop() {
            if !seen.insert(cur) {
                continue;
            }
            if cur != p.id {
                sub_count += 1;
            }
            if let Some(&(cnt, spent)) = direct.get(&cur) {
                total_issues += cnt;
                total_spent += spent;
            }
            if let Some(kids) = children_map.get(&cur) {
                for &k in kids {
                    stack.push(k);
                }
            }
        }
        let (dir_issues, dir_spent) = direct.get(&p.id).copied().unwrap_or((0, 0));
        out.insert(
            p.id,
            ProjectTreeRollupDto {
                project_id: p.id,
                direct_issue_count: dir_issues,
                rolled_up_issue_count: total_issues,
                direct_spent_minutes: dir_spent,
                rolled_up_spent_minutes: total_spent,
                subproject_count: sub_count,
            },
        );
    }

    Ok(out)
}
