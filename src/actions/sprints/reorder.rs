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

pub async fn reorder_issue(issue: Issue, actor: &User, params: ReorderIssueParams) -> Result<Issue, TransitionError> {
    Box::pin(reorder_issue_inner(issue, actor, params)).await
}

async fn reorder_issue_inner(issue: Issue, actor: &User, params: ReorderIssueParams) -> Result<Issue, TransitionError> {
    let Some(project) = Project::find(issue.project_id).await? else {
        return Err(TransitionError::NotFound);
    };

    let view_access = IssuePolicy::view(actor, &issue).await?;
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

    if status_changes {
        let tr_access = IssuePolicy::transition(actor, &issue).await?;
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
            PermissionService::authorize_project(actor, &project, ProjectPermission::ManageSprints).await?;
        if sprint_access != Access::allow() {
            return Err(TransitionError::Forbidden(
                "You do not have permission to manage sprints in this project.".to_owned(),
            ));
        }
    }

    if !status_changes && !sprint_changes {
        let edit_access = IssuePolicy::update(actor, &issue).await?;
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
    let issue_id = issue.id;
    let pid_i64 = project_id as i64;
    let iid_i64 = issue_id as i64;

    let (final_issue, transition_outcome, sprint_changed, rank_changed) = db::transaction(async |_| {
        Box::pin(async {
            // Lock project row first to serialize rank/rebalance operations without deadlocks
            db::query!("SELECT id FROM projects WHERE id = {pid_i64} FOR UPDATE")
                .select_as::<LockedIdRow>()
                .await?;
            db::query!("SELECT id FROM issues WHERE id = {iid_i64} FOR UPDATE")
                .select_as::<LockedIdRow>()
                .await?;

            let Some(mut locked_issue) = Issue::find(issue_id).await? else {
                return Err(TransitionError::NotFound);
            };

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
                let sprint_access =
                    PermissionService::authorize_project(actor, &project, ProjectPermission::ManageSprints).await?;
                if sprint_access != Access::allow() {
                    return Err(TransitionError::Forbidden(
                        "You do not have permission to manage sprints in this project.".to_owned(),
                    ));
                }

                let new_sprint_name = if let Some(sid) = next_sprint_opt {
                    let Some(sp) = Sprint::first_where(Sprint::id.eq(sid) & Sprint::project_id.eq(project.id)).await?
                    else {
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
                let mut computed =
                    compute_rank_between_in_tx(project_id, locked_issue.id, params.prev_issue_id, params.next_issue_id)
                        .await?;

                if computed.is_err() {
                    rebalance_project_ranks_in_tx(project_id).await?;
                    locked_issue = Issue::find_or_fail(locked_issue.id).await?;
                    computed = compute_rank_between_in_tx(
                        project_id,
                        locked_issue.id,
                        params.prev_issue_id,
                        params.next_issue_id,
                    )
                    .await?;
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
        })
        .await
        .map_err(TransitionError::into_laravel_error)
    })
    .await
    .map_err(TransitionError::from_laravel_error)?;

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

    if transition_outcome.is_some() || sprint_changed || rank_changed {
        let _ = broadcast::event(BoardCardMoved {
            project_id: final_issue.project_id,
            issue_id: final_issue.id,
            issue_key: final_issue.key.clone(),
            status_id: final_issue.status_id,
            sprint_id: final_issue.sprint_id,
            rank: final_issue.rank.clone(),
            actor_id,
        })
        .to_others()
        .await;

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

    Ok(final_issue)
}

async fn compute_rank_between_in_tx(
    project_id: u64,
    moving_issue_id: u64,
    prev_issue_id: Option<u64>,
    next_issue_id: Option<u64>,
) -> laravel::Result<Result<String, lexorank::RankNeedsRebalance>> {
    let prev_rank = if let Some(pid) = prev_issue_id
        && pid != moving_issue_id
    {
        Issue::first_where(Issue::id.eq(pid) & Issue::project_id.eq(project_id))
            .await?
            .map(|i| i.rank)
    } else {
        None
    };
    let next_rank = if let Some(nid) = next_issue_id
        && nid != moving_issue_id
    {
        Issue::first_where(Issue::id.eq(nid) & Issue::project_id.eq(project_id))
            .await?
            .map(|i| i.rank)
    } else {
        None
    };
    Ok(lexorank::try_between(prev_rank.as_deref(), next_rank.as_deref()))
}

async fn rebalance_project_ranks_in_tx(project_id: u64) -> laravel::Result<()> {
    let pid_i64 = project_id as i64;
    db::query!("SELECT id FROM issues WHERE project_id = {pid_i64} ORDER BY rank ASC, id ASC FOR UPDATE")
        .select_as::<LockedIdRow>()
        .await?;

    let mut issues = Issue::query()
        .filter(Issue::project_id.eq(project_id))
        .order_by(Issue::rank.asc())
        .order_by(Issue::id.asc())
        .get()
        .await?;
    let ranks = lexorank::rebalance(issues.len());
    for (iss, new_rank) in issues.iter_mut().zip(ranks.iter()) {
        update!(iss { rank: new_rank }).await?;
    }
    Ok(())
}
