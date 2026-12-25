use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::db;
use laravel::http::StatusCode;
use laravel::model::{create, update};
use laravel::prelude::{Enum, OrAbort};
use laravel::validation::Sometimes;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::actions::issues::move_issue::move_with_status;
use crate::actions::issues::update::{UpdateIssueParams, update_bulk_issue};
use crate::listeners::project_issues::announce_project_issues;
use crate::models::{
    DependencyKind, Issue, IssueLink, IssueLinkType, IssuePolicy, IssueWatcher, Project, ProjectPermission,
    ProjectPolicy, Status, User,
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
    Clone,
    Archive,
    Link,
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

impl BulkEditPayload {
    pub fn to_json(&self) -> Value {
        let mut map = Map::new();
        if let Sometimes::Present(v) = self.priority_id {
            map.insert("priority_id".into(), serde_json::json!(v));
        }
        if let Sometimes::Present(v) = self.assignee_id {
            map.insert("assignee_id".into(), serde_json::json!(v));
        }
        if let Sometimes::Present(v) = self.team_id {
            map.insert("team_id".into(), serde_json::json!(v));
        }
        if let Sometimes::Present(v) = self.sprint_id {
            map.insert("sprint_id".into(), serde_json::json!(v));
        }
        if let Sometimes::Present(v) = self.story_points {
            map.insert("story_points".into(), serde_json::json!(v));
        }
        if let Sometimes::Present(ref v) = self.labels {
            map.insert("labels".into(), serde_json::json!(v));
        }
        if let Sometimes::Present(v) = self.security_level_id {
            map.insert("security_level_id".into(), serde_json::json!(v));
        }
        if let Sometimes::Present(ref v) = self.custom_fields {
            map.insert("custom_fields".into(), Value::Object(v.clone()));
        }
        Value::Object(map)
    }
}

#[laravel::input]
#[derive(Clone, Debug, Default, Serialize)]
pub struct BulkTransitionPayload {
    pub transition_id: Option<u64>,
    pub to_status_id: Option<u64>,
    pub resolution_id: Option<u64>,
    pub comment: Option<String>,
    #[serde(default)]
    pub fields: HashMap<String, Value>,
}

#[laravel::input]
#[derive(Clone, Debug, Serialize)]
pub struct BulkMovePayload {
    pub target_project_id: u64,
    pub target_issue_type_id: Option<u64>,
    #[serde(default)]
    pub status_mapping: HashMap<u64, u64>,
}

#[laravel::input]
#[derive(Clone, Debug, Serialize)]
pub struct BulkLinkPayload {
    pub target_issue_id: u64,
    #[serde(default = "default_bulk_link_type")]
    pub link_type: IssueLinkType,
}

fn default_bulk_link_type() -> IssueLinkType {
    IssueLinkType::RelatesTo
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
    pub link_payload: Option<BulkLinkPayload>,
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
            Box::pin(run_bulk_edit(actor, issues, edit)).await
        }
        BulkOperationKind::Transition => {
            let tr = input
                .transition
                .ok_or_else(|| BulkError::Validation("Missing transition payload.".to_owned()))?;
            Box::pin(run_bulk_transition(actor, issues, tr)).await
        }
        BulkOperationKind::Move => {
            let mv = input
                .move_payload
                .ok_or_else(|| BulkError::Validation("Missing move payload.".to_owned()))?;
            Box::pin(run_bulk_move(actor, org_id, issues, mv)).await?
        }
        BulkOperationKind::Watch => Box::pin(run_bulk_watch(actor, issues, true)).await?,
        BulkOperationKind::Unwatch => Box::pin(run_bulk_watch(actor, issues, false)).await?,
        BulkOperationKind::Delete => Box::pin(run_bulk_delete(actor, issues)).await?,
        BulkOperationKind::Clone => Box::pin(run_bulk_clone(actor, issues)).await?,
        BulkOperationKind::Archive => Box::pin(run_bulk_archive(actor, issues)).await?,
        BulkOperationKind::Link => {
            let link = input
                .link_payload
                .ok_or_else(|| BulkError::Validation("Missing link payload.".to_owned()))?;
            Box::pin(run_bulk_link(actor, org_id, issues, link)).await?
        }
    };

    Ok(BulkResult {
        operation: input.operation,
        requested,
        succeeded_ids,
        failed,
    })
}

#[doc(hidden)]
pub async fn load_and_authorize_bulk_issues(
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
            BulkOperationKind::Edit
            | BulkOperationKind::Move
            | BulkOperationKind::Archive
            | BulkOperationKind::Link => Some(ProjectPermission::EditIssues),
            BulkOperationKind::Clone => Some(ProjectPermission::CreateIssues),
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

#[doc(hidden)]
pub async fn run_bulk_edit(
    actor: &User,
    issues: Vec<Issue>,
    edit: BulkEditPayload,
) -> (Vec<u64>, Vec<BulkFailureItem>) {
    let mut succeeded_ids = Vec::new();
    let mut failed = Vec::new();
    for issue in issues {
        let id = issue.id;
        let key = issue.key.clone();
        let res = Box::pin(update_bulk_issue(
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
        ))
        .await;
        match res {
            Ok(_) => succeeded_ids.push(id),
            Err(e) if e.status() == StatusCode::NOT_FOUND => failed.push(BulkFailureItem {
                issue_id: id,
                key: String::new(),
                error: "Issue not found.".to_owned(),
            }),
            Err(e) => failed.push(BulkFailureItem {
                issue_id: id,
                key,
                error: e.to_string(),
            }),
        }
    }
    (succeeded_ids, failed)
}

#[doc(hidden)]
pub async fn run_bulk_transition(
    actor: &User,
    issues: Vec<Issue>,
    tr: BulkTransitionPayload,
) -> (Vec<u64>, Vec<BulkFailureItem>) {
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
            Err(TransitionError::NotFound) => failed.push(BulkFailureItem {
                issue_id: id,
                key: String::new(),
                error: "Issue not found.".to_owned(),
            }),
            Err(TransitionError::Internal(error)) => {
                tracing::warn!(issue_id = id, %error, "Bulk issue transition failed");
                failed.push(BulkFailureItem {
                    issue_id: id,
                    key: String::new(),
                    error: "Could not transition issue.".to_owned(),
                });
            }
        }
    }
    (succeeded_ids, failed)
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

    if ProjectPolicy::browse(actor, &target_project).await? != Access::allow() {
        return Err(BulkError::NotFound);
    }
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

    let mut succeeded_ids = Vec::new();
    let mut failed = Vec::new();
    for issue in issues {
        let id = issue.id;
        let key = issue.key.clone();
        let old_status_id = issue.status_id;
        let mapped_status_id = mv.status_mapping.get(&old_status_id).copied();
        let target_issue_type_id = mv.target_issue_type_id;
        let mapped = mapped_status_id.and_then(|id| status_map.get(&id));
        let result = Box::pin(move_with_status(
            issue,
            target_project.clone(),
            target_issue_type_id,
            mapped,
            actor,
        ))
        .await;

        match result {
            Ok(_) => succeeded_ids.push(id),
            Err(e) if matches!(e.status(), StatusCode::NOT_FOUND | StatusCode::CONFLICT) => {
                failed.push(BulkFailureItem {
                    issue_id: id,
                    key: String::new(),
                    error: "Issue is unavailable or changed. Refresh and retry.".to_owned(),
                })
            }
            Err(e) => failed.push(BulkFailureItem {
                issue_id: id,
                key,
                error: e.to_string(),
            }),
        }
    }

    Ok((succeeded_ids, failed))
}

#[doc(hidden)]
pub async fn run_bulk_watch(
    actor: &User,
    issues: Vec<Issue>,
    watch: bool,
) -> Result<(Vec<u64>, Vec<BulkFailureItem>), BulkError> {
    let succeeded_ids = db::transaction(async |_| {
        lock_bulk_projects(&issues).await?;
        let mut succeeded_ids = Vec::with_capacity(issues.len());
        for snapshot in &issues {
            let issue = lock_visible_bulk_issue(actor, snapshot).await?;
            if watch {
                IssueWatcher::watch(issue.id, actor.id).await?;
            } else {
                IssueWatcher::unwatch(issue.id, actor.id).await?;
            }
            succeeded_ids.push(issue.id);
        }
        Ok(succeeded_ids)
    })
    .await
    .map_err(bulk_write_error)?;
    Ok((succeeded_ids, Vec::new()))
}

#[doc(hidden)]
pub async fn run_bulk_delete(actor: &User, issues: Vec<Issue>) -> Result<(Vec<u64>, Vec<BulkFailureItem>), BulkError> {
    let deleted_ids: Vec<u64> = issues.iter().map(|i| i.id).collect();
    let deleted_set: HashSet<u64> = deleted_ids.iter().copied().collect();
    let mut affected_parent_ids: Vec<u64> = Vec::new();
    let mut affected_project_ids: Vec<u64> = Vec::new();

    let affected_goal_ids = db::transaction(async |_| {
        lock_bulk_projects(&issues).await?;
        let mut current_issues = Vec::with_capacity(issues.len());
        for snapshot in &issues {
            let issue = lock_visible_bulk_issue(actor, snapshot).await?;
            let access = IssuePolicy::delete(actor, &issue).await?;
            if access == Access::deny_as_not_found() {
                return Err(laravel::abort(404));
            }
            laravel::abort_unless(access == Access::allow(), 403)?;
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
            current_issues.push(issue);
        }

        let goal_ids = crate::host::current()
            .cleanup_goal_links_for_issues(&deleted_ids)
            .await?;
        for issue in current_issues {
            issue.delete().await?;
        }
        Ok(goal_ids)
    })
    .await
    .map_err(bulk_write_error)?;

    for project_id in &affected_project_ids {
        announce_project_issues(*project_id).await;
    }

    if let Err(error) = crate::host::current().recalculate_goal_ids(&affected_goal_ids).await {
        tracing::warn!(?affected_goal_ids, %error, "Could not recalculate linked goals after bulk issue deletion");
    }
    if let Err(error) = crate::host::current()
        .recalculate_goal_rollups(&affected_parent_ids, &affected_project_ids)
        .await
    {
        tracing::warn!(?deleted_ids, %error, "Could not recalculate related goals after bulk issue deletion");
    }

    Ok((deleted_ids, Vec::new()))
}

async fn run_bulk_clone(actor: &User, issues: Vec<Issue>) -> Result<(Vec<u64>, Vec<BulkFailureItem>), BulkError> {
    let mut succeeded = Vec::new();
    let mut failed = Vec::new();

    for issue in issues {
        let Some(project) = Project::find(issue.project_id).await? else {
            failed.push(BulkFailureItem {
                issue_id: issue.id,
                key: issue.key.clone(),
                error: "Project not found.".into(),
            });
            continue;
        };
        let params = super::create::CreateIssueParams {
            project,
            reporter: actor.clone(),
            issue_type_id: issue.issue_type_id,
            status_id: None,
            priority_id: Some(issue.priority_id),
            summary: format!("Clone of {}", issue.summary),
            description_json: issue.description_json.clone(),
            assignee_id: issue.assignee_id,
            team_id: issue.team_id,
            parent_id: issue.parent_id,
            epic_id: issue.epic_id,
            story_points: issue.story_points,
            original_estimate_minutes: issue.original_estimate_minutes,
            start_date: issue.start_date,
            due_date: issue.due_date,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        };
        match super::create::create_issue(params).await {
            Ok(cloned) => succeeded.push(cloned.id),
            Err(err) => failed.push(BulkFailureItem {
                issue_id: issue.id,
                key: issue.key.clone(),
                error: err.to_string(),
            }),
        }
    }

    Ok((succeeded, failed))
}

async fn run_bulk_archive(actor: &User, issues: Vec<Issue>) -> Result<(Vec<u64>, Vec<BulkFailureItem>), BulkError> {
    let mut succeeded = Vec::new();
    let mut failed = Vec::new();
    let now = laravel::now();

    for mut issue in issues {
        if issue.archived_at.is_some() {
            succeeded.push(issue.id);
            continue;
        }
        match update!(issue {
            archived_at: Some(now.clone()),
            archived_by: Some(actor.id),
        })
        .await
        {
            Ok(_) => succeeded.push(issue.id),
            Err(err) => failed.push(BulkFailureItem {
                issue_id: issue.id,
                key: issue.key.clone(),
                error: err.to_string(),
            }),
        }
    }

    Ok((succeeded, failed))
}

async fn run_bulk_link(
    actor: &User,
    org_id: u64,
    issues: Vec<Issue>,
    payload: BulkLinkPayload,
) -> Result<(Vec<u64>, Vec<BulkFailureItem>), BulkError> {
    let Some(target) =
        Issue::first_where(Issue::id.eq(payload.target_issue_id) & Issue::organization_id.eq(org_id)).await?
    else {
        return Err(BulkError::NotFound);
    };
    if IssuePolicy::view(actor, &target).await? != Access::allow() {
        return Err(BulkError::NotFound);
    }

    let mut succeeded = Vec::new();
    let mut failed = Vec::new();
    for issue in issues {
        if issue.id == target.id {
            failed.push(BulkFailureItem {
                issue_id: issue.id,
                key: issue.key.clone(),
                error: "Cannot link an issue to itself.".into(),
            });
            continue;
        }
        let existing = IssueLink::first_where(
            IssueLink::source_issue_id.eq(issue.id)
                & IssueLink::target_issue_id.eq(target.id)
                & IssueLink::link_type.eq(payload.link_type),
        )
        .await?;
        if existing.is_some() {
            succeeded.push(issue.id);
            continue;
        }
        match create!(IssueLink {
            source_issue_id: issue.id,
            target_issue_id: target.id,
            link_type: payload.link_type,
            created_by: actor.id,
            dependency_type: DependencyKind::Fs,
        })
        .await
        {
            Ok(_) => succeeded.push(issue.id),
            Err(err) => failed.push(BulkFailureItem {
                issue_id: issue.id,
                key: issue.key.clone(),
                error: err.to_string(),
            }),
        }
    }

    Ok((succeeded, failed))
}

async fn lock_bulk_projects(issues: &[Issue]) -> laravel::Result<()> {
    // Hierarchy edits can lock both child and parent after the project lock.
    let mut project_ids: Vec<_> = issues.iter().map(|issue| issue.project_id).collect();
    project_ids.sort_unstable();
    project_ids.dedup();
    for project_id in project_ids {
        super::create::lock_issue_write_project(project_id).await?;
    }
    Ok(())
}

async fn lock_visible_bulk_issue(actor: &User, snapshot: &Issue) -> laravel::Result<Issue> {
    let id = snapshot.id as i64;
    let issue = db::query!("SELECT * FROM issues WHERE id = {id} FOR UPDATE")
        .select_one_as::<Issue>()
        .await?
        .or_abort(404)?;
    laravel::abort_unless(
        issue.organization_id == snapshot.organization_id
            && issue.project_id == snapshot.project_id
            && IssuePolicy::view(actor, &issue).await? == Access::allow(),
        404,
    )?;
    Ok(issue)
}

fn bulk_write_error(error: laravel::Error) -> BulkError {
    match error.status() {
        StatusCode::NOT_FOUND => BulkError::NotFound,
        StatusCode::FORBIDDEN => BulkError::Forbidden("You no longer have permission for the selected issues.".into()),
        _ => BulkError::Internal(error),
    }
}
