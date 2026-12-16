use std::collections::{BTreeSet, HashSet};

use laravel::db;
use laravel::model::update;

use crate::models::{Goal, GoalEntityType, GoalLink, Issue, KeyResult, KeyResultMetricType, Project, StatusCategory};

#[derive(db::FromRow)]
struct IssueDoneStatsRow {
    total_count: i64,
    done_count: i64,
}

#[derive(db::FromRow)]
struct ParentIdsRow {
    parent_id: Option<i64>,
    epic_id: Option<i64>,
}

pub fn round_one_decimal(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    (value.clamp(0.0, 100.0) * 10.0).round() / 10.0
}

pub async fn compute_entity_progress(entity_type: GoalEntityType, entity_id: u64) -> laravel::Result<f64> {
    match entity_type {
        GoalEntityType::Project => {
            let Some(project) = Project::find(entity_id).await? else {
                return Ok(0.0);
            };
            if project.archived_at.is_some() {
                return Ok(0.0);
            }
            let pid = project.id as i64;
            let row = db::query!(
                "SELECT
                    COUNT(*)::bigint AS total_count,
                    COUNT(*) FILTER (WHERE s.category = 'done')::bigint AS done_count
                 FROM issues i
                 INNER JOIN statuses s ON s.id = i.status_id
                 WHERE i.project_id = {pid} AND i.archived_at IS NULL"
            )
            .select_as::<IssueDoneStatsRow>()
            .await?
            .into_iter()
            .next();

            let Some(stats) = row else {
                return Ok(0.0);
            };
            if stats.total_count <= 0 {
                return Ok(0.0);
            }
            Ok(round_one_decimal(
                (stats.done_count as f64 / stats.total_count as f64) * 100.0,
            ))
        }
        GoalEntityType::Epic | GoalEntityType::Issue => {
            let Some(issue) = Issue::query()
                .filter(Issue::id.eq(entity_id))
                .with((Issue::issue_type, Issue::status))
                .first()
                .await?
            else {
                return Ok(0.0);
            };
            if issue.archived_at.is_some() {
                return Ok(0.0);
            }

            let iid = issue.id as i64;
            let is_epic = entity_type == GoalEntityType::Epic || issue.issue_type.hierarchy_level >= 2;

            let row = if is_epic {
                db::query!(
                    "SELECT
                        COUNT(*)::bigint AS total_count,
                        COUNT(*) FILTER (WHERE s.category = 'done')::bigint AS done_count
                     FROM issues i
                     INNER JOIN statuses s ON s.id = i.status_id
                     WHERE i.archived_at IS NULL
                       AND i.id <> {iid}
                       AND (i.epic_id = {iid} OR i.parent_id = {iid})"
                )
                .select_as::<IssueDoneStatsRow>()
                .await?
                .into_iter()
                .next()
            } else {
                db::query!(
                    "SELECT
                        COUNT(*)::bigint AS total_count,
                        COUNT(*) FILTER (WHERE s.category = 'done')::bigint AS done_count
                     FROM issues i
                     INNER JOIN statuses s ON s.id = i.status_id
                     WHERE i.archived_at IS NULL
                       AND i.id <> {iid}
                       AND i.parent_id = {iid}"
                )
                .select_as::<IssueDoneStatsRow>()
                .await?
                .into_iter()
                .next()
            };

            if let Some(stats) = row
                && stats.total_count > 0
            {
                return Ok(round_one_decimal(
                    (stats.done_count as f64 / stats.total_count as f64) * 100.0,
                ));
            }

            Ok(if issue.status.category == StatusCategory::Done {
                100.0
            } else {
                0.0
            })
        }
    }
}

pub fn compute_manual_kr_progress(kr: &KeyResult) -> f64 {
    match kr.metric_type {
        KeyResultMetricType::Boolean => {
            if kr.current_value >= 1.0 {
                100.0
            } else {
                0.0
            }
        }
        KeyResultMetricType::Percentage | KeyResultMetricType::Number | KeyResultMetricType::Currency => {
            let span = kr.target_value - kr.start_value;
            if span.abs() < f64::EPSILON {
                if kr.current_value >= kr.target_value {
                    100.0
                } else {
                    0.0
                }
            } else {
                round_one_decimal(((kr.current_value - kr.start_value) / span) * 100.0)
            }
        }
    }
}

async fn recalculate_key_result(mut kr: KeyResult) -> laravel::Result<KeyResult> {
    let links = GoalLink::query()
        .filter(GoalLink::key_result_id.eq(kr.id))
        .get()
        .await?;

    let (next_current, next_progress) = if kr.auto_calculate && !links.is_empty() {
        let mut sum = 0.0_f64;
        for link in &links {
            sum += compute_entity_progress(link.entity_type, link.entity_id).await?;
        }
        let progress = round_one_decimal(sum / links.len() as f64);
        let current = kr.start_value + (kr.target_value - kr.start_value) * (progress / 100.0);
        (current, progress)
    } else {
        (kr.current_value, compute_manual_kr_progress(&kr))
    };

    let now = laravel::now();
    update!(kr {
        current_value: next_current,
        progress_percent: next_progress,
        updated_at: now,
    })
    .await?;

    Ok(kr)
}

pub async fn recalculate_goal(goal_id: u64) -> laravel::Result<Option<Goal>> {
    let mut visited = HashSet::new();
    let mut current_id = Some(goal_id);
    let mut primary_goal: Option<Goal> = None;

    while let Some(gid) = current_id {
        if !visited.insert(gid) {
            break;
        }
        let Some(mut goal) = Goal::find(gid).await? else {
            break;
        };

        let key_results = KeyResult::query()
            .filter(KeyResult::goal_id.eq(goal.id))
            .order_by(KeyResult::position.asc())
            .order_by(KeyResult::id.asc())
            .get()
            .await?;

        let mut updated_krs = Vec::with_capacity(key_results.len());
        for kr in key_results {
            updated_krs.push(recalculate_key_result(kr).await?);
        }

        if goal.auto_calculate {
            let direct_links = GoalLink::query()
                .filter(GoalLink::goal_id.eq(goal.id) & GoalLink::key_result_id.is_null())
                .get()
                .await?;

            let child_goals = Goal::query().filter(Goal::parent_goal_id.eq(goal.id)).get().await?;

            let mut weighted_sum = 0.0_f64;
            let mut total_weight = 0.0_f64;

            for kr in &updated_krs {
                let w = kr.weight.max(0.01);
                weighted_sum += kr.progress_percent * w;
                total_weight += w;
            }

            for link in &direct_links {
                let p = compute_entity_progress(link.entity_type, link.entity_id).await?;
                weighted_sum += p;
                total_weight += 1.0;
            }

            for child in &child_goals {
                weighted_sum += child.progress_percent;
                total_weight += 1.0;
            }

            let progress = if total_weight > 0.0 {
                round_one_decimal(weighted_sum / total_weight)
            } else {
                0.0
            };
            let current_value = goal.target_value * (progress / 100.0);
            let now = laravel::now();

            update!(goal {
                progress_percent: progress,
                current_value: current_value,
                updated_at: now,
            })
            .await?;
        }

        let next_parent = goal.parent_goal_id;
        if primary_goal.is_none() {
            primary_goal = Some(goal);
        }
        current_id = next_parent;
    }

    Ok(primary_goal)
}

async fn collect_ancestor_issue_ids(seed_ids: &[u64]) -> laravel::Result<Vec<u64>> {
    let mut visited = HashSet::new();
    let mut frontier: Vec<u64> = Vec::new();
    for &id in seed_ids {
        if visited.insert(id) {
            frontier.push(id);
        }
    }

    let mut depth = 0_usize;
    while !frontier.is_empty() && depth < 16 {
        depth += 1;
        let mut placeholders = Vec::with_capacity(frontier.len());
        for idx in 1..=frontier.len() {
            placeholders.push(format!("${idx}"));
        }
        let sql = format!(
            "SELECT parent_id, epic_id FROM issues WHERE id IN ({})",
            placeholders.join(", ")
        );
        let mut query = db::default_connection()?.query(laravel::db::AssertSqlSafe(sql));
        for &id in &frontier {
            query = query.bind(id as i64);
        }
        let rows = query.select_as::<ParentIdsRow>().await?;

        let mut next_frontier = Vec::new();
        for row in rows {
            if let Some(pid) = row.parent_id.filter(|v| *v > 0).map(|v| v as u64)
                && visited.insert(pid)
            {
                next_frontier.push(pid);
            }
            if let Some(eid) = row.epic_id.filter(|v| *v > 0).map(|v| v as u64)
                && visited.insert(eid)
            {
                next_frontier.push(eid);
            }
        }
        frontier = next_frontier;
    }

    Ok(visited.into_iter().collect())
}

pub async fn recalculate_for_issue(issue: &Issue) -> laravel::Result<()> {
    let mut seeds = vec![issue.id];
    if let Some(pid) = issue.parent_id {
        seeds.push(pid);
    }
    if let Some(eid) = issue.epic_id {
        seeds.push(eid);
    }
    let expanded = collect_ancestor_issue_ids(&seeds).await?;
    recalculate_for_issue_ids_and_projects(&expanded, &[issue.project_id]).await
}

pub async fn recalculate_for_project(project_id: u64) -> laravel::Result<()> {
    recalculate_for_issue_ids_and_projects(&[], &[project_id]).await
}

pub async fn recalculate_for_issue_ids_and_projects(issue_ids: &[u64], project_ids: &[u64]) -> laravel::Result<()> {
    let mut goal_ids = BTreeSet::new();

    if !issue_ids.is_empty() {
        let expanded = collect_ancestor_issue_ids(issue_ids).await?;
        let links = GoalLink::query()
            .filter(
                (GoalLink::entity_type.eq(GoalEntityType::Issue) | GoalLink::entity_type.eq(GoalEntityType::Epic))
                    & GoalLink::entity_id.is_in(expanded),
            )
            .pluck(GoalLink::goal_id)
            .await?;
        goal_ids.extend(links);
    }

    if !project_ids.is_empty() {
        let unique_projects: Vec<u64> = project_ids
            .iter()
            .copied()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let links = GoalLink::query()
            .filter(GoalLink::entity_type.eq(GoalEntityType::Project) & GoalLink::entity_id.is_in(unique_projects))
            .pluck(GoalLink::goal_id)
            .await?;
        goal_ids.extend(links);
    }

    for gid in goal_ids {
        recalculate_goal(gid).await?;
    }

    Ok(())
}

pub async fn recalculate_goal_ids(goal_ids: &[u64]) -> laravel::Result<()> {
    let unique: BTreeSet<u64> = goal_ids.iter().copied().collect();
    for gid in unique {
        recalculate_goal(gid).await?;
    }
    Ok(())
}

pub async fn cleanup_links_for_issues(issue_ids: &[u64]) -> laravel::Result<Vec<u64>> {
    if issue_ids.is_empty() {
        return Ok(Vec::new());
    }
    let unique: Vec<u64> = issue_ids.iter().copied().collect::<HashSet<_>>().into_iter().collect();
    let links = GoalLink::query()
        .filter(
            (GoalLink::entity_type.eq(GoalEntityType::Issue) | GoalLink::entity_type.eq(GoalEntityType::Epic))
                & GoalLink::entity_id.is_in(&unique),
        )
        .get()
        .await?;

    let mut affected_goals = BTreeSet::new();
    for link in links {
        affected_goals.insert(link.goal_id);
        link.delete().await?;
    }

    Ok(affected_goals.into_iter().collect())
}

pub async fn cleanup_links_for_project(project_id: u64, issue_ids: &[u64]) -> laravel::Result<Vec<u64>> {
    let mut affected_goals: BTreeSet<u64> = cleanup_links_for_issues(issue_ids).await?.into_iter().collect();

    let project_links = GoalLink::query()
        .filter(GoalLink::entity_type.eq(GoalEntityType::Project) & GoalLink::entity_id.eq(project_id))
        .get()
        .await?;
    for link in project_links {
        affected_goals.insert(link.goal_id);
        link.delete().await?;
    }

    Ok(affected_goals.into_iter().collect())
}
