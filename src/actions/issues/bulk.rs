use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::db;
use laravel::model::update;
use laravel::prelude::Enum;
use laravel::validation::Sometimes;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::actions::issues::move_issue::move_issue;
use crate::actions::issues::update::{
    UpdateIssueParams, record_activity, record_status_history_transition, update_issue,
};
use crate::models::{
    Issue, IssuePolicy, IssueSecurityLevel, IssueWatcher, Project, ProjectPermission, ProjectPolicy, Sprint,
    SprintState, Status, StatusCategory, User,
};
use crate::services::permissions::{PermissionContext, PermissionService};
use crate::services::workflow_engine::{TransitionError, TransitionInput, WorkflowEngine};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum BulkOperationKind {
    Edit,
    Transition,
    Move,
    Watch,
    Unwatch,
    Delete,
}

#[laravel::input]
#[derive(Clone, Debug, Default)]
pub struct BulkEditPayload {
    #[serde(default)]
    pub priority_id: Sometimes<u64>,
    #[serde(default)]
    pub assignee_id: Sometimes<Option<u64>>,
    #[serde(default)]
    pub team_id: Sometimes<Option<u64>>,
    #[serde(default)]
    pub sprint_id: Sometimes<Option<u64>>,
    #[serde(default)]
    pub story_points: Sometimes<Option<f64>>,
    #[serde(default)]
    pub labels: Sometimes<Vec<String>>,
    #[serde(default)]
    pub security_level_id: Sometimes<Option<u64>>,
    #[serde(default)]
    pub custom_fields: Sometimes<Map<String, Value>>,
}

#[laravel::input]
#[derive(Clone, Debug, Default)]
pub struct BulkTransitionPayload {
    pub transition_id: Option<u64>,
    pub to_status_id: Option<u64>,
    pub resolution_id: Option<u64>,
    pub comment: Option<String>,
    #[serde(default)]
    pub fields: HashMap<String, Value>,
}

#[laravel::input]
#[derive(Clone, Debug)]
pub struct BulkMovePayload {
    pub target_project_id: u64,
    pub target_issue_type_id: Option<u64>,
    #[serde(default)]
    pub status_mapping: HashMap<u64, u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BulkFailureItem {
    pub issue_id: u64,
    pub key: String,
    pub error: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BulkResult {
    pub operation: BulkOperationKind,
    pub requested: usize,
    pub succeeded_ids: Vec<u64>,
    pub failed: Vec<BulkFailureItem>,
}

#[derive(Debug)]
pub enum BulkError {
    NotFound,
    Forbidden(String),
    Validation(String),
    Internal(laravel::Error),
}

impl From<laravel::Error> for BulkError {
    fn from(value: laravel::Error) -> Self {
        Self::Internal(value)
    }
}

pub struct BulkInput {
    pub operation: BulkOperationKind,
    pub issue_ids: Vec<u64>,
    pub edit: Option<BulkEditPayload>,
    pub transition: Option<BulkTransitionPayload>,
    pub move_payload: Option<BulkMovePayload>,
}

pub async fn execute_bulk(actor: &User, org_id: u64, input: BulkInput) -> Result<BulkResult, BulkError> {
    if input.issue_ids.is_empty() {
        return Err(BulkError::Validation("Select at least one issue.".to_owned()));
    }

    let unique_ids: Vec<u64> = {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for id in input.issue_ids {
            if seen.insert(id) {
                out.push(id);
            }
        }
        out
    };

    let issues = Box::pin(load_and_authorize_bulk_issues(
        actor,
        org_id,
        &unique_ids,
        input.operation,
        input.edit.as_ref(),
    ))
    .await?;

    let requested = issues.len();
    let (succeeded_ids, failed) = match input.operation {
        BulkOperationKind::Edit => {
            let edit = input
                .edit
                .ok_or_else(|| BulkError::Validation("Missing edit payload.".to_owned()))?;
            Box::pin(run_bulk_edit(actor, issues, edit)).await?
        }
        BulkOperationKind::Transition => {
            let tr = input
                .transition
                .ok_or_else(|| BulkError::Validation("Missing transition payload.".to_owned()))?;
            Box::pin(run_bulk_transition(actor, issues, tr)).await?
        }
        BulkOperationKind::Move => {
            let mv = input
                .move_payload
                .ok_or_else(|| BulkError::Validation("Missing move payload.".to_owned()))?;
            Box::pin(run_bulk_move(actor, org_id, issues, mv)).await?
        }
        BulkOperationKind::Watch => Box::pin(run_bulk_watch(actor, issues, true)).await?,
        BulkOperationKind::Unwatch => Box::pin(run_bulk_watch(actor, issues, false)).await?,
        BulkOperationKind::Delete => Box::pin(run_bulk_delete(issues)).await?,
    };

    Ok(BulkResult {
        operation: input.operation,
        requested,
        succeeded_ids,
        failed,
    })
}

async fn load_and_authorize_bulk_issues(
    actor: &User,
    org_id: u64,
    unique_ids: &[u64],
    operation: BulkOperationKind,
    edit: Option<&BulkEditPayload>,
) -> Result<Vec<Issue>, BulkError> {
    let issues = Issue::query()
        .filter(Issue::id.is_in(unique_ids) & Issue::organization_id.eq(org_id))
        .order_by(Issue::id)
        .get()
        .await?;

    if issues.len() != unique_ids.len() {
        return Err(BulkError::NotFound);
    }

    let project_ids: Vec<u64> = issues
        .iter()
        .map(|i| i.project_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let project_map: HashMap<u64, Project> = Project::find_many(project_ids)
        .await?
        .into_iter()
        .map(|p| (p.id, p))
        .collect();

    for issue in &issues {
        let view_access = IssuePolicy::view(actor, issue).await?;
        if view_access != Access::allow() {
            return Err(BulkError::NotFound);
        }

        let Some(project) = project_map.get(&issue.project_id) else {
            return Err(BulkError::NotFound);
        };

        let required_perm = match operation {
            BulkOperationKind::Edit | BulkOperationKind::Move => Some(ProjectPermission::EditIssues),
            BulkOperationKind::Transition => Some(ProjectPermission::TransitionIssues),
            BulkOperationKind::Delete => Some(ProjectPermission::DeleteIssues),
            BulkOperationKind::Watch | BulkOperationKind::Unwatch => None,
        };

        if let Some(perm) = required_perm {
            let access = PermissionService::authorize_project_with_context(
                actor,
                project,
                perm,
                PermissionContext {
                    reporter_id: Some(issue.reporter_id),
                    assignee_id: issue.assignee_id,
                },
            )
            .await?;
            if access == Access::deny_as_not_found() {
                return Err(BulkError::NotFound);
            }
            if access != Access::allow() {
                return Err(BulkError::Forbidden(format!(
                    "You lack permission on project {} for {}.",
                    project.key, issue.key
                )));
            }
        }
        if operation == BulkOperationKind::Edit
            && let Some(edit_payload) = edit
        {
            if edit_payload.assignee_id.present().is_some() || edit_payload.team_id.present().is_some() {
                let access = IssuePolicy::assign(actor, issue).await?;
                if access != Access::allow() {
                    return Err(BulkError::Forbidden(format!(
                        "You lack Assign Issues permission for {}.",
                        issue.key
                    )));
                }
            }
            if edit_payload.sprint_id.present().is_some() {
                let sprint_access =
                    PermissionService::authorize_project(actor, project, ProjectPermission::ManageSprints).await?;
                if sprint_access != Access::allow() {
                    return Err(BulkError::Forbidden(format!(
                        "You lack Manage Sprints permission on project {} for {}.",
                        project.key, issue.key
                    )));
                }
            }
        }
    }

    Ok(issues)
}

async fn run_bulk_edit(
    actor: &User,
    issues: Vec<Issue>,
    edit: BulkEditPayload,
) -> Result<(Vec<u64>, Vec<BulkFailureItem>), BulkError> {
    let mut succeeded_ids = Vec::new();
    let mut failed = Vec::new();
    for issue in issues {
        let id = issue.id;
        let key = issue.key.clone();
        if let Sometimes::Present(Some(sid)) = edit.sprint_id {
            let sprint = Sprint::first_where(Sprint::id.eq(sid) & Sprint::project_id.eq(issue.project_id)).await?;
            match sprint {
                None => {
                    failed.push(BulkFailureItem {
                        issue_id: id,
                        key,
                        error: "Target sprint does not belong to this issue's project.".to_owned(),
                    });
                    continue;
                }
                Some(sp) if sp.state == SprintState::Closed => {
                    failed.push(BulkFailureItem {
                        issue_id: id,
                        key,
                        error: "Cannot move issues into a closed sprint.".to_owned(),
                    });
                    continue;
                }
                Some(_) => {}
            }
        }
        let res = Box::pin(update_issue(
            issue,
            actor,
            UpdateIssueParams {
                priority_id: edit.priority_id,
                assignee_id: edit.assignee_id,
                team_id: edit.team_id,
                sprint_id: edit.sprint_id,
                story_points: edit.story_points,
                labels: edit.labels.clone(),
                security_level_id: edit.security_level_id,
                custom_fields: edit.custom_fields.clone(),
                ..Default::default()
            },
            0,
        ))
        .await;
        match res {
            Ok(_) => succeeded_ids.push(id),
            Err(e) => failed.push(BulkFailureItem {
                issue_id: id,
                key,
                error: e.to_string(),
            }),
        }
    }
    Ok((succeeded_ids, failed))
}

async fn run_bulk_transition(
    actor: &User,
    issues: Vec<Issue>,
    tr: BulkTransitionPayload,
) -> Result<(Vec<u64>, Vec<BulkFailureItem>), BulkError> {
    let mut succeeded_ids = Vec::new();
    let mut failed = Vec::new();
    for issue in issues {
        let id = issue.id;
        let key = issue.key.clone();
        let res = Box::pin(WorkflowEngine::execute_transition(
            issue,
            actor,
            TransitionInput {
                transition_id: tr.transition_id,
                to_status_id: tr.to_status_id,
                resolution_id: tr.resolution_id,
                comment: tr.comment.clone(),
                fields: tr.fields.clone(),
                ..Default::default()
            },
            0,
        ))
        .await;
        match res {
            Ok(_) => succeeded_ids.push(id),
            Err(TransitionError::Forbidden(msg)) | Err(TransitionError::Validation { message: msg, .. }) => {
                failed.push(BulkFailureItem {
                    issue_id: id,
                    key,
                    error: msg,
                });
            }
            Err(TransitionError::NotFound) => return Err(BulkError::NotFound),
            Err(TransitionError::Internal(e)) => return Err(BulkError::Internal(e)),
        }
    }
    Ok((succeeded_ids, failed))
}

async fn run_bulk_move(
    actor: &User,
    org_id: u64,
    issues: Vec<Issue>,
    mv: BulkMovePayload,
) -> Result<(Vec<u64>, Vec<BulkFailureItem>), BulkError> {
    let target_project =
        Project::first_where(Project::id.eq(mv.target_project_id) & Project::organization_id.eq(org_id))
            .await?
            .ok_or(BulkError::NotFound)?;

    let target_create_access = ProjectPolicy::create_issues(actor, &target_project).await?;
    if target_create_access == Access::deny_as_not_found() {
        return Err(BulkError::NotFound);
    }
    if target_create_access != Access::allow() {
        return Err(BulkError::Forbidden(format!(
            "You do not have Create Issues permission in target project {}.",
            target_project.key
        )));
    }

    let status_map: HashMap<u64, Status> = Status::query()
        .filter(Status::organization_id.eq(org_id))
        .get()
        .await?
        .into_iter()
        .map(|s| (s.id, s))
        .collect();

    for (&src_sid, &dst_sid) in &mv.status_mapping {
        if !status_map.contains_key(&src_sid) || !status_map.contains_key(&dst_sid) {
            return Err(BulkError::Validation("Invalid status mapping ID.".to_owned()));
        }
    }

    let target_scheme_levels: Vec<IssueSecurityLevel> = if let Some(scheme_id) = target_project.issue_security_scheme_id
    {
        IssueSecurityLevel::query()
            .filter(IssueSecurityLevel::issue_security_scheme_id.eq(scheme_id))
            .get()
            .await?
    } else {
        Vec::new()
    };
    let target_default_level_id = target_scheme_levels.iter().find(|l| l.is_default).map(|l| l.id);

    let mut succeeded_ids = Vec::new();
    let mut affected_project_ids = Vec::new();
    let mut failed = Vec::new();
    for issue in issues {
        let id = issue.id;
        let key = issue.key.clone();
        if issue.project_id == target_project.id {
            failed.push(BulkFailureItem {
                issue_id: id,
                key,
                error: "Issue is already in the target project.".to_owned(),
            });
            continue;
        }
        let old_project_id = issue.project_id;
        let old_status_id = issue.status_id;
        let mapped_status_id = mv.status_mapping.get(&old_status_id).copied();
        let target_project_clone = target_project.clone();
        let target_issue_type_id = mv.target_issue_type_id;
        let status_map_ref = &status_map;
        let target_levels_ref = &target_scheme_levels;

        let tx_res = db::transaction(async |_| {
            let mut moved = Box::pin(move_issue(issue, target_project_clone, target_issue_type_id, actor)).await?;

            if let Some(old_sec_id) = moved.security_level_id
                && !target_levels_ref.iter().any(|l| l.id == old_sec_id)
            {
                let next_sec_id = target_default_level_id;
                update!(moved {
                    security_level_id: next_sec_id,
                })
                .await?;
                record_activity(
                    moved.id,
                    actor.id,
                    "security_level_id",
                    Some(json!(old_sec_id)),
                    next_sec_id.map(|lid| json!(lid)),
                    None,
                    None,
                )
                .await?;
            }

            if let Some(next_sid) = mapped_status_id
                && next_sid != old_status_id
                && let Some(next_status) = status_map_ref.get(&next_sid)
            {
                let resolved_at = if next_status.category == StatusCategory::Done {
                    moved.resolved_at.or_else(|| Some(laravel::now().into()))
                } else {
                    None
                };
                let old_name = status_map_ref.get(&old_status_id).map(|s| s.name.clone());
                update!(moved {
                    status_id: next_sid,
                    resolved_at,
                })
                .await?;
                record_status_history_transition(moved.id, Some(old_status_id), next_sid).await?;
                record_activity(
                    moved.id,
                    actor.id,
                    "status_id",
                    Some(json!(old_status_id)),
                    Some(json!(next_sid)),
                    old_name,
                    Some(next_status.name.clone()),
                )
                .await?;
            }

            Ok(())
        })
        .await;

        match tx_res {
            Ok(()) => {
                succeeded_ids.push(id);
                if !affected_project_ids.contains(&old_project_id) {
                    affected_project_ids.push(old_project_id);
                }
            }
            Err(e) => failed.push(BulkFailureItem {
                issue_id: id,
                key,
                error: e.to_string(),
            }),
        }
    }

    if !succeeded_ids.is_empty() {
        if !affected_project_ids.contains(&target_project.id) {
            affected_project_ids.push(target_project.id);
        }
        crate::actions::goals::rollup::recalculate_for_issue_ids_and_projects(&succeeded_ids, &affected_project_ids)
            .await?;
    }

    Ok((succeeded_ids, failed))
}

async fn run_bulk_watch(
    actor: &User,
    issues: Vec<Issue>,
    watch: bool,
) -> Result<(Vec<u64>, Vec<BulkFailureItem>), BulkError> {
    let mut succeeded_ids = Vec::new();
    for issue in issues {
        if watch {
            IssueWatcher::watch(issue.id, actor.id).await?;
        } else {
            IssueWatcher::unwatch(issue.id, actor.id).await?;
        }
        succeeded_ids.push(issue.id);
    }
    Ok((succeeded_ids, Vec::new()))
}

async fn run_bulk_delete(issues: Vec<Issue>) -> Result<(Vec<u64>, Vec<BulkFailureItem>), BulkError> {
    let deleted_ids: Vec<u64> = issues.iter().map(|i| i.id).collect();
    let deleted_set: HashSet<u64> = deleted_ids.iter().copied().collect();
    let mut affected_parent_ids: Vec<u64> = Vec::new();
    let mut affected_project_ids: Vec<u64> = Vec::new();

    for issue in &issues {
        if let Some(pid) = issue.parent_id
            && !deleted_set.contains(&pid)
            && !affected_parent_ids.contains(&pid)
        {
            affected_parent_ids.push(pid);
        }
        if let Some(eid) = issue.epic_id
            && !deleted_set.contains(&eid)
            && !affected_parent_ids.contains(&eid)
        {
            affected_parent_ids.push(eid);
        }
        if !affected_project_ids.contains(&issue.project_id) {
            affected_project_ids.push(issue.project_id);
        }
    }

    let mut succeeded_ids = Vec::new();
    let affected_goal_ids = db::transaction(async |_| {
        let goal_ids = crate::actions::goals::rollup::cleanup_links_for_issues(&deleted_ids).await?;
        for issue in issues {
            let id = issue.id;
            issue.delete().await?;
            succeeded_ids.push(id);
        }
        Ok(goal_ids)
    })
    .await?;

    crate::actions::goals::rollup::recalculate_goal_ids(&affected_goal_ids).await?;
    crate::actions::goals::rollup::recalculate_for_issue_ids_and_projects(&affected_parent_ids, &affected_project_ids)
        .await?;

    Ok((succeeded_ids, Vec::new()))
}
