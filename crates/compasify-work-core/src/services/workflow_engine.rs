use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod handoff;
pub use handoff::HandoffContract;

use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::issues::create::{lock_issue_write_project, resolve_hierarchy, resolve_user_subtask_hierarchy};
use crate::actions::issues::update::{record_activity, record_status_history_transition, sync_active_subtask_epics};
use crate::events::{BoardCardMoved, IssueCommented, IssueUpdated};
use crate::models::{
    Comment, GroupMember, Issue, IssuePolicy, IssueType, OrganizationMember, Priority, Project, ProjectRoleAssignment,
    Resolution, Status, StatusCategory, SubjectType, Team, User, Workflow, WorkflowSchemeEntry, WorkflowStatus,
    WorkflowTransition,
};
use crate::services::custom_fields::CustomFieldService;
use crate::services::tiptap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransitionFieldConfig {
    pub field: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AvailableTransitionDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handoff: Option<HandoffContract>,
    pub id: u64,
    pub workflow_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub from_status_id: Option<u64>,
    pub to_status_id: u64,
    pub to_status: Status,
    pub allowed: bool,
    pub denial_reason: Option<String>,
    pub transition_fields: Vec<TransitionFieldConfig>,
    pub field_screen_id: Option<u64>,
    pub requires_comment: bool,
    pub requires_screen: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct TransitionInput {
    pub transition_id: Option<u64>,
    pub to_status_id: Option<u64>,
    pub resolution_id: Option<u64>,
    pub assignee_id: Option<u64>,
    pub priority_id: Option<u64>,
    pub team_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub story_points: Option<f64>,
    pub original_estimate_minutes: Option<i32>,
    pub remaining_estimate_minutes: Option<i32>,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    pub comment: Option<String>,
    #[serde(default)]
    pub fields: HashMap<String, Value>,
}

#[derive(Clone, Debug)]
pub enum TransitionError {
    Forbidden(String),
    NotFound,
    Validation {
        message: String,
        requires_screen: bool,
        requires_comment: bool,
        missing_fields: Vec<String>,
        transition_fields: Vec<TransitionFieldConfig>,
    },
    Internal(laravel::Error),
}

impl std::fmt::Display for TransitionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Forbidden(msg) => write!(f, "{msg}"),
            Self::NotFound => write!(f, "Not found"),
            Self::Validation { message, .. } => write!(f, "{message}"),
            Self::Internal(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for TransitionError {}

impl TransitionError {
    pub fn into_laravel_error(self) -> laravel::Error {
        let status = match &self {
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Validation { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal(err) => return err.clone(),
        };
        laravel::Error::new(status, self)
    }

    pub fn from_laravel_error(err: laravel::Error) -> Self {
        if let Some(te) = err.downcast_ref::<Self>() {
            return te.clone();
        }
        Self::Internal(err)
    }
}

impl From<laravel::Error> for TransitionError {
    fn from(err: laravel::Error) -> Self {
        Self::Internal(err)
    }
}

#[derive(Debug)]
pub struct TransitionTxOutcome {
    pub issue: Issue,
    pub updated_fields: Vec<String>,
    pub assignee_changed: bool,
    pub created_comment_id: Option<u64>,
    pub comment_excerpt: Option<String>,
    detached_hierarchy_ids: Vec<u64>,
}

impl TransitionTxOutcome {
    pub fn goal_rollup_issue_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.detached_hierarchy_ids.iter().copied().chain(
            [Some(self.issue.id), self.issue.parent_id, self.issue.epic_id]
                .into_iter()
                .flatten(),
        )
    }
}

fn map_laravel_validation_err(
    err: laravel::Error,
    requires_comment: bool,
    missing_fields: Vec<String>,
    transition_fields: Vec<TransitionFieldConfig>,
) -> TransitionError {
    if err.status() == StatusCode::UNPROCESSABLE_ENTITY {
        return TransitionError::Validation {
            message: err.to_string(),
            requires_screen: true,
            requires_comment,
            missing_fields,
            transition_fields,
        };
    }
    TransitionError::Internal(err)
}

/// Answers which transitions a user may run on many issues, loading each workflow, permission and
/// condition fact once. Conditions that depend on an issue are still checked for that issue.
pub struct TransitionResolver<'a> {
    user: &'a User,
    transitions: HashMap<(u64, u64), Arc<Vec<LoadedTransition>>>,
    permissions: HashMap<PermissionScope, bool>,
    facts: ConditionFacts,
}

/// Everything about an issue that can change whether one user may transition it.
#[derive(PartialEq, Eq, Hash)]
struct PermissionScope {
    project_id: u64,
    security_level_id: Option<u64>,
    is_reporter: bool,
    is_assignee: bool,
    is_deleted: bool,
}

struct LoadedTransition {
    transition: WorkflowTransition,
    fields: Vec<TransitionFieldConfig>,
    requires_comment: bool,
    handoff: Option<HandoffContract>,
}

/// Condition lookups that give the same answer for every issue in one request.
#[derive(Default)]
struct ConditionFacts {
    group_ids: Option<HashSet<u64>>,
    project_roles: HashMap<(u64, u64), bool>,
    jql_matches: HashMap<(u64, String), HashSet<u64>>,
}

impl<'a> TransitionResolver<'a> {
    pub fn new(user: &'a User) -> Self {
        Self {
            user,
            transitions: HashMap::new(),
            permissions: HashMap::new(),
            facts: ConditionFacts::default(),
        }
    }

    pub async fn available(
        &mut self,
        project: &Project,
        issue: &Issue,
    ) -> laravel::Result<Vec<AvailableTransitionDto>> {
        let loaded = self.load_transitions(project, issue.issue_type_id).await?;
        let mut can_transition = None;
        let mut results = Vec::new();

        for item in loaded.iter() {
            let t = &item.transition;
            let matches_source = match t.from_status_id {
                Some(from_id) => from_id == issue.status_id,
                None => t.to_status_id != issue.status_id,
            };
            if !matches_source {
                continue;
            }

            let allowed_by_permission = match can_transition {
                Some(known) => known,
                None => {
                    let known = self.can_transition(issue).await?;
                    can_transition = Some(known);
                    known
                }
            };
            let denial_reason = if !allowed_by_permission {
                Some("You do not have permission to transition issues in this project.".to_owned())
            } else {
                WorkflowEngine::evaluate_conditions(self.user, project, issue, &t.conditions, &mut self.facts).await?
            };

            results.push(AvailableTransitionDto {
                handoff: item.handoff.clone(),
                id: t.id,
                workflow_id: t.workflow_id,
                name: t.name.clone(),
                description: t.description.clone(),
                from_status_id: t.from_status_id,
                to_status_id: t.to_status_id,
                to_status: (*t.to_status).clone(),
                allowed: denial_reason.is_none(),
                denial_reason,
                transition_fields: item.fields.clone(),
                field_screen_id: t.field_screen_id,
                requires_comment: item.requires_comment,
                requires_screen: !item.fields.is_empty() || item.requires_comment || item.handoff.is_some(),
            });
        }

        Ok(results)
    }

    async fn can_transition(&mut self, issue: &Issue) -> laravel::Result<bool> {
        let scope = PermissionScope {
            project_id: issue.project_id,
            security_level_id: issue.security_level_id,
            is_reporter: issue.reporter_id == self.user.id,
            is_assignee: issue.assignee_id == Some(self.user.id),
            is_deleted: issue.is_deleted(),
        };
        if let Some(&known) = self.permissions.get(&scope) {
            return Ok(known);
        }
        let allowed = self.user.can(IssuePolicy::transition, issue).await?;
        self.permissions.insert(scope, allowed);
        Ok(allowed)
    }

    async fn load_transitions(
        &mut self,
        project: &Project,
        issue_type_id: u64,
    ) -> laravel::Result<Arc<Vec<LoadedTransition>>> {
        let key = (project.id, issue_type_id);
        if let Some(loaded) = self.transitions.get(&key) {
            return Ok(Arc::clone(loaded));
        }

        let mut loaded = Vec::new();
        if let Some(workflow) = WorkflowEngine::resolve_workflow(project, issue_type_id).await? {
            let transitions = WorkflowTransition::query()
                .filter(WorkflowTransition::workflow_id.eq(workflow.id))
                .with(WorkflowTransition::to_status)
                .order_by(WorkflowTransition::id)
                .get()
                .await?;
            for t in transitions {
                let mut fields = parse_transition_fields(&t.transition_fields);
                if let Some(screen_id) = t.field_screen_id {
                    let screen_entries = CustomFieldService::load_screen_entries(screen_id).await?;
                    for se in screen_entries {
                        if let Some(existing) = fields.iter_mut().find(|f| f.field == se.field) {
                            if se.required {
                                existing.required = true;
                            }
                            if existing.label.is_none() {
                                existing.label = se.label;
                            }
                        } else {
                            fields.push(TransitionFieldConfig {
                                field: se.field,
                                required: se.required,
                                label: se.label,
                            });
                        }
                    }
                }
                let (validator_fields, requires_comment) = parse_validator_requirements(&t.validators);
                for vf in validator_fields {
                    if !fields.iter().any(|f| f.field == vf) {
                        fields.push(TransitionFieldConfig {
                            field: vf,
                            required: true,
                            label: None,
                        });
                    } else if let Some(existing) = fields.iter_mut().find(|f| f.field == vf) {
                        existing.required = true;
                    }
                }

                let Ok(handoff) = HandoffContract::parse(&t.validators) else {
                    // Invalid stored rules disable this edge, not the entire board.
                    continue;
                };
                loaded.push(LoadedTransition {
                    transition: t,
                    fields,
                    requires_comment,
                    handoff,
                });
            }
        }

        let loaded = Arc::new(loaded);
        self.transitions.insert(key, Arc::clone(&loaded));
        Ok(loaded)
    }
}

pub struct WorkflowEngine;

impl WorkflowEngine {
    // Workflow edits replace the entire edge set. Hold the parent across
    // selection and mutation so a newly gated edge cannot race an old read.
    pub async fn lock_definition(id: u64) -> laravel::Result<()> {
        let wid = id as i64;
        db::query!("SELECT id FROM workflows WHERE id = {wid} FOR SHARE")
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
        Ok(())
    }

    pub async fn lock_scheme(project: &Project) -> laravel::Result<()> {
        if let Some(id) = project.workflow_scheme_id {
            let sid = id as i64;
            db::query!("SELECT id FROM workflow_schemes WHERE id = {sid} FOR SHARE")
                .scalar::<i64>()
                .await?
                .or_abort(422)?;
        }
        Ok(())
    }

    /// Validate the effective bindings, including the organization fallback
    /// used when a scheme has only type-specific entries or is cleared.
    pub async fn validate_assignment(org_id: u64, scheme_id: Option<u64>) -> laravel::Result<()> {
        let mut ids = Vec::new();
        let mut has_default = false;
        if let Some(scheme_id) = scheme_id {
            let sid = scheme_id as i64;
            let org = org_id as i64;
            db::query!("SELECT id FROM workflow_schemes WHERE id = {sid} AND organization_id = {org} FOR SHARE")
                .scalar::<i64>()
                .await?
                .or_abort(422)?;
            for entry in WorkflowSchemeEntry::query()
                .filter(WorkflowSchemeEntry::workflow_scheme_id.eq(scheme_id))
                .get()
                .await?
            {
                has_default |= entry.issue_type_id.is_none();
                ids.push(entry.workflow_id);
            }
        }
        if !has_default {
            let Some(default) =
                Workflow::first_where(Workflow::organization_id.eq(org_id) & Workflow::is_default.eq(true)).await?
            else {
                laravel::validation::invalid!(workflow_scheme_id => "Assign a default workflow before using this scheme.");
            };
            ids.push(default.id);
        }
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            Self::validate_initial(id).await?;
        }
        Ok(())
    }

    pub async fn validate_initial(id: u64) -> laravel::Result<()> {
        Self::entry_statuses(id, false).await.map(|_| ())
    }

    // Only configured nodes and positively understood, input-free edges can
    // prove reachability. A global edge is usable from the initial node too.
    async fn entry_statuses(workflow_id: u64, include_paths: bool) -> laravel::Result<(u64, HashSet<u64>)> {
        Self::lock_definition(workflow_id).await?;
        let nodes = WorkflowStatus::query()
            .filter(WorkflowStatus::workflow_id.eq(workflow_id))
            .get()
            .await?;
        let mut starts = nodes.iter().filter(|n| n.is_initial);
        let (Some(first), None) = (starts.next(), starts.next()) else {
            let message = format!(
                "Workflow #{workflow_id} needs exactly one initial status. Ask an organization administrator to open Workflows, select Set initial on the intended starting status, and save."
            );
            laravel::validation::invalid!(status_id => message);
        };
        let start = first.status_id;
        let mut reached = HashSet::from([start]);
        if !include_paths {
            return Ok((start, reached));
        }
        let valid: HashSet<_> = nodes.iter().map(|n| n.status_id).collect();
        let mut outgoing: HashMap<u64, Vec<u64>> = HashMap::new();
        for edge in WorkflowTransition::query()
            .filter(WorkflowTransition::workflow_id.eq(workflow_id))
            .get()
            .await?
        {
            if !valid.contains(&edge.to_status_id)
                || !edge.validators.as_array().is_some_and(Vec::is_empty)
                || !edge.conditions.as_array().is_some_and(Vec::is_empty)
                || edge.field_screen_id.is_some()
                || !edge.transition_fields.as_array().is_some_and(|items| {
                    items.iter().all(|item| {
                        serde_json::from_value::<TransitionFieldConfig>(item.clone())
                            .is_ok_and(|f| !f.required && !f.field.trim().is_empty())
                    })
                })
            {
                continue;
            }
            outgoing
                .entry(edge.from_status_id.unwrap_or(start))
                .or_default()
                .push(edge.to_status_id);
        }
        let mut pending = vec![start];
        while let Some(from) = pending.pop() {
            for &to in outgoing.get(&from).into_iter().flatten() {
                if reached.insert(to) {
                    pending.push(to);
                }
            }
        }
        Ok((start, reached))
    }

    pub async fn creation_statuses(
        project: &Project,
        issue_type: u64,
        explicit: bool,
    ) -> laravel::Result<(u64, HashSet<u64>)> {
        Self::lock_scheme(project).await?;
        let workflow = Self::resolve_workflow(project, issue_type).await?.or_abort(422)?;
        Self::entry_statuses(workflow.id, explicit).await
    }

    /// Entering a workflow without executing an edge cannot satisfy its gates.
    /// A status remap also has to respect the workflow being left.
    pub async fn permit_status_mapping(
        source: Option<(&Project, u64)>,
        target: (&Project, u64),
        status_id: u64,
    ) -> laravel::Result<()> {
        let mut contexts = vec![target];
        if let Some(source) = source {
            contexts.push(source);
        }
        contexts.sort_by_key(|(project, _)| project.workflow_scheme_id);
        for (project, _) in &contexts {
            Self::lock_scheme(project).await?;
        }
        let mut workflow_ids = Vec::new();
        let destination = Self::resolve_workflow(target.0, target.1).await?.or_abort(422)?;
        workflow_ids.push(destination.id);
        if let Some((project, issue_type_id)) = source {
            workflow_ids.push(Self::resolve_workflow(project, issue_type_id).await?.or_abort(422)?.id);
        }
        // Match board edits even when the source workflow has a higher ID.
        workflow_ids.sort_unstable();
        workflow_ids.dedup();
        for id in workflow_ids {
            let (_, reached) = Self::entry_statuses(id, true).await?;
            if !reached.contains(&status_id) {
                laravel::validation::invalid!(status_id => "No ungated workflow path to this status. Choose an initial status and transition separately.");
            }
        }
        Ok(())
    }

    pub async fn resolve_workflow(project: &Project, issue_type_id: u64) -> laravel::Result<Option<Workflow>> {
        if let Some(scheme_id) = project.workflow_scheme_id {
            let entries = WorkflowSchemeEntry::query()
                .filter(WorkflowSchemeEntry::workflow_scheme_id.eq(scheme_id))
                .get()
                .await?;
            if let Some(entry) = entries
                .iter()
                .find(|e| e.issue_type_id == Some(issue_type_id))
                .or_else(|| entries.iter().find(|e| e.issue_type_id.is_none()))
                && let Some(wf) = Workflow::find(entry.workflow_id).await?
            {
                return Ok(Some(wf));
            }
        }

        if let Some(default_wf) =
            Workflow::first_where(Workflow::organization_id.eq(project.organization_id) & Workflow::is_default.eq(true))
                .await?
        {
            return Ok(Some(default_wf));
        }

        Workflow::query()
            .filter(Workflow::organization_id.eq(project.organization_id))
            .order_by(Workflow::id)
            .first()
            .await
    }

    pub async fn available_transitions(
        user: &User,
        project: &Project,
        issue: &Issue,
    ) -> laravel::Result<Vec<AvailableTransitionDto>> {
        TransitionResolver::new(user).available(project, issue).await
    }

    pub async fn execute_transition(
        issue: Issue,
        actor: &User,
        input: TransitionInput,
        automation_depth: u8,
    ) -> Result<Issue, TransitionError> {
        Box::pin(Self::execute_transition_with_source(
            issue,
            actor,
            input,
            automation_depth,
            true,
            false,
        ))
        .await
    }

    /// An internal transition that follows from a change the caller is committing. It runs in a
    /// savepoint of the caller's transaction, so a refusal leaves that transaction usable, and its
    /// events wait for the commit. A failure after the commit is only logged, because the caller's
    /// change can no longer be undone.
    pub async fn execute_follow_up_transition(
        issue: Issue,
        actor: &User,
        input: TransitionInput,
    ) -> Result<Issue, TransitionError> {
        Box::pin(Self::execute_transition_with_source(
            issue, actor, input, 0, false, false,
        ))
        .await
    }

    pub async fn execute_internal_transition(
        issue: Issue,
        actor: &User,
        input: TransitionInput,
        automation_depth: u8,
    ) -> Result<Issue, TransitionError> {
        Box::pin(Self::execute_transition_with_source(
            issue,
            actor,
            input,
            automation_depth,
            false,
            true,
        ))
        .await
    }

    async fn execute_transition_with_source(
        issue: Issue,
        actor: &User,
        input: TransitionInput,
        automation_depth: u8,
        user_initiated: bool,
        report_rollup_error: bool,
    ) -> Result<Issue, TransitionError> {
        let actor_id = actor.id;
        let outcome = Box::pin(async move {
            db::transaction(async |_| {
                Box::pin(Self::execute_transition_in_tx_inner(
                    issue,
                    actor,
                    input,
                    user_initiated,
                    false,
                ))
                .await
                .map_err(TransitionError::into_laravel_error)
            })
            .await
            .map_err(TransitionError::from_laravel_error)
        })
        .await?;
        let issue = outcome.issue.clone();
        db::after_commit(async move || {
            Self::broadcast_transition_events(&outcome, actor_id, automation_depth).await;
            if outcome.issue.resolved_at.is_some() {
                let _ = crate::actions::issues::recurring::trigger_after_completion_recurrence(&outcome.issue).await;
                let _ = crate::actions::issues::close_loop::close_loop_for_issue(&outcome.issue).await;
            }
            let rollup_issue_ids: Vec<_> = outcome.goal_rollup_issue_ids().collect();
            let rollup = crate::host::current()
                .recalculate_goal_rollups(&rollup_issue_ids, &[outcome.issue.project_id])
                .await;
            if report_rollup_error {
                rollup?;
            } else if let Err(error) = rollup {
                tracing::warn!(issue_id = outcome.issue.id, %error, "Could not recalculate goals after issue transition");
            }
            Ok(())
        })
        .await?;
        Ok(issue)
    }

    pub async fn broadcast_transition_events(outcome: &TransitionTxOutcome, actor_id: u64, automation_depth: u8) {
        if !outcome.updated_fields.is_empty() {
            let _ = broadcast::event(IssueUpdated {
                issue_id: outcome.issue.id,
                organization_id: outcome.issue.organization_id,
                project_id: outcome.issue.project_id,
                issue_key: outcome.issue.key.clone(),
                actor_id,
                updated_fields: outcome.updated_fields.clone(),
                description_version: outcome.issue.description_version,
                assignee_changed: outcome.assignee_changed,
                mentioned_user_ids: Vec::new(),
                mentioned_team_ids: Vec::new(),
                automation_depth,
            })
            .to_others()
            .await;

            let _ = broadcast::event(BoardCardMoved {
                project_id: outcome.issue.project_id,
                issue_id: outcome.issue.id,
                issue_key: outcome.issue.key.clone(),
                status_id: outcome.issue.status_id,
                sprint_id: outcome.issue.sprint_id,
                rank: outcome.issue.rank.clone(),
                actor_id,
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
                issue_id: outcome.issue.id,
                comment_id: cid,
                organization_id: outcome.issue.organization_id,
                project_id: outcome.issue.project_id,
                issue_key: outcome.issue.key.clone(),
                actor_id,
                excerpt,
                mentioned_user_ids: Vec::new(),
                mentioned_team_ids: Vec::new(),
                automation_depth,
            })
            .to_others()
            .await;
        }
    }

    pub async fn execute_transition_in_tx(
        issue: Issue,
        actor: &User,
        input: TransitionInput,
    ) -> Result<TransitionTxOutcome, TransitionError> {
        Box::pin(Self::execute_transition_in_tx_inner(issue, actor, input, true, false)).await
    }

    pub async fn execute_internal_transition_in_tx(
        issue: Issue,
        actor: &User,
        input: TransitionInput,
    ) -> Result<TransitionTxOutcome, TransitionError> {
        Box::pin(Self::execute_transition_in_tx_inner(issue, actor, input, false, false)).await
    }

    /// Same transaction and validators as a human/API transition, but a fenced
    /// agent may only choose the transition ID and never invoke post-functions.
    pub async fn execute_agent_transition_in_tx(
        issue: Issue,
        actor: &User,
        transition_id: u64,
    ) -> Result<TransitionTxOutcome, TransitionError> {
        let input = TransitionInput {
            transition_id: Some(transition_id),
            ..Default::default()
        };
        Box::pin(Self::execute_transition_in_tx_inner(issue, actor, input, true, true)).await
    }

    async fn execute_transition_in_tx_inner(
        snapshot: Issue,
        actor: &User,
        input: TransitionInput,
        user_initiated: bool,
        fenced_agent: bool,
    ) -> Result<TransitionTxOutcome, TransitionError> {
        let resolved_parent = extract_u64_field(&input, "parent_id");
        let resolved_epic = extract_u64_field(&input, "epic_id").or(input.epic_id);
        if resolved_parent.is_some() || resolved_epic.is_some() {
            lock_issue_write_project(snapshot.project_id).await.map_err(|err| {
                if err.status() == StatusCode::NOT_FOUND {
                    TransitionError::NotFound
                } else {
                    TransitionError::Internal(err)
                }
            })?;
        }
        let iid = snapshot.id as i64;
        let mut issue = db::query!(
            "SELECT * FROM issues WHERE id = {iid} AND archived_at IS NULL AND deleted_at IS NULL FOR UPDATE"
        )
        .select_one_as::<Issue>()
        .await?
        .ok_or(TransitionError::NotFound)?;
        if issue.project_id != snapshot.project_id
            || issue.organization_id != snapshot.organization_id
            || issue.status_id != snapshot.status_id
            || issue.issue_type_id != snapshot.issue_type_id
        {
            return Err(TransitionError::NotFound);
        }
        let Some(project) = Project::find(issue.project_id).await? else {
            return Err(TransitionError::NotFound);
        };

        if user_initiated && IssuePolicy::view(actor, &issue).await? != Access::allow() {
            return Err(TransitionError::NotFound);
        }
        let access = IssuePolicy::transition(actor, &issue).await?;
        if access == Access::deny_as_not_found() {
            return Err(TransitionError::NotFound);
        }
        if access != Access::allow() {
            return Err(TransitionError::Forbidden(
                "You do not have permission to transition this issue.".to_owned(),
            ));
        }

        let resolved_assignee = extract_u64_field(&input, "assignee_id").or(input.assignee_id);
        let resolved_team = extract_u64_field(&input, "team_id").or(input.team_id);
        if user_initiated && (resolved_assignee.is_some() || resolved_team.is_some()) {
            let access = IssuePolicy::assign(actor, &issue).await?;
            if access == Access::deny_as_not_found() {
                return Err(TransitionError::NotFound);
            }
            if access != Access::allow() {
                return Err(TransitionError::Forbidden(
                    "You do not have permission to assign this issue.".to_owned(),
                ));
            }
        }

        Self::lock_scheme(&project).await?;
        let Some(workflow) = Self::resolve_workflow(&project, issue.issue_type_id).await? else {
            return Err(TransitionError::Validation {
                message: "No workflow configured for this issue type.".to_owned(),
                requires_screen: false,
                requires_comment: false,
                missing_fields: Vec::new(),
                transition_fields: Vec::new(),
            });
        };

        Self::lock_definition(workflow.id).await?;
        let transitions = WorkflowTransition::query()
            .filter(WorkflowTransition::workflow_id.eq(workflow.id))
            .with(WorkflowTransition::to_status)
            .order_by(WorkflowTransition::id)
            .get()
            .await?;

        let selected = if let Some(tid) = input.transition_id {
            transitions
                .into_iter()
                .find(|t| t.id == tid && (t.from_status_id.is_none() || t.from_status_id == Some(issue.status_id)))
        } else if let Some(to_sid) = input.to_status_id {
            // Prefer explicit transition from current status over global transition
            let exact = transitions
                .iter()
                .find(|t| t.from_status_id == Some(issue.status_id) && t.to_status_id == to_sid)
                .cloned();
            exact.or_else(|| {
                transitions
                    .into_iter()
                    .find(|t| t.from_status_id.is_none() && t.to_status_id == to_sid)
            })
        } else {
            None
        };

        let Some(transition) = selected else {
            return Err(TransitionError::Validation {
                message: "No valid workflow transition from the current status.".to_owned(),
                requires_screen: false,
                requires_comment: false,
                missing_fields: Vec::new(),
                transition_fields: Vec::new(),
            });
        };

        if fenced_agent && !transition.post_functions.as_array().is_some_and(Vec::is_empty) {
            return Err(TransitionError::Forbidden(
                "Agent transitions cannot run post-functions.".to_owned(),
            ));
        }

        if let Some(reason) = Self::evaluate_conditions(
            actor,
            &project,
            &issue,
            &transition.conditions,
            &mut ConditionFacts::default(),
        )
        .await?
        {
            return Err(TransitionError::Forbidden(reason));
        }

        let mut transition_fields = parse_transition_fields(&transition.transition_fields);
        if let Some(screen_id) = transition.field_screen_id {
            let screen_entries = CustomFieldService::load_screen_entries(screen_id).await?;
            for se in screen_entries {
                if let Some(existing) = transition_fields.iter_mut().find(|f| f.field == se.field) {
                    if se.required {
                        existing.required = true;
                    }
                    if existing.label.is_none() {
                        existing.label = se.label;
                    }
                } else {
                    transition_fields.push(TransitionFieldConfig {
                        field: se.field,
                        required: se.required,
                        label: se.label,
                    });
                }
            }
        }
        let (validator_fields, requires_comment) = parse_validator_requirements(&transition.validators);
        for vf in &validator_fields {
            if let Some(existing) = transition_fields.iter_mut().find(|f| &f.field == vf) {
                existing.required = true;
            } else {
                transition_fields.push(TransitionFieldConfig {
                    field: vf.clone(),
                    required: true,
                    label: None,
                });
            }
        }

        if user_initiated && input.fields.contains_key("security_level_id") {
            return Err(TransitionError::Validation {
                message: "Change the security level through issue edit, not through a workflow transition.".to_owned(),
                requires_screen: true,
                requires_comment,
                missing_fields: vec!["security_level_id".to_owned()],
                transition_fields,
            });
        }

        if let Some(validators_arr) = transition.validators.as_array()
            && validators_arr
                .iter()
                .any(|v| v.get("type").and_then(Value::as_str) == Some("no_unresolved_blockers"))
            && crate::services::field_rules::has_unresolved_blockers(&issue).await?
        {
            return Err(TransitionError::Validation {
                message: "Cannot complete this transition while unresolved blocking issues remain.".to_owned(),
                requires_screen: false,
                requires_comment: false,
                missing_fields: Vec::new(),
                transition_fields,
            });
        }

        let mut missing_fields = Vec::new();
        for tf in &transition_fields {
            if tf.required && !has_field_value(&issue, &input, &tf.field) {
                missing_fields.push(tf.field.clone());
            }
        }

        let comment_text = input
            .comment
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if requires_comment && comment_text.is_none() {
            missing_fields.push("comment".to_owned());
        }

        if !missing_fields.is_empty() {
            return Err(TransitionError::Validation {
                message: format!("Required transition fields missing: {}", missing_fields.join(", ")),
                requires_screen: true,
                requires_comment,
                missing_fields,
                transition_fields,
            });
        }

        let contract =
            HandoffContract::parse(&transition.validators).map_err(|message| TransitionError::Validation {
                message: message.into(),
                requires_screen: true,
                requires_comment,
                missing_fields: vec!["handoff".into()],
                transition_fields: transition_fields.clone(),
            })?;
        let evidence = if let Some(contract) = contract {
            if snapshot.updated_at != issue.updated_at {
                return Err(TransitionError::NotFound);
            }
            Some(Box::pin(contract.evidence(actor, &issue, &transition, input.fields.get("handoff"))).await?)
        } else {
            None
        };
        let old_status_id = issue.status_id;
        let old_status = Status::find(old_status_id).await?;
        let to_status = (*transition.to_status).clone();
        let org_id = issue.organization_id;

        let resolved_resolution = extract_u64_field(&input, "resolution_id").or(input.resolution_id);
        let resolved_priority = extract_u64_field(&input, "priority_id").or(input.priority_id);
        let resolved_points = extract_f64_field(&input, "story_points").or(input.story_points);
        let resolved_orig_est =
            extract_i32_field(&input, "original_estimate_minutes").or(input.original_estimate_minutes);
        let resolved_rem_est =
            extract_i32_field(&input, "remaining_estimate_minutes").or(input.remaining_estimate_minutes);

        // Validate submitted FK fields before mutating
        if let Some(rid) = resolved_resolution {
            let valid = Resolution::query()
                .filter(Resolution::id.eq(rid) & Resolution::organization_id.eq(org_id))
                .exists()
                .await?;
            if !valid {
                return Err(TransitionError::Validation {
                    message: "Invalid resolution.".to_owned(),
                    requires_screen: true,
                    requires_comment,
                    missing_fields: vec!["resolution_id".to_owned()],
                    transition_fields,
                });
            }
        }
        if let Some(aid) = resolved_assignee {
            let valid = OrganizationMember::query()
                .filter(OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.eq(aid))
                .exists()
                .await?;
            if !valid {
                return Err(TransitionError::Validation {
                    message: "Assignee must be a member of this organization.".to_owned(),
                    requires_screen: true,
                    requires_comment,
                    missing_fields: vec!["assignee_id".to_owned()],
                    transition_fields,
                });
            }
        }
        if let Some(pid) = resolved_priority {
            let valid = Priority::query()
                .filter(Priority::id.eq(pid) & Priority::organization_id.eq(org_id))
                .exists()
                .await?;
            if !valid {
                return Err(TransitionError::Validation {
                    message: "Invalid priority.".to_owned(),
                    requires_screen: true,
                    requires_comment,
                    missing_fields: vec!["priority_id".to_owned()],
                    transition_fields,
                });
            }
        }
        if let Some(tid) = resolved_team {
            let valid = Team::query()
                .filter(Team::id.eq(tid) & Team::organization_id.eq(org_id))
                .exists()
                .await?;
            if !valid {
                return Err(TransitionError::Validation {
                    message: "Invalid team.".to_owned(),
                    requires_screen: true,
                    requires_comment,
                    missing_fields: vec!["team_id".to_owned()],
                    transition_fields,
                });
            }
        }
        let resolved_hierarchy = if resolved_parent.is_some() || resolved_epic.is_some() {
            if resolved_parent == Some(issue.id) || resolved_epic == Some(issue.id) {
                return Err(TransitionError::Validation {
                    message: "An issue cannot be its own parent or epic.".to_owned(),
                    requires_screen: true,
                    requires_comment,
                    missing_fields: vec!["epic_id".to_owned()],
                    transition_fields,
                });
            }
            let Some(issue_type) = IssueType::find(issue.issue_type_id).await? else {
                return Err(TransitionError::NotFound);
            };
            let target_parent = resolved_parent.or(issue.parent_id);
            let target_epic = if user_initiated {
                resolved_epic.or(resolved_parent).or(issue.epic_id)
            } else {
                resolved_epic.or(issue.epic_id)
            };
            let hierarchy = if user_initiated && (issue_type.is_subtask || issue_type.hierarchy_level == 0) {
                resolve_user_subtask_hierarchy(&project, &issue, actor, target_parent, issue.security_level_id).await
            } else {
                resolve_hierarchy(
                    org_id,
                    user_initiated.then_some(actor),
                    &issue_type,
                    target_parent,
                    target_epic,
                )
                .await
            };
            let hierarchy = hierarchy.map_err(|err| {
                if err.status() == StatusCode::NOT_FOUND {
                    return TransitionError::NotFound;
                }
                map_laravel_validation_err(
                    err,
                    requires_comment,
                    vec![
                        if resolved_parent.is_some() {
                            "parent_id"
                        } else {
                            "epic_id"
                        }
                        .to_owned(),
                    ],
                    transition_fields.clone(),
                )
            })?;
            Some(hierarchy)
        } else {
            None
        };

        let mut cf_raw_map = serde_json::Map::new();
        for (k, v) in &input.fields {
            if CustomFieldService::parse_custom_field_id_from_key(k).is_some() {
                cf_raw_map.insert(k.clone(), v.clone());
            }
        }
        let prepared_custom_fields = if cf_raw_map.is_empty() {
            HashMap::new()
        } else {
            let missing_cf_keys: Vec<String> = cf_raw_map.keys().cloned().collect();
            CustomFieldService::prepare_update_values(&issue, &project, &cf_raw_map)
                .await
                .map_err(|err| {
                    map_laravel_validation_err(err, requires_comment, missing_cf_keys, transition_fields.clone())
                })?
        };

        let mut updated_fields = Vec::new();
        let mut assignee_changed = false;
        let mut created_comment_id: Option<u64> = None;

        let post_functions = transition.post_functions.clone();
        let actor_id = actor.id;
        let project_lead_id = project.lead_id;

        if let Some(rid) = resolved_resolution
            && Some(rid) != issue.resolution_id
        {
            let old_id = issue.resolution_id;
            update!(issue {
                resolution_id: Some(rid)
            })
            .await?;
            let old_name = match old_id {
                Some(id) => Resolution::find(id).await?.map(|r| r.name),
                None => None,
            };
            let new_name = Resolution::find(rid).await?.map(|r| r.name);
            record_activity(
                issue.id,
                actor_id,
                "resolution_id",
                old_id.map(|v| json!(v)),
                Some(json!(rid)),
                old_name,
                new_name,
            )
            .await?;
            updated_fields.push("resolution_id".to_owned());
        }

        if let Some(aid) = resolved_assignee
            && Some(aid) != issue.assignee_id
        {
            let old_id = issue.assignee_id;
            update!(issue { assignee_id: Some(aid) }).await?;
            let old_name = match old_id {
                Some(id) => User::find(id).await?.map(|u| u.name),
                None => None,
            };
            let new_name = User::find(aid).await?.map(|u| u.name);
            let assignment = record_activity(
                issue.id,
                actor_id,
                "assignee_id",
                old_id.map(|v| json!(v)),
                Some(json!(aid)),
                old_name,
                new_name,
            )
            .await?;
            if user_initiated {
                crate::host::current()
                    .record_human_assignment(&assignment, actor, aid)
                    .await?;
            }
            assignee_changed = true;
            updated_fields.push("assignee_id".to_owned());
        }

        if let Some(pid) = resolved_priority
            && pid != issue.priority_id
        {
            let old_id = issue.priority_id;
            update!(issue { priority_id: pid }).await?;
            updated_fields.push("priority_id".to_owned());
            let _ = old_id;
        }

        if let Some(tid) = resolved_team
            && Some(tid) != issue.team_id
        {
            update!(issue { team_id: Some(tid) }).await?;
            updated_fields.push("team_id".to_owned());
        }

        let mut detached_hierarchy_ids = Vec::new();
        if let Some((next_parent, next_epic)) = resolved_hierarchy
            && (next_parent != issue.parent_id || next_epic != issue.epic_id)
        {
            let epic_changed = next_epic != issue.epic_id;
            if epic_changed {
                detached_hierarchy_ids.extend(issue.epic_id);
            }
            if next_parent != issue.parent_id {
                detached_hierarchy_ids.extend(issue.parent_id);
            }
            update!(issue {
                parent_id: next_parent,
                epic_id: next_epic,
            })
            .await?;
            if epic_changed {
                sync_active_subtask_epics(&issue).await?;
            }
            updated_fields.push("epic_id".to_owned());
        }

        if let Some(sp) = resolved_points
            && Some(sp) != issue.story_points
        {
            update!(issue { story_points: Some(sp) }).await?;
            updated_fields.push("story_points".to_owned());
        }

        if let Some(orig) = resolved_orig_est
            && Some(orig) != issue.original_estimate_minutes
        {
            update!(issue {
                original_estimate_minutes: Some(orig)
            })
            .await?;
            updated_fields.push("original_estimate_minutes".to_owned());
        }

        if let Some(rem) = resolved_rem_est
            && Some(rem) != issue.remaining_estimate_minutes
        {
            update!(issue {
                remaining_estimate_minutes: Some(rem)
            })
            .await?;
            updated_fields.push("remaining_estimate_minutes".to_owned());
        }

        if let Some(sd) = input.start_date {
            update!(issue { start_date: Some(sd) }).await?;
            updated_fields.push("start_date".to_owned());
        }
        if let Some(dd) = input.due_date {
            update!(issue { due_date: Some(dd) }).await?;
            updated_fields.push("due_date".to_owned());
        }

        // Execute post-functions
        if let Some(arr) = post_functions.as_array() {
            for pf in arr {
                let pf_type = pf.get("type").and_then(Value::as_str).unwrap_or_default();
                match pf_type {
                    "set_resolution" => {
                        if resolved_resolution.is_none() {
                            let target_res_id = if let Some(rid) = pf.get("resolution_id").and_then(Value::as_u64) {
                                Resolution::first_where(Resolution::id.eq(rid) & Resolution::organization_id.eq(org_id))
                                    .await?
                                    .map(|r| r.id)
                            } else if let Some(slug) = pf.get("resolution_slug").and_then(Value::as_str) {
                                Resolution::first_where(
                                    Resolution::organization_id.eq(org_id) & Resolution::slug.eq(slug),
                                )
                                .await?
                                .map(|r| r.id)
                            } else {
                                Resolution::first_where(
                                    Resolution::organization_id.eq(org_id) & Resolution::is_default.eq(true),
                                )
                                .await?
                                .map(|r| r.id)
                            };
                            if let Some(rid) = target_res_id
                                && issue.resolution_id != Some(rid)
                            {
                                let old_id = issue.resolution_id;
                                update!(issue {
                                    resolution_id: Some(rid)
                                })
                                .await?;
                                let new_name = Resolution::find(rid).await?.map(|r| r.name);
                                record_activity(
                                    issue.id,
                                    actor_id,
                                    "resolution_id",
                                    old_id.map(|v| json!(v)),
                                    Some(json!(rid)),
                                    None,
                                    new_name,
                                )
                                .await?;
                                updated_fields.push("resolution_id".to_owned());
                            }
                        }
                    }
                    "clear_resolution" => {
                        if issue.resolution_id.is_some() {
                            let old_id = issue.resolution_id;
                            update!(issue { resolution_id: None }).await?;
                            record_activity(
                                issue.id,
                                actor_id,
                                "resolution_id",
                                old_id.map(|v| json!(v)),
                                None,
                                None,
                                None,
                            )
                            .await?;
                            updated_fields.push("resolution_id".to_owned());
                        }
                    }
                    "assign_to_current_user" => {
                        if issue.assignee_id != Some(actor_id) {
                            let old_id = issue.assignee_id;
                            update!(issue {
                                assignee_id: Some(actor_id)
                            })
                            .await?;
                            let new_name = User::find(actor_id).await?.map(|u| u.name);
                            record_activity(
                                issue.id,
                                actor_id,
                                "assignee_id",
                                old_id.map(|v| json!(v)),
                                Some(json!(actor_id)),
                                None,
                                new_name,
                            )
                            .await?;
                            assignee_changed = true;
                            updated_fields.push("assignee_id".to_owned());
                        }
                    }
                    "assign_to_lead" => {
                        if let Some(lid) = project_lead_id
                            && issue.assignee_id != Some(lid)
                        {
                            let old_id = issue.assignee_id;
                            update!(issue { assignee_id: Some(lid) }).await?;
                            let new_name = User::find(lid).await?.map(|u| u.name);
                            record_activity(
                                issue.id,
                                actor_id,
                                "assignee_id",
                                old_id.map(|v| json!(v)),
                                Some(json!(lid)),
                                None,
                                new_name,
                            )
                            .await?;
                            assignee_changed = true;
                            updated_fields.push("assignee_id".to_owned());
                        }
                    }
                    "assign_to_agent" => {
                        let agent_account_id = pf.get("agent_account_id").and_then(Value::as_u64);
                        let target_user_id = pf.get("user_id").and_then(Value::as_u64);
                        let skill = pf.get("skill").and_then(Value::as_str);
                        if (agent_account_id.is_some() || target_user_id.is_some() || skill.is_some())
                            && let Some(project) = Project::find(issue.project_id).await?
                            && let Some(agent_user) = crate::host::current()
                                .resolve_assignable_agent_user(
                                    org_id,
                                    &project,
                                    agent_account_id,
                                    target_user_id,
                                    skill,
                                )
                                .await?
                            && issue.assignee_id != Some(agent_user.id)
                        {
                            let old_id = issue.assignee_id;
                            let aid = agent_user.id;
                            update!(issue { assignee_id: Some(aid) }).await?;
                            record_activity(
                                issue.id,
                                actor_id,
                                "assignee_id",
                                old_id.map(|v| json!(v)),
                                Some(json!(aid)),
                                None,
                                Some(agent_user.name),
                            )
                            .await?;
                            assignee_changed = true;
                            updated_fields.push("assignee_id".to_owned());
                        }
                    }
                    "set_resolved_at" => {
                        let now: Timestamp = laravel::now().into();
                        update!(issue { resolved_at: Some(now) }).await?;
                    }
                    "add_comment" => {
                        if let Some(body) = pf.get("body").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                            let doc = tiptap::plain_text_to_doc(body.trim());
                            let c = create!(Comment {
                                issue_id: issue.id,
                                author_id: actor_id,
                                body_json: doc,
                                body_text: body.trim(),
                            })
                            .await?;
                            created_comment_id = Some(c.id);
                        }
                    }
                    _ => {}
                }
            }
        }

        // Update status and resolved_at according to status category
        let next_resolved_at = if to_status.category == StatusCategory::Done {
            issue.resolved_at.or_else(|| Some(laravel::now().into()))
        } else {
            None
        };

        if issue.status_id != to_status.id || issue.resolved_at != next_resolved_at {
            update!(issue {
                status_id: to_status.id,
                resolved_at: next_resolved_at,
            })
            .await?;
        }

        if old_status_id != to_status.id {
            record_status_history_transition(issue.id, Some(old_status_id), to_status.id).await?;
            record_activity(
                issue.id,
                actor_id,
                "status_id",
                Some(json!(old_status_id)),
                Some(json!(to_status.id)),
                old_status.map(|s| s.name),
                Some(to_status.name.clone()),
            )
            .await?;
            updated_fields.push("status_id".to_owned());
        }

        if !prepared_custom_fields.is_empty() {
            let old_cf = issue.custom_fields.clone();
            let next_cf =
                CustomFieldService::sync_values_in_tx(issue.id, &issue.custom_fields, &prepared_custom_fields).await?;
            issue.custom_fields = next_cf;
            CustomFieldService::record_custom_field_activities_in_tx(
                issue.id,
                Some(actor_id),
                crate::models::ActivityAction::Updated,
                &old_cf,
                &prepared_custom_fields,
            )
            .await?;
            updated_fields.push("custom_fields".to_owned());
        }

        let computed_cf = crate::services::formula_engine::recalculate_issue_computed_fields(&issue).await?;
        issue.custom_fields = computed_cf;

        if let Some(ref c_text) = comment_text {
            let doc = tiptap::plain_text_to_doc(c_text);
            let c = create!(Comment {
                issue_id: issue.id,
                author_id: actor_id,
                body_json: doc,
                body_text: c_text,
            })
            .await?;
            created_comment_id = Some(c.id);
        }

        if let Some(evidence) = evidence {
            record_activity(
                issue.id,
                actor_id,
                "handoff",
                None,
                Some(evidence),
                None,
                Some("Handoff evidence submitted".to_owned()),
            )
            .await?;
        }
        Ok(TransitionTxOutcome {
            issue,
            updated_fields,
            assignee_changed,
            created_comment_id,
            comment_excerpt: comment_text,
            detached_hierarchy_ids,
        })
    }

    async fn evaluate_conditions(
        user: &User,
        project: &Project,
        issue: &Issue,
        conditions: &Value,
        facts: &mut ConditionFacts,
    ) -> laravel::Result<Option<String>> {
        let Some(arr) = conditions.as_array() else {
            return Ok(None);
        };
        if arr.is_empty() {
            return Ok(None);
        }

        if facts.group_ids.is_none() {
            facts.group_ids = Some(
                GroupMember::query()
                    .filter(GroupMember::user_id.eq(user.id))
                    .pluck(GroupMember::group_id)
                    .await?
                    .into_iter()
                    .collect(),
            );
        }
        let user_group_ids = facts.group_ids.clone().unwrap_or_default();

        for cond in arr {
            let cond_type = cond.get("type").and_then(Value::as_str).unwrap_or_default();
            match cond_type {
                "only_assignee" => {
                    if issue.assignee_id != Some(user.id) {
                        return Ok(Some(
                            "Only the current assignee can execute this transition.".to_owned(),
                        ));
                    }
                }
                "only_reporter" => {
                    if issue.reporter_id != user.id {
                        return Ok(Some("Only the issue reporter can execute this transition.".to_owned()));
                    }
                }
                "user_in_group" => {
                    let target_gid = cond.get("group_id").and_then(Value::as_u64);
                    if target_gid.is_none_or(|gid| !user_group_ids.contains(&gid)) {
                        return Ok(Some(
                            "You must belong to the required user group to execute this transition.".to_owned(),
                        ));
                    }
                }
                "project_role" => {
                    let Some(role_id) = cond.get("project_role_id").and_then(Value::as_u64) else {
                        return Ok(Some("Required project role is not configured.".to_owned()));
                    };
                    let role_key = (project.id, role_id);
                    let holds_role = match facts.project_roles.get(&role_key) {
                        Some(&known) => known,
                        None => {
                            let direct = ProjectRoleAssignment::query()
                                .filter(
                                    ProjectRoleAssignment::project_id.eq(project.id)
                                        & ProjectRoleAssignment::project_role_id.eq(role_id)
                                        & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                                        & ProjectRoleAssignment::subject_id.eq(user.id),
                                )
                                .exists()
                                .await?;
                            let via_group = if direct || user_group_ids.is_empty() {
                                false
                            } else {
                                let gids: Vec<u64> = user_group_ids.iter().copied().collect();
                                ProjectRoleAssignment::query()
                                    .filter(
                                        ProjectRoleAssignment::project_id.eq(project.id)
                                            & ProjectRoleAssignment::project_role_id.eq(role_id)
                                            & ProjectRoleAssignment::subject_type.eq(SubjectType::Group)
                                            & ProjectRoleAssignment::subject_id.is_in(gids),
                                    )
                                    .exists()
                                    .await?
                            };
                            facts.project_roles.insert(role_key, direct || via_group);
                            direct || via_group
                        }
                    };
                    if !holds_role {
                        return Ok(Some(
                            "You do not hold the required project role for this transition.".to_owned(),
                        ));
                    }
                }
                "no_unresolved_blockers" => {
                    if crate::services::field_rules::has_unresolved_blockers(issue).await? {
                        return Ok(Some(
                            "This issue is blocked by unresolved issues and cannot transition yet.".to_owned(),
                        ));
                    }
                }
                "jql" => {
                    if let Some(expr) = cond
                        .get("jql")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        let jql_key = (project.id, expr.to_owned());
                        if !facts.jql_matches.contains_key(&jql_key) {
                            let matched = crate::services::jql_executor::JqlExecutor::search_ids(
                                user,
                                project.organization_id,
                                Some(&[project.id]),
                                expr,
                                500,
                                0,
                                false,
                            )
                            .await
                            .map(|(ids, _)| ids)
                            .unwrap_or_default();
                            facts.jql_matches.insert(jql_key.clone(), matched.into_iter().collect());
                        }
                        let is_match = facts
                            .jql_matches
                            .get(&jql_key)
                            .is_some_and(|matched| matched.contains(&issue.id));
                        if !is_match {
                            return Ok(Some(
                                "This issue does not satisfy the transition JQL condition.".to_owned(),
                            ));
                        }
                    }
                }
                "field_value" => {
                    let field = cond.get("field").and_then(Value::as_str).unwrap_or("");
                    let op = cond.get("op").and_then(Value::as_str).unwrap_or("eq");
                    let expected = cond.get("value");
                    let actual_val: Option<Value> = match field {
                        "priority_id" => Some(json!(issue.priority_id)),
                        "story_points" => issue.story_points.map(|p| json!(p)),
                        "assignee_id" => issue.assignee_id.map(|id| json!(id)),
                        other if other.starts_with("cf_") => issue.custom_fields.get(other).cloned(),
                        _ => None,
                    };
                    let ok = match op {
                        "is_empty" => actual_val.is_none() || actual_val.as_ref().is_some_and(Value::is_null),
                        "not_empty" => actual_val.as_ref().is_some_and(|v| !v.is_null()),
                        "ne" => actual_val.as_ref() != expected,
                        _ => actual_val.as_ref() == expected,
                    };
                    if !ok {
                        return Ok(Some(format!("Transition condition on field '{field}' was not met.")));
                    }
                }
                _ => {}
            }
        }

        Ok(None)
    }
}

pub fn parse_transition_fields(val: &Value) -> Vec<TransitionFieldConfig> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            out.push(TransitionFieldConfig {
                field: s.to_owned(),
                required: true,
                label: None,
            });
        } else if let Ok(cfg) = serde_json::from_value::<TransitionFieldConfig>(item.clone()) {
            out.push(cfg);
        }
    }
    out
}

fn parse_validator_requirements(val: &Value) -> (Vec<String>, bool) {
    let mut fields = Vec::new();
    let mut requires_comment = false;
    let Some(arr) = val.as_array() else {
        return (fields, requires_comment);
    };
    for v in arr {
        let vtype = v.get("type").and_then(Value::as_str).unwrap_or_default();
        match vtype {
            "required_fields" => {
                if let Some(list) = v.get("fields").and_then(Value::as_array) {
                    for f in list {
                        if let Some(name) = f.as_str() {
                            fields.push(name.to_owned());
                        }
                    }
                }
            }
            "required_field" => {
                if let Some(name) = v.get("field").and_then(Value::as_str) {
                    fields.push(name.to_owned());
                }
            }
            "required_comment" | "require_comment" => {
                requires_comment = true;
            }
            _ => {}
        }
    }
    (fields, requires_comment)
}

fn has_field_value(issue: &Issue, input: &TransitionInput, field: &str) -> bool {
    if let Some(val) = input.fields.get(field)
        && !val.is_null()
        && val.as_str().is_none_or(|s| !s.trim().is_empty())
    {
        return true;
    }
    if let Some(cf_id) = CustomFieldService::parse_custom_field_id_from_key(field) {
        let cf_under = format!("cf_{cf_id}");
        let cf_bracket = format!("cf[{cf_id}]");
        if let Some(val) = input.fields.get(&cf_under).or_else(|| input.fields.get(&cf_bracket))
            && !val.is_null()
            && val.as_str().is_none_or(|s| !s.trim().is_empty())
        {
            return true;
        }
        if let Some(val) = issue.custom_fields.get(&cf_under)
            && !val.is_null()
            && val.as_str().is_none_or(|s| !s.trim().is_empty())
        {
            return true;
        }
        return false;
    }
    match field {
        "resolution_id" => input.resolution_id.is_some() || issue.resolution_id.is_some(),
        "assignee_id" => input.assignee_id.is_some() || issue.assignee_id.is_some(),
        "priority_id" => input.priority_id.is_some() || issue.priority_id > 0,
        "team_id" => input.team_id.is_some() || issue.team_id.is_some(),
        "epic_id" => input.epic_id.is_some() || issue.epic_id.is_some(),
        "story_points" => input.story_points.is_some() || issue.story_points.is_some(),
        "original_estimate_minutes" => {
            input.original_estimate_minutes.is_some() || issue.original_estimate_minutes.is_some()
        }
        "remaining_estimate_minutes" => {
            input.remaining_estimate_minutes.is_some() || issue.remaining_estimate_minutes.is_some()
        }
        "start_date" => input.start_date.is_some() || issue.start_date.is_some(),
        "due_date" => input.due_date.is_some() || issue.due_date.is_some(),
        "comment" => input.comment.as_deref().is_some_and(|c| !c.trim().is_empty()),
        _ => false,
    }
}

fn extract_u64_field(input: &TransitionInput, key: &str) -> Option<u64> {
    input
        .fields
        .get(key)
        .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok())))
}

fn extract_i32_field(input: &TransitionInput, key: &str) -> Option<i32> {
    input.fields.get(key).and_then(|v| {
        v.as_i64()
            .map(|n| n as i32)
            .or_else(|| v.as_str().and_then(|s| s.parse::<i32>().ok()))
    })
}

fn extract_f64_field(input: &TransitionInput, key: &str) -> Option<f64> {
    input
        .fields
        .get(key)
        .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok())))
}
