use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use serde_json::json;

use crate::actions::issues::update::record_activity;
use crate::events::{BoardCardMoved, IssueCommented, IssueUpdated};
use crate::models::{
    Issue, IssuePolicy, Project, ProjectPermission, Sprint, SprintEvent, SprintEventType, SprintState, User,
};
use crate::services::permissions::PermissionService;
use crate::services::workflow_engine::{TransitionError, TransitionInput, TransitionTxOutcome, WorkflowEngine};
use crate::support::lexorank;

#[derive(db::FromRow)]
struct LockedIdRow {
    #[allow(dead_code)]
    id: i64,
}

#[derive(Debug, Default)]
pub struct ReorderIssueParams {
    pub target_sprint_id: Option<Option<u64>>,
    pub target_status_id: Option<u64>,
    pub prev_issue_id: Option<u64>,
    pub next_issue_id: Option<u64>,
    pub transition_input: Option<TransitionInput>,
}

pub async fn reorder_issues(
    project_id: u64,
    issue_ids: Vec<u64>,
    actor: &User,
    params: ReorderIssueParams,
) -> Result<Vec<Issue>, TransitionError> {
    let pid = project_id as i64;
    let outcomes = db::transaction(async |_| {
        Box::pin(async {
            let project = db::query!("SELECT * FROM projects WHERE id = {pid} FOR NO KEY UPDATE")
                .select_one_as::<Project>()
                .await?
                .ok_or(TransitionError::NotFound)?;

            // Lock issues in ID order even when the drag order differs.
            let locked_ids: Vec<i64> = db::table("issues")
                .filter(db::col("project_id").eq(pid) & db::col("id").is_in(issue_ids.iter().map(|&id| id as i64)))
                .order_by(db::col("id").asc())
                .lock_for_update()
                .pluck("id")
                .await?;
            if locked_ids.len() != issue_ids.len() {
                return Err(TransitionError::NotFound);
            }

            let mut outcomes = Vec::with_capacity(issue_ids.len());
            let mut params = params;
            for &id in &issue_ids {
                let outcome = reorder_issue_in_tx(&project, id, actor, &params, &issue_ids).await?;
                params.prev_issue_id = Some(id);
                outcomes.push(outcome);
            }
            if outcomes.len() > 1 {
                for (issue, _, _, _) in &mut outcomes {
                    issue.rank = Issue::find_or_fail(issue.id).await?.rank;
                }
            }
            Ok(outcomes)
        })
        .await
        .map_err(TransitionError::into_laravel_error)
    })
    .await
    .map_err(TransitionError::from_laravel_error)?;

    let mut issues = Vec::with_capacity(outcomes.len());
    let mut board_changed_issue = None;
    let mut rollup_issue_ids = Vec::new();
    for (issue, transition, sprint_changed, rank_changed) in outcomes {
        if transition.is_some() || sprint_changed || rank_changed {
            board_changed_issue.get_or_insert(issues.len());
        }
        if let Some(outcome) = &transition {
            rollup_issue_ids.extend(outcome.goal_rollup_issue_ids());
        }
        broadcast_move(&issue, actor.id, transition, sprint_changed).await;
        issues.push(issue);
    }
    if let Some(index) = board_changed_issue {
        let issue = &issues[index];
        let _ = broadcast::event(BoardCardMoved {
            project_id: issue.project_id,
            issue_id: issue.id,
            issue_key: issue.key.clone(),
            status_id: issue.status_id,
            sprint_id: issue.sprint_id,
            rank: issue.rank.clone(),
            actor_id: actor.id,
        })
        .to_others()
        .await;
    }
    if !rollup_issue_ids.is_empty() {
        db::after_commit(async move || {
            if let Err(error) = crate::actions::goals::rollup::recalculate_for_issue_ids_and_projects(
                &rollup_issue_ids,
                &[project_id],
            )
            .await
            {
                tracing::warn!(project_id, %error, "Could not recalculate goals after board transitions");
            }
            Ok(())
        })
        .await?;
    }
    Ok(issues)
}

async fn reorder_issue_in_tx(
    project: &Project,
    issue_id: u64,
    actor: &User,
    params: &ReorderIssueParams,
    moving_issue_ids: &[u64],
) -> Result<(Issue, Option<TransitionTxOutcome>, bool, bool), TransitionError> {
    let Some(mut locked_issue) =
        Issue::first_where(Issue::id.eq(issue_id) & Issue::project_id.eq(project.id) & Issue::archived_at.is_null())
            .await?
    else {
        return Err(TransitionError::NotFound);
    };
    let issue = &locked_issue;

    let view_access = IssuePolicy::view(actor, issue).await?;
    if view_access == Access::deny_as_not_found() {
        return Err(TransitionError::NotFound);
    }
    if view_access != Access::allow() {
        return Err(TransitionError::Forbidden(
            "You do not have permission to view this issue.".to_owned(),
        ));
    }

    let status_changes = params.target_status_id.is_some_and(|sid| sid != issue.status_id);
    let sprint_changes = params.target_sprint_id.is_some_and(|sid| sid != issue.sprint_id);

    // Later iterations use the previously moved issue as a server-generated anchor.
    for id in [params.prev_issue_id, params.next_issue_id]
        .into_iter()
        .flatten()
        .filter(|id| !moving_issue_ids.contains(id))
    {
        let Some(neighbor) =
            Issue::first_where(Issue::id.eq(id) & Issue::project_id.eq(project.id) & Issue::archived_at.is_null())
                .await?
        else {
            return Err(TransitionError::NotFound);
        };
        if IssuePolicy::view(actor, &neighbor).await? != Access::allow() {
            return Err(TransitionError::NotFound);
        }
    }

    if status_changes {
        let tr_access = IssuePolicy::transition(actor, issue).await?;
        if tr_access == Access::deny_as_not_found() {
            return Err(TransitionError::NotFound);
        }
        if tr_access != Access::allow() {
            return Err(TransitionError::Forbidden(
                "You do not have permission to transition issues in this project.".to_owned(),
            ));
        }
    }

    if sprint_changes {
        let sprint_access =
            PermissionService::authorize_project(actor, project, ProjectPermission::ManageSprints).await?;
        if sprint_access != Access::allow() {
            return Err(TransitionError::Forbidden(
                "You do not have permission to manage sprints in this project.".to_owned(),
            ));
        }
    }

    if !status_changes && !sprint_changes {
        let edit_access = IssuePolicy::update(actor, issue).await?;
        if edit_access == Access::deny_as_not_found() {
            return Err(TransitionError::NotFound);
        }
        if edit_access != Access::allow() {
            return Err(TransitionError::Forbidden(
                "You do not have permission to edit or reorder issues in this project.".to_owned(),
            ));
        }
    }

    let actor_id = actor.id;
    let project_id = project.id;

    // 1. Handle workflow transition if moving to a different status/column
    let mut transition_outcome: Option<TransitionTxOutcome> = None;
    if let Some(target_sid) = params.target_status_id
        && target_sid != locked_issue.status_id
    {
        let mut t_input = params.transition_input.clone().unwrap_or_default();
        if t_input.to_status_id.is_none() && t_input.transition_id.is_none() {
            t_input.to_status_id = Some(target_sid);
        }
        let outcome = WorkflowEngine::execute_transition_in_tx(locked_issue, actor, t_input).await?;
        locked_issue = outcome.issue.clone();
        transition_outcome = Some(outcome);
    }

    // 2. Handle sprint move if target_sprint_id is provided and changed
    let mut sprint_changed = false;
    if let Some(next_sprint_opt) = params.target_sprint_id
        && next_sprint_opt != locked_issue.sprint_id
    {
        let new_sprint_name = if let Some(sid) = next_sprint_opt {
            let Some(sp) = Sprint::first_where(Sprint::id.eq(sid) & Sprint::project_id.eq(project.id)).await? else {
                return Err(TransitionError::Validation {
                    message: "Target sprint not found in this project.".to_owned(),
                    requires_screen: false,
                    requires_comment: false,
                    missing_fields: Vec::new(),
                    transition_fields: Vec::new(),
                });
            };
            if sp.state == SprintState::Closed {
                return Err(TransitionError::Validation {
                    message: "Cannot move issues into a closed sprint.".to_owned(),
                    requires_screen: false,
                    requires_comment: false,
                    missing_fields: Vec::new(),
                    transition_fields: Vec::new(),
                });
            }
            Some(sp.name)
        } else {
            None
        };

        let old_sprint_id = locked_issue.sprint_id;
        let old_sprint_name = match old_sprint_id {
            Some(id) => Sprint::find(id).await?.map(|s| s.name),
            None => None,
        };
        let now = laravel::now();

        update!(locked_issue {
            sprint_id: next_sprint_opt,
        })
        .await?;

        if let Some(old_sid) = old_sprint_id {
            create!(SprintEvent {
                sprint_id: old_sid,
                issue_id: locked_issue.id,
                event_type: SprintEventType::Removed,
                story_points: locked_issue.story_points,
                occurred_at: &now,
            })
            .await?;
        }
        if let Some(new_sid) = next_sprint_opt {
            create!(SprintEvent {
                sprint_id: new_sid,
                issue_id: locked_issue.id,
                event_type: SprintEventType::Added,
                story_points: locked_issue.story_points,
                occurred_at: &now,
            })
            .await?;
        }

        record_activity(
            locked_issue.id,
            actor_id,
            "sprint_id",
            old_sprint_id.map(|id| json!(id)),
            next_sprint_opt.map(|id| json!(id)),
            old_sprint_name,
            new_sprint_name,
        )
        .await?;

        sprint_changed = true;
    }

    // 3. Recompute LexoRank when neighbor IDs are supplied
    let mut rank_changed = false;
    if params.prev_issue_id.is_some() || params.next_issue_id.is_some() {
        let mut computed = compute_rank_between_in_tx(&locked_issue, params, moving_issue_ids).await?;

        if computed.is_err() {
            rebalance_project_ranks_in_tx(project_id).await?;
            rank_changed = true;
            locked_issue = Issue::find_or_fail(locked_issue.id).await?;
            computed = compute_rank_between_in_tx(&locked_issue, params, moving_issue_ids).await?;
        }

        let next_rank = match computed {
            Ok(r) => r,
            Err(_) => {
                return Err(TransitionError::Validation {
                    message: "Neighbor rank bounds are equal or inverted.".to_owned(),
                    requires_screen: false,
                    requires_comment: false,
                    missing_fields: Vec::new(),
                    transition_fields: Vec::new(),
                });
            }
        };

        if next_rank != locked_issue.rank {
            update!(locked_issue { rank: &next_rank }).await?;
            rank_changed = true;

            if lexorank::needs_rebalance(&locked_issue.rank) {
                rebalance_project_ranks_in_tx(project_id).await?;
                locked_issue = Issue::find_or_fail(locked_issue.id).await?;
            }
        }
    }

    Ok((locked_issue, transition_outcome, sprint_changed, rank_changed))
}

async fn broadcast_move(
    final_issue: &Issue,
    actor_id: u64,
    transition_outcome: Option<TransitionTxOutcome>,
    sprint_changed: bool,
) {
    if let Some(ref outcome) = transition_outcome {
        if !outcome.updated_fields.is_empty() {
            let _ = broadcast::event(IssueUpdated {
                issue_id: final_issue.id,
                organization_id: final_issue.organization_id,
                project_id: final_issue.project_id,
                issue_key: final_issue.key.clone(),
                actor_id,
                updated_fields: outcome.updated_fields.clone(),
                description_version: final_issue.description_version,
                assignee_changed: outcome.assignee_changed,
                mentioned_user_ids: Vec::new(),
                mentioned_team_ids: Vec::new(),
                automation_depth: 0,
            })
            .to_others()
            .await;
        }
        if let Some(cid) = outcome.created_comment_id {
            let excerpt = outcome
                .comment_excerpt
                .clone()
                .unwrap_or_else(|| "Transition comment".to_owned());
            let _ = broadcast::event(IssueCommented {
                issue_id: final_issue.id,
                comment_id: cid,
                organization_id: final_issue.organization_id,
                project_id: final_issue.project_id,
                issue_key: final_issue.key.clone(),
                actor_id,
                excerpt,
                mentioned_user_ids: Vec::new(),
                mentioned_team_ids: Vec::new(),
                automation_depth: 0,
            })
            .to_others()
            .await;
        }
    }

    if sprint_changed {
        let _ = broadcast::event(IssueUpdated {
            issue_id: final_issue.id,
            organization_id: final_issue.organization_id,
            project_id: final_issue.project_id,
            issue_key: final_issue.key.clone(),
            actor_id,
            updated_fields: vec!["sprint_id".to_owned()],
            description_version: final_issue.description_version,
            assignee_changed: false,
            mentioned_user_ids: Vec::new(),
            mentioned_team_ids: Vec::new(),
            automation_depth: 0,
        })
        .to_others()
        .await;
    }
}

async fn compute_rank_between_in_tx(
    moving_issue: &Issue,
    params: &ReorderIssueParams,
    moving_issue_ids: &[u64],
) -> laravel::Result<Result<String, lexorank::RankNeedsRebalance>> {
    let project_id = moving_issue.project_id;
    let mut prev_rank = if let Some(pid) = params.prev_issue_id
        && pid != moving_issue.id
    {
        Issue::first_where(Issue::id.eq(pid) & Issue::project_id.eq(project_id))
            .await?
            .map(|i| i.rank)
    } else {
        None
    };
    let mut next_rank = if let Some(nid) = params.next_issue_id
        && nid != moving_issue.id
    {
        Issue::first_where(Issue::id.eq(nid) & Issue::project_id.eq(project_id))
            .await?
            .map(|i| i.rank)
    } else {
        None
    };
    // Visible anchors can still bracket ranks inserted by a previous request or
    // hidden by the board's filters. Allocate within the first unoccupied gap.
    let other_issues = Issue::project_id.eq(project_id) & Issue::id.is_not_in(moving_issue_ids);
    for (anchor_id, rank) in [(params.prev_issue_id, &prev_rank), (params.next_issue_id, &next_rank)] {
        if let (Some(anchor_id), Some(rank)) = (anchor_id, rank)
            && Issue::query()
                .filter(other_issues.clone() & Issue::id.ne(anchor_id) & Issue::rank.eq(rank))
                .exists()
                .await?
        {
            return Ok(Err(lexorank::RankNeedsRebalance));
        }
    }
    if let Some(ref lower) = prev_rank {
        if next_rank.as_ref().is_some_and(|upper| upper <= lower) {
            return Ok(Err(lexorank::RankNeedsRebalance));
        }
        if let Some(closest) = Issue::query()
            .filter(other_issues & Issue::rank.gt(lower))
            .order_by(Issue::rank.asc())
            .first()
            .await?
            && next_rank.as_ref().is_none_or(|upper| closest.rank < *upper)
        {
            next_rank = Some(closest.rank);
        }
    } else if let Some(ref upper) = next_rank {
        prev_rank = Issue::query()
            .filter(other_issues & Issue::rank.lt(upper))
            .order_by(Issue::rank.desc())
            .first()
            .await?
            .map(|issue| issue.rank);
    } else {
        return Ok(Ok(moving_issue.rank.clone()));
    }

    let rank = lexorank::try_between(prev_rank.as_deref(), next_rank.as_deref()).and_then(|rank| {
        if prev_rank.as_ref().is_some_and(|lower| rank <= *lower)
            || next_rank.as_ref().is_some_and(|upper| rank >= *upper)
        {
            Err(lexorank::RankNeedsRebalance)
        } else {
            Ok(rank)
        }
    });
    Ok(rank)
}

async fn rebalance_project_ranks_in_tx(project_id: u64) -> laravel::Result<()> {
    let pid_i64 = project_id as i64;
    // A bulk writer may hold an issue while waiting on one already locked by this move.
    let locked_ids =
        db::query!("SELECT id FROM issues WHERE project_id = {pid_i64} ORDER BY id ASC FOR UPDATE SKIP LOCKED")
            .select_as::<LockedIdRow>()
            .await?;

    let mut issues = Issue::query()
        .filter(Issue::project_id.eq(project_id))
        .order_by(Issue::rank.asc())
        .order_by(Issue::id.asc())
        .get()
        .await?;
    if locked_ids.len() != issues.len() {
        return Err(laravel::abort_with(
            409,
            "Issue ranks could not be rebalanced. Refresh and retry.",
        ));
    }
    let ranks = lexorank::rebalance(issues.len());
    for (iss, new_rank) in issues.iter_mut().zip(ranks.iter()) {
        update!(iss { rank: new_rank }).await?;
    }
    Ok(())
}
