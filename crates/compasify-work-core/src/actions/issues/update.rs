use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::issues::create::{
    lock_issue_write_project, lock_visible_subtask_parent, resolve_hierarchy, resolve_mentioned_targets,
    resolve_user_subtask_hierarchy,
};
use crate::events::{BoardCardMoved, IssueCommented, IssueUpdated};
use crate::models::{
    ActivityAction, Component, DurationUnit, Issue, IssueActivity, IssuePolicy, IssueSecurityLevel, IssueStatusHistory,
    IssueType, IssueWatcher, Label, OrganizationMember, PercentCompleteMode, Priority, Project, ProjectPolicy,
    Resolution, RollupProgressMode, ScheduleConstraintType, ScheduleTaskType, SchedulingMode, Sprint, SprintEvent,
    SprintEventType, SprintState, Team, TimeBasis, User, Version,
};
use crate::services::custom_fields::CustomFieldService;
use crate::services::permissions::PermissionService;
use crate::services::tiptap;
use crate::services::workflow_engine::{TransitionError, TransitionInput, TransitionTxOutcome, WorkflowEngine};

#[derive(Debug, Default)]
pub struct UpdateIssueParams {
    pub summary: Sometimes<String>,
    pub issue_type_id: Sometimes<u64>,
    pub status_id: Sometimes<u64>,
    pub priority_id: Sometimes<u64>,
    pub resolution_id: Sometimes<Option<u64>>,
    pub assignee_id: Sometimes<Option<u64>>,
    pub team_id: Sometimes<Option<u64>>,
    pub parent_id: Sometimes<Option<u64>>,
    pub epic_id: Sometimes<Option<u64>>,
    pub sprint_id: Sometimes<Option<u64>>,
    pub story_points: Sometimes<Option<f64>>,
    pub original_estimate_minutes: Sometimes<Option<i32>>,
    pub remaining_estimate_minutes: Sometimes<Option<i32>>,
    pub start_date: Sometimes<Option<Date>>,
    pub due_date: Sometimes<Option<Date>>,
    pub scheduling_mode: Sometimes<SchedulingMode>,
    pub constraint_type: Sometimes<ScheduleConstraintType>,
    pub constraint_date: Sometimes<Option<Date>>,
    pub deadline_date: Sometimes<Option<Date>>,
    pub task_type: Sometimes<ScheduleTaskType>,
    pub effort_driven: Sometimes<bool>,
    pub is_inactive: Sometimes<bool>,
    pub percent_complete_mode: Sometimes<PercentCompleteMode>,
    pub manual_percent_complete: Sometimes<Option<i32>>,
    pub duration_minutes: Sometimes<Option<i32>>,
    pub duration_unit: Sometimes<DurationUnit>,
    pub duration_basis: Sometimes<TimeBasis>,
    pub is_milestone: Sometimes<bool>,
    pub leveling_delay_minutes: Sometimes<i32>,
    pub rollup_progress_mode: Sometimes<RollupProgressMode>,
    pub is_on_hold: Sometimes<bool>,
    pub on_hold_reason: Sometimes<Option<String>>,
    pub labels: Sometimes<Vec<String>>,
    pub component_ids: Sometimes<Vec<u64>>,
    pub fix_version_ids: Sometimes<Vec<u64>>,
    pub affects_version_ids: Sometimes<Vec<u64>>,
    pub security_level_id: Sometimes<Option<u64>>,
    pub custom_fields: Sometimes<serde_json::Map<String, Value>>,
}

#[derive(Debug, Serialize)]
pub struct DescriptionConflictPayload {
    pub conflict: bool,
    pub current_description_version: i32,
    pub current_description_json: Option<Value>,
    pub updated_by: Option<String>,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IssueEditSource {
    Internal,
    Automation(u64),
    Web,
    Api,
    Bulk,
    SelfAssignment,
}

pub async fn update_issue_from_automation(
    rule_id: u64,
    issue: Issue,
    actor: &User,
    params: UpdateIssueParams,
    automation_depth: u8,
) -> laravel::Result<Issue> {
    Box::pin(update_issue_inner(
        issue,
        actor,
        params,
        automation_depth,
        IssueEditSource::Automation(rule_id),
    ))
    .await
}

pub async fn update_issue(
    issue: Issue,
    actor: &User,
    params: UpdateIssueParams,
    automation_depth: u8,
) -> laravel::Result<Issue> {
    Box::pin(update_issue_inner(
        issue,
        actor,
        params,
        automation_depth,
        IssueEditSource::Internal,
    ))
    .await
}

pub async fn update_issue_as_user(issue: Issue, actor: &User, params: UpdateIssueParams) -> laravel::Result<Issue> {
    Box::pin(update_issue_inner(issue, actor, params, 0, IssueEditSource::Web)).await
}

pub async fn update_issue_from_api(issue: Issue, actor: &User, params: UpdateIssueParams) -> laravel::Result<Issue> {
    Box::pin(update_issue_inner(issue, actor, params, 0, IssueEditSource::Api)).await
}

pub(super) async fn update_bulk_issue(issue: Issue, actor: &User, params: UpdateIssueParams) -> laravel::Result<Issue> {
    Box::pin(update_issue_inner(issue, actor, params, 0, IssueEditSource::Bulk)).await
}

pub async fn assign_issue_to_self(issue: Issue, actor: &User) -> laravel::Result<Issue> {
    Box::pin(update_issue_inner(
        issue,
        actor,
        UpdateIssueParams {
            assignee_id: Sometimes::Present(Some(actor.id)),
            ..Default::default()
        },
        0,
        IssueEditSource::SelfAssignment,
    ))
    .await
}

pub async fn authorize_issue_edit(actor: &User, issue: &Issue, changes_assignment: bool) -> laravel::Result<()> {
    laravel::abort_unless(IssuePolicy::view(actor, issue).await? == Access::allow(), 404)?;
    actor.authorize(IssuePolicy::update, issue).await?;
    if changes_assignment {
        actor.authorize(IssuePolicy::assign, issue).await?;
    }
    Ok(())
}

async fn update_issue_inner(
    issue: Issue,
    actor: &User,
    params: UpdateIssueParams,
    automation_depth: u8,
    source: IssueEditSource,
) -> laravel::Result<Issue> {
    let issue_id = issue.id;
    let iid_i64 = issue_id as i64;
    let actor_id = actor.id;

    let (
        updated_issue,
        updated_fields,
        assignee_changed,
        board_moved,
        transition_comment_id,
        transition_comment_excerpt,
        old_epic_id,
        old_parent_id,
    ) = db::transaction(async |_| {
        let automation_rule = if let IssueEditSource::Automation(rule_id) = source {
            Some(crate::host::current().lock_automation_rule(rule_id).await?)
        } else {
            None
        };
        let checks_hierarchy = !params.parent_id.is_missing()
            || !params.epic_id.is_missing()
            || !params.issue_type_id.is_missing()
            || !params.security_level_id.is_missing();
        let workflow_changes_hierarchy = !params.status_id.is_missing()
            && params.custom_fields.present().is_some_and(|fields| {
                fields.contains_key("parent_id") || fields.contains_key("epic_id")
            });
        let locked_project = if !params.sprint_id.is_missing() || checks_hierarchy || workflow_changes_hierarchy {
            Some(lock_issue_write_project(issue.project_id).await?)
        } else {
            None
        };
        let expected_org = issue.organization_id;
        let expected = (issue.project_id, issue.issue_type_id, issue.status_id);
        let mut issue = db::query!("SELECT * FROM issues WHERE id = {iid_i64} FOR UPDATE")
            .select_one_as::<Issue>()
            .await?
            .or_abort(404)?;
        let automation_actor = if let Some(rule) = &automation_rule {
            laravel::abort_unless(
                issue.organization_id == expected_org && issue.project_id == expected.0
                    && issue.archived_at.is_none() && issue.deleted_at.is_none(),
                404,
            )?;
            let refreshed = crate::host::current().authorize_automation_actor(rule, actor_id, issue.organization_id).await?;
            Some(refreshed)
        } else {
            None
        };
        let actor = automation_actor.as_ref().unwrap_or(actor);
        if source == IssueEditSource::SelfAssignment {
            laravel::abort_unless(
                issue.organization_id == expected_org
                    && issue.project_id == expected.0
                    && IssuePolicy::view(actor, &issue).await? == Access::allow(),
                404,
            )?;
            actor.authorize(IssuePolicy::assign, &issue).await?;
        } else if source != IssueEditSource::Internal {
            laravel::abort_unless(issue.organization_id == expected_org, 404)?;
            authorize_issue_edit(
                actor,
                &issue,
                !params.assignee_id.is_missing() || !params.team_id.is_missing(),
            )
            .await?;
            if source == IssueEditSource::Api && !params.status_id.is_missing() {
                actor.authorize(IssuePolicy::transition, &issue).await?;
            }
            if matches!(source, IssueEditSource::Web | IssueEditSource::Api | IssueEditSource::Bulk) {
                let mut touched: Vec<String> = Vec::new();
                if !params.summary.is_missing() { touched.push("summary".into()); }
                if !params.priority_id.is_missing() { touched.push("priority_id".into()); }
                if !params.assignee_id.is_missing() { touched.push("assignee_id".into()); }
                if !params.due_date.is_missing() { touched.push("due_date".into()); }
                if !params.start_date.is_missing() { touched.push("start_date".into()); }
                if !params.story_points.is_missing() { touched.push("story_points".into()); }
                if !params.original_estimate_minutes.is_missing() { touched.push("original_estimate_minutes".into()); }
                if !params.labels.is_missing() { touched.push("labels".into()); }
                if let Some(cf_map) = params.custom_fields.present() {
                    for k in cf_map.keys() {
                        touched.push(k.clone());
                    }
                }
                if !touched.is_empty() {
                    let proj = Project::find_or_fail(issue.project_id).await?;
                    crate::services::field_rules::enforce_field_rules_on_update(actor, &proj, &issue, &touched).await?;
                }
            }
        }
        if (source != IssueEditSource::Internal || !params.sprint_id.is_missing()) && issue.project_id != expected.0 {
            return Err(laravel::abort_with(409, "Issue changed projects. Refresh and retry."));
        }
        if source != IssueEditSource::Internal
            && workflow_changes_hierarchy
            && checks_hierarchy
            && params.status_id.present().is_some_and(|&id| id != issue.status_id)
        {
            invalid!(parent_id => "Submit hierarchy and security changes in the issue fields or in the transition fields, not both.");
        }
        if (params.status_id.present().is_some() || params.issue_type_id.present().is_some())
            && expected != (issue.project_id, issue.issue_type_id, issue.status_id)
        {
            invalid!(status_id => "Issue changed before transition. Refresh and retry.");
        }
        let org_id = issue.organization_id;
        let project = match &locked_project {
            Some(project) => project.clone(),
            None => Project::find_or_fail(issue.project_id).await?,
        };
        if automation_rule.is_some()
            && let Sometimes::Present(Some(assignee_id)) = params.assignee_id
            && !PermissionService::is_eligible_automation_assignee(&project, assignee_id).await?
        {
            invalid!(assignee_id => "Choose an active, assignable user for this project.");
        }

        // --- Pre-validate all inputs BEFORE mutating any rows ---
        let prepared_custom_fields = if let Sometimes::Present(ref raw_cfs) = params.custom_fields
            && !raw_cfs.is_empty()
        {
            CustomFieldService::prepare_update_values(&issue, &project, raw_cfs).await?
        } else {
            HashMap::new()
        };

        if let Sometimes::Present(new_sprint_id) = params.sprint_id
            && (matches!(source, IssueEditSource::Api | IssueEditSource::Bulk) || new_sprint_id != issue.sprint_id)
        {
            actor.authorize(ProjectPolicy::manage_sprints, &project).await?;
            if let Some(sid) = new_sprint_id {
                let Some(sp) =
                    Sprint::first_where(Sprint::id.eq(sid) & Sprint::project_id.eq(issue.project_id)).await?
                else {
                    if source == IssueEditSource::Bulk {
                        return Err(laravel::abort_with(
                            422,
                            "Target sprint does not belong to this issue's project.",
                        ));
                    }
                    if source == IssueEditSource::Api {
                        invalid!(sprint_id => "Sprint does not belong to this project.");
                    }
                    invalid!(sprint_id => "Invalid sprint for this project.");
                };
                if sp.state == SprintState::Closed {
                    if source == IssueEditSource::Bulk {
                        return Err(laravel::abort_with(422, "Cannot move issues into a closed sprint."));
                    }
                    if source == IssueEditSource::Api {
                        invalid!(sprint_id => "Cannot move issue into a closed sprint.");
                    }
                    invalid!(sprint_id => "Cannot move issues into a closed sprint.");
                }
            }
        }

        if let Sometimes::Present(ref comp_ids) = params.component_ids {
            let unique: Vec<u64> = comp_ids.iter().copied().collect::<HashSet<_>>().into_iter().collect();
            if !unique.is_empty() {
                let cnt = Component::query()
                    .filter(Component::project_id.eq(issue.project_id) & Component::id.is_in(&unique))
                    .count()
                    .await?;
                if cnt != unique.len() as u64 {
                    invalid!(component_ids => "One or more components do not belong to this project.");
                }
            }
        }

        if let Sometimes::Present(ref fv_ids) = params.fix_version_ids {
            let unique: Vec<u64> = fv_ids.iter().copied().collect::<HashSet<_>>().into_iter().collect();
            if !unique.is_empty() {
                let cnt = Version::query()
                    .filter(Version::project_id.eq(issue.project_id) & Version::id.is_in(&unique))
                    .count()
                    .await?;
                if cnt != unique.len() as u64 {
                    invalid!(fix_version_ids => "One or more fix versions do not belong to this project.");
                }
            }
        }

        if let Sometimes::Present(ref av_ids) = params.affects_version_ids {
            let unique: Vec<u64> = av_ids.iter().copied().collect::<HashSet<_>>().into_iter().collect();
            if !unique.is_empty() {
                let cnt = Version::query()
                    .filter(Version::project_id.eq(issue.project_id) & Version::id.is_in(&unique))
                    .count()
                    .await?;
                if cnt != unique.len() as u64 {
                    invalid!(affects_version_ids => "One or more affects versions do not belong to this project.");
                }
            }
        }

        let validated_type = if let Sometimes::Present(new_type_id) = params.issue_type_id
            && new_type_id != issue.issue_type_id
        {
            let new_type =
                IssueType::first_where(IssueType::id.eq(new_type_id) & IssueType::organization_id.eq(org_id))
                    .await?
                    .or_abort(422)?;
            if !project.allows_issue_type(new_type.id) {
                invalid!(issue_type_id => "This issue type is not available in this project.");
            }
            Some(new_type)
        } else {
            None
        };

        let validated_priority = if let Sometimes::Present(new_priority_id) = params.priority_id
            && new_priority_id != issue.priority_id
        {
            let new_prio =
                Priority::first_where(Priority::id.eq(new_priority_id) & Priority::organization_id.eq(org_id))
                    .await?
                    .or_abort(422)?;
            Some(new_prio)
        } else {
            None
        };

        if let Sometimes::Present(Some(rid)) = params.resolution_id
            && Some(rid) != issue.resolution_id
        {
            Resolution::first_where(Resolution::id.eq(rid) & Resolution::organization_id.eq(org_id))
                .await?
                .or_abort(422)?;
        }

        if let Sometimes::Present(Some(aid)) = params.assignee_id
            && Some(aid) != issue.assignee_id
        {
            let member = OrganizationMember::query()
                .filter(OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.eq(aid))
                .exists()
                .await?;
            if !member {
                invalid!(assignee_id => "Assignee must be a member of this organization.");
            }
        }

        if let Sometimes::Present(Some(tid)) = params.team_id
            && Some(tid) != issue.team_id
        {
            let exists = Team::query()
                .filter(Team::id.eq(tid) & Team::organization_id.eq(org_id))
                .exists()
                .await?;
            if !exists {
                invalid!(team_id => "Invalid team for this organization.");
            }
        }

        let changes_parent_or_epic = !params.parent_id.is_missing() || !params.epic_id.is_missing();
        let next_security = params.security_level_id.present().copied().unwrap_or(issue.security_level_id);
        let resolved_hierarchy_val = if validated_type.is_some()
            || changes_parent_or_epic
            || (source != IssueEditSource::Internal && checks_hierarchy)
        {
            let current_type = IssueType::find_or_fail(issue.issue_type_id).await?;
            let issue_type = validated_type.as_ref().unwrap_or(&current_type);
            let was_subtask = current_type.is_subtask || current_type.hierarchy_level == 0;
            let is_subtask = issue_type.is_subtask || issue_type.hierarchy_level == 0;
            let was_epic = !was_subtask && current_type.hierarchy_level >= 2;
            let is_epic = !is_subtask && issue_type.hierarchy_level >= 2;
            let becomes_epic = !was_epic && is_epic;
            let leaving_subtask = source != IssueEditSource::Internal && was_subtask && !is_subtask;
            let next_parent = params.parent_id.present().copied().unwrap_or(if leaving_subtask { None } else { issue.parent_id });
            let next_epic = match params.epic_id {
                Sometimes::Present(v) => v,
                Sometimes::Missing => issue.epic_id,
            };
            if next_parent == Some(issue.id) || next_epic == Some(issue.id) {
                invalid!(parent_id => "An issue cannot be its own parent or epic.");
            }
            if source != IssueEditSource::Internal
                && was_subtask && next_security != issue.security_level_id
                && (leaving_subtask || next_parent != issue.parent_id)
                && let Some(parent_id) = issue.parent_id
            {
                let parent = lock_visible_subtask_parent(&project, actor, parent_id).await?;
                if parent.security_level_id.is_some() && parent.security_level_id != next_security {
                    invalid!(security_level_id => "Sub-tasks must retain their parent's security level.");
                }
            }
            if was_epic && !is_epic {
                let id = issue.id as i64;
                // A referenced Epic must keep its type even if the referring issue is in the trash.
                let has_children = db::query!(
                    "SELECT EXISTS (SELECT 1 FROM issues WHERE parent_id = {id} OR epic_id = {id})"
                )
                .scalar::<bool>()
                .await?
                .unwrap_or(false);
                if has_children {
                    invalid!(issue_type_id => "An Epic with child issues cannot change to a non-Epic type.");
                }
            }
            let becomes_subtask = source != IssueEditSource::Internal && is_subtask && validated_type.is_some();
            let changes_security = source != IssueEditSource::Internal
                && next_security.is_some()
                && next_security != issue.security_level_id;
            if becomes_subtask || changes_security {
                let id = issue.id as i64;
                let level = next_security.map(|level| level as i64);
                let incompatible_children = db::query!("SELECT EXISTS (
                    SELECT 1 FROM issues child JOIN issue_types t ON t.id = child.issue_type_id
                    WHERE child.parent_id = {id} AND child.deleted_at IS NULL
                    AND (t.is_subtask OR t.hierarchy_level = 0)
                    AND ({becomes_subtask} OR child.security_level_id IS DISTINCT FROM {level})
                )").scalar::<bool>().await?.unwrap_or(false);
                if incompatible_children {
                    if becomes_subtask {
                        invalid!(issue_type_id => "An issue with sub-tasks cannot become a sub-task.");
                    }
                    invalid!(security_level_id => "This security level would be incompatible with existing sub-tasks.");
                }
            }
            if becomes_epic {
                let requested_parent = params.parent_id.present().copied().flatten();
                let requested_epic = params.epic_id.present().copied().flatten();
                let retains_epic = !changes_parent_or_epic
                    && !was_subtask
                    && (next_parent.is_some() || next_epic.is_some());
                if let Some(pid) = requested_parent {
                    crate::actions::issues::hierarchy::check_hierarchy_cycle_and_depth(issue.id, pid, org_id).await?;
                    let hierarchy_actor = (source != IssueEditSource::Internal).then_some(actor);
                    Some(resolve_hierarchy(org_id, hierarchy_actor, issue_type, Some(pid), None).await?)
                } else if requested_epic.is_some() || retains_epic {
                    invalid!(issue_type_id => "Remove the parent Epic before changing this issue to an Epic.");
                } else {
                    Some((None, None))
                }
            } else if is_subtask && source != IssueEditSource::Internal {
                if let Some(pid) = next_parent {
                    crate::actions::issues::hierarchy::check_hierarchy_cycle_and_depth(issue.id, pid, org_id).await?;
                }
                Some(resolve_user_subtask_hierarchy(&project, &issue, actor, next_parent, next_security).await?)
            } else if changes_parent_or_epic || leaving_subtask {
                let hierarchy_actor = (source != IssueEditSource::Internal).then_some(actor);
                let (parent, epic) = if hierarchy_actor.is_some() && changes_parent_or_epic {
                    // Standard issues store the same link in both fields. Omitted aliases must not override edits.
                    (params.parent_id.present().copied().flatten(), params.epic_id.present().copied().flatten())
                } else {
                    (next_parent, next_epic)
                };
                if let Some(pid) = parent.or(epic) {
                    crate::actions::issues::hierarchy::check_hierarchy_cycle_and_depth(issue.id, pid, org_id).await?;
                }
                Some(resolve_hierarchy(org_id, hierarchy_actor, issue_type, parent, epic).await?)
            } else {
                None
            }
        } else {
            None
        };

        if let Sometimes::Present(next_sec_id) = params.security_level_id
            && next_sec_id != issue.security_level_id
            && let Some(lid) = next_sec_id
        {
            let Some(scheme_id) = project.issue_security_scheme_id else {
                invalid!(security_level_id => "Project has no issue security scheme configured.");
            };
            let valid = IssueSecurityLevel::query()
                .filter(IssueSecurityLevel::id.eq(lid) & IssueSecurityLevel::issue_security_scheme_id.eq(scheme_id))
                .shared_lock()
                .first()
                .await?;
            if valid.is_none() {
                invalid!(security_level_id => "Security level does not belong to this project's security scheme.");
            }
        }

        if let (Some(next), Some(project)) = (&validated_type, &locked_project) {
            actor.authorize(IssuePolicy::view, &issue).await?;
            actor.authorize(IssuePolicy::update, &issue).await?;
            laravel::abort_unless(project.allows_issue_type(next.id) && issue.archived_at.is_none(), 422)?;
            let final_status = params.status_id.present().copied().unwrap_or(issue.status_id);
            if final_status != issue.status_id {
                actor.authorize(IssuePolicy::transition, &issue).await?;
            }
            let source = (final_status != issue.status_id).then_some((project, issue.issue_type_id));
            WorkflowEngine::permit_status_mapping(source, (project, next.id), final_status).await?;
        }
        let old_epic_id = issue.epic_id;
        let old_parent_id = issue.parent_id;

        let mut updated_fields: Vec<String> = Vec::new();
        let mut assignee_changed = false;
        let mut board_moved = false;
        let mut transition_comment_id: Option<u64> = None;
        let mut transition_comment_excerpt: Option<String> = None;
        let api_transition =
            source == IssueEditSource::Api && params.status_id.present().is_some_and(|&id| id != issue.status_id);

        // Route status changes strictly through WorkflowEngine
        if let Sometimes::Present(new_status_id) = params.status_id
            && new_status_id != issue.status_id
        {
            let mut fields_map = HashMap::new();
            if let Sometimes::Present(ref raw_cfs) = params.custom_fields {
                for (k, v) in raw_cfs {
                    fields_map.insert(k.clone(), v.clone());
                }
            }
            let mut t_input = TransitionInput {
                transition_id: None,
                to_status_id: Some(new_status_id),
                resolution_id: params.resolution_id.present().copied().flatten(),
                assignee_id: params.assignee_id.present().copied().flatten(),
                priority_id: params.priority_id.present().copied(),
                team_id: params.team_id.present().copied().flatten(),
                epic_id: params.epic_id.present().copied().flatten(),
                story_points: params.story_points.present().copied().flatten(),
                original_estimate_minutes: params.original_estimate_minutes.present().copied().flatten(),
                remaining_estimate_minutes: params.remaining_estimate_minutes.present().copied().flatten(),
                start_date: params.start_date.present().copied().flatten(),
                due_date: params.due_date.present().copied().flatten(),
                comment: None,
                fields: fields_map,
            };
            if api_transition {
                t_input = TransitionInput {
                    to_status_id: t_input.to_status_id,
                    resolution_id: t_input.resolution_id,
                    assignee_id: t_input.assignee_id,
                    ..Default::default()
                };
            }

            let result = if source == IssueEditSource::Internal {
                WorkflowEngine::execute_internal_transition_in_tx(issue, actor, t_input).await
            } else {
                WorkflowEngine::execute_transition_in_tx(issue, actor, t_input).await
            };
            let outcome: TransitionTxOutcome = match result {
                Ok(out) => out,
                Err(err) if api_transition => return Err(err.into_laravel_error()),
                Err(TransitionError::NotFound) => return Err(laravel::abort(404)),
                Err(TransitionError::Forbidden(_)) => return Err(laravel::abort(403)),
                Err(TransitionError::Validation { message, .. }) => {
                    invalid!(status_id => message);
                }
                Err(TransitionError::Internal(err)) => return Err(err),
            };
            issue = outcome.issue;
            assignee_changed |= outcome.assignee_changed;
            transition_comment_id = outcome.created_comment_id;
            transition_comment_excerpt = outcome.comment_excerpt;
            for f in outcome.updated_fields {
                if !updated_fields.contains(&f) {
                    updated_fields.push(f);
                }
            }
            board_moved = true;
        }

        if let Sometimes::Present(ref summary) = params.summary
            && update_summary_in_tx(&mut issue, actor_id, summary).await?
        {
            updated_fields.push("summary".into());
        }

        if let Some(new_type) = validated_type
            && new_type.id != issue.issue_type_id
        {
            let old_type = IssueType::find(issue.issue_type_id).await?;
            let old_id = issue.issue_type_id;
            update!(issue {
                issue_type_id: new_type.id,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "issue_type_id",
                Some(json!(old_id)),
                Some(json!(new_type.id)),
                old_type.map(|t| t.name),
                Some(new_type.name),
            )
            .await?;
            updated_fields.push("issue_type_id".into());
        }

        if let Some(new_prio) = validated_priority
            && new_prio.id != issue.priority_id
        {
            let old_prio = Priority::find(issue.priority_id).await?;
            let old_id = issue.priority_id;
            update!(issue {
                priority_id: new_prio.id,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "priority_id",
                Some(json!(old_id)),
                Some(json!(new_prio.id)),
                old_prio.map(|p| p.name),
                Some(new_prio.name),
            )
            .await?;
            updated_fields.push("priority_id".into());
        }

        if let Sometimes::Present(new_res_id) = params.resolution_id
            && new_res_id != issue.resolution_id
        {
            let old_res = match issue.resolution_id {
                Some(id) => Resolution::find(id).await?.map(|r| r.name),
                None => None,
            };
            let new_res = match new_res_id {
                Some(id) => Resolution::find(id).await?.map(|r| r.name),
                None => None,
            };
            let old_id = issue.resolution_id;
            update!(issue {
                resolution_id: new_res_id,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "resolution_id",
                old_id.map(|id| json!(id)),
                new_res_id.map(|id| json!(id)),
                old_res,
                new_res,
            )
            .await?;
            if !updated_fields.contains(&"resolution_id".to_owned()) {
                updated_fields.push("resolution_id".into());
            }
        }

        if let Sometimes::Present(new_assignee_id) = params.assignee_id
            && new_assignee_id != issue.assignee_id
        {
            let old_id = issue.assignee_id;
            let old_name = match old_id {
                Some(id) => User::find(id).await?.map(|u| u.name),
                None => None,
            };
            let new_name = match new_assignee_id {
                Some(id) => User::find(id).await?.map(|u| u.name),
                None => None,
            };
            update!(issue {
                assignee_id: new_assignee_id,
            })
            .await?;
            if let Some(aid) = new_assignee_id {
                IssueWatcher::watch(issue.id, aid).await?;
            }
            let runtime_assignment = record_activity(
                issue.id,
                actor_id,
                "assignee_id",
                old_id.map(|id| json!(id)),
                new_assignee_id.map(|id| json!(id)),
                old_name,
                new_name,
            )
            .await?;
            if matches!(source, IssueEditSource::Web | IssueEditSource::Api | IssueEditSource::Bulk)
                && automation_depth == 0
                && let Some(assignee) = new_assignee_id
            {
                crate::host::current()
                    .record_human_assignment(&runtime_assignment, actor, assignee)
                    .await?;
            }
            assignee_changed = true;
            if !updated_fields.contains(&"assignee_id".to_owned()) {
                updated_fields.push("assignee_id".into());
            }
        }

        if let Sometimes::Present(new_team_id) = params.team_id
            && new_team_id != issue.team_id
        {
            let old_id = issue.team_id;
            let old_name = match old_id {
                Some(id) => Team::find(id).await?.map(|t| t.name),
                None => None,
            };
            let new_name = match new_team_id {
                Some(id) => Team::find(id).await?.map(|t| t.name),
                None => None,
            };
            update!(issue { team_id: new_team_id }).await?;
            record_activity(
                issue.id,
                actor_id,
                "team_id",
                old_id.map(|id| json!(id)),
                new_team_id.map(|id| json!(id)),
                old_name,
                new_name,
            )
            .await?;
            updated_fields.push("team_id".into());
        }

        if let Some((resolved_parent, resolved_epic)) = resolved_hierarchy_val
            && (resolved_parent != issue.parent_id || resolved_epic != issue.epic_id)
        {
            let old_epic = issue.epic_id;
            update!(issue {
                parent_id: resolved_parent,
                epic_id: resolved_epic,
            })
            .await?;
            if resolved_epic != old_epic {
                sync_active_subtask_epics(&issue).await?;
                record_activity(
                    issue.id,
                    actor_id,
                    "epic_id",
                    old_epic.map(|id| json!(id)),
                    resolved_epic.map(|id| json!(id)),
                    old_epic.map(|id| format!("#{id}")),
                    resolved_epic.map(|id| format!("#{id}")),
                )
                .await?;
            }
            updated_fields.push("hierarchy".into());
        }

        if let Sometimes::Present(new_sprint_id) = params.sprint_id
            && new_sprint_id != issue.sprint_id
        {
            let old_sprint_id = issue.sprint_id;
            let old_name = match old_sprint_id {
                Some(id) => Sprint::find(id).await?.map(|s| s.name),
                None => None,
            };
            let new_name = match new_sprint_id {
                Some(id) => Sprint::find(id).await?.map(|s| s.name),
                None => None,
            };
            update!(issue {
                sprint_id: new_sprint_id,
            })
            .await?;
            let now = laravel::now();
            if let Some(old_sid) = old_sprint_id {
                create!(SprintEvent {
                    sprint_id: old_sid,
                    issue_id: issue.id,
                    event_type: SprintEventType::Removed,
                    story_points: issue.story_points,
                    occurred_at: &now,
                })
                .await?;
            }
            if let Some(new_sid) = new_sprint_id {
                create!(SprintEvent {
                    sprint_id: new_sid,
                    issue_id: issue.id,
                    event_type: SprintEventType::Added,
                    story_points: issue.story_points,
                    occurred_at: &now,
                })
                .await?;
            }
            record_activity(
                issue.id,
                actor_id,
                "sprint_id",
                old_sprint_id.map(|id| json!(id)),
                new_sprint_id.map(|id| json!(id)),
                old_name,
                new_name,
            )
            .await?;
            updated_fields.push("sprint_id".into());
            board_moved = true;
        }

        if let Sometimes::Present(sp) = params.story_points
            && sp != issue.story_points
        {
            let old = issue.story_points;
            update!(issue { story_points: sp }).await?;
            if let Some(sid) = issue.sprint_id {
                create!(SprintEvent {
                    sprint_id: sid,
                    issue_id: issue.id,
                    event_type: SprintEventType::PointsChanged,
                    story_points: sp,
                    occurred_at: laravel::now(),
                })
                .await?;
            }
            record_activity(
                issue.id,
                actor_id,
                "story_points",
                old.map(|v| json!(v)),
                sp.map(|v| json!(v)),
                old.map(|v| v.to_string()),
                sp.map(|v| v.to_string()),
            )
            .await?;
            if !updated_fields.contains(&"story_points".to_owned()) {
                updated_fields.push("story_points".into());
            }
        }

        if let Sometimes::Present(orig) = params.original_estimate_minutes
            && orig != issue.original_estimate_minutes
        {
            let old = issue.original_estimate_minutes;
            let rem = if issue.remaining_estimate_minutes.is_none() {
                orig
            } else {
                issue.remaining_estimate_minutes
            };
            update!(issue {
                original_estimate_minutes: orig,
                remaining_estimate_minutes: rem,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "original_estimate_minutes",
                old.map(|v| json!(v)),
                orig.map(|v| json!(v)),
                old.map(|v| format!("{v}m")),
                orig.map(|v| format!("{v}m")),
            )
            .await?;
            updated_fields.push("original_estimate_minutes".into());
        }

        if let Sometimes::Present(rem) = params.remaining_estimate_minutes
            && rem != issue.remaining_estimate_minutes
        {
            let old = issue.remaining_estimate_minutes;
            update!(issue {
                remaining_estimate_minutes: rem,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "remaining_estimate_minutes",
                old.map(|v| json!(v)),
                rem.map(|v| json!(v)),
                old.map(|v| format!("{v}m")),
                rem.map(|v| format!("{v}m")),
            )
            .await?;
            updated_fields.push("remaining_estimate_minutes".into());
        }

        if let Sometimes::Present(start_date) = params.start_date
            && start_date != issue.start_date
        {
            let old = issue.start_date;
            update!(issue { start_date }).await?;
            record_activity(
                issue.id,
                actor_id,
                "start_date",
                old.map(|d| json!(d.to_string())),
                start_date.map(|d| json!(d.to_string())),
                old.map(|d| d.to_string()),
                start_date.map(|d| d.to_string()),
            )
            .await?;
            updated_fields.push("start_date".into());
        }

        if let Sometimes::Present(due_date) = params.due_date
            && due_date != issue.due_date
        {
            let old = issue.due_date;
            update!(issue { due_date }).await?;
            record_activity(
                issue.id,
                actor_id,
                "due_date",
                old.map(|d| json!(d.to_string())),
                due_date.map(|d| json!(d.to_string())),
                old.map(|d| d.to_string()),
                due_date.map(|d| d.to_string()),
            )
            .await?;
            updated_fields.push("due_date".into());
        }

        if let Sometimes::Present(scheduling_mode) = params.scheduling_mode
            && scheduling_mode != issue.scheduling_mode
        {
            let old = issue.scheduling_mode;
            update!(issue { scheduling_mode }).await?;
            record_activity(
                issue.id,
                actor_id,
                "scheduling_mode",
                Some(json!(old)),
                Some(json!(scheduling_mode)),
                Some(format!("{old:?}")),
                Some(format!("{scheduling_mode:?}")),
            )
            .await?;
            updated_fields.push("scheduling_mode".into());
        }

        if let Sometimes::Present(constraint_type) = params.constraint_type
            && constraint_type != issue.constraint_type
        {
            let old = issue.constraint_type;
            let clear_date = matches!(
                constraint_type,
                ScheduleConstraintType::Asap | ScheduleConstraintType::Alap
            );
            if clear_date {
                update!(issue {
                    constraint_type,
                    constraint_date: None,
                })
                .await?;
            } else {
                update!(issue { constraint_type }).await?;
            }
            record_activity(
                issue.id,
                actor_id,
                "constraint_type",
                Some(json!(old)),
                Some(json!(constraint_type)),
                Some(format!("{old:?}")),
                Some(format!("{constraint_type:?}")),
            )
            .await?;
            updated_fields.push("constraint_type".into());
        }

        if let Sometimes::Present(constraint_date) = params.constraint_date
            && constraint_date != issue.constraint_date
        {
            let old = issue.constraint_date;
            update!(issue { constraint_date }).await?;
            record_activity(
                issue.id,
                actor_id,
                "constraint_date",
                old.map(|d| json!(d.to_string())),
                constraint_date.map(|d| json!(d.to_string())),
                old.map(|d| d.to_string()),
                constraint_date.map(|d| d.to_string()),
            )
            .await?;
            updated_fields.push("constraint_date".into());
        }

        if let Sometimes::Present(deadline_date) = params.deadline_date
            && deadline_date != issue.deadline_date
        {
            let old = issue.deadline_date;
            update!(issue { deadline_date }).await?;
            record_activity(
                issue.id,
                actor_id,
                "deadline_date",
                old.map(|d| json!(d.to_string())),
                deadline_date.map(|d| json!(d.to_string())),
                old.map(|d| d.to_string()),
                deadline_date.map(|d| d.to_string()),
            )
            .await?;
            updated_fields.push("deadline_date".into());
        }

        if let Sometimes::Present(task_type) = params.task_type
            && task_type != issue.task_type
        {
            let old = issue.task_type;
            update!(issue { task_type }).await?;
            record_activity(
                issue.id,
                actor_id,
                "task_type",
                Some(json!(old)),
                Some(json!(task_type)),
                Some(format!("{old:?}")),
                Some(format!("{task_type:?}")),
            )
            .await?;
            updated_fields.push("task_type".into());
        }

        if let Sometimes::Present(effort_driven) = params.effort_driven
            && effort_driven != issue.effort_driven
        {
            let old = issue.effort_driven;
            update!(issue { effort_driven }).await?;
            record_activity(
                issue.id,
                actor_id,
                "effort_driven",
                Some(json!(old)),
                Some(json!(effort_driven)),
                Some(old.to_string()),
                Some(effort_driven.to_string()),
            )
            .await?;
            updated_fields.push("effort_driven".into());
        }

        if let Sometimes::Present(is_inactive) = params.is_inactive
            && is_inactive != issue.is_inactive
        {
            let old = issue.is_inactive;
            update!(issue { is_inactive }).await?;
            record_activity(
                issue.id,
                actor_id,
                "is_inactive",
                Some(json!(old)),
                Some(json!(is_inactive)),
                Some(old.to_string()),
                Some(is_inactive.to_string()),
            )
            .await?;
            updated_fields.push("is_inactive".into());
        }

        if let Sometimes::Present(percent_complete_mode) = params.percent_complete_mode
            && percent_complete_mode != issue.percent_complete_mode
        {
            let old = issue.percent_complete_mode;
            update!(issue { percent_complete_mode }).await?;
            record_activity(
                issue.id,
                actor_id,
                "percent_complete_mode",
                Some(json!(old)),
                Some(json!(percent_complete_mode)),
                Some(format!("{old:?}")),
                Some(format!("{percent_complete_mode:?}")),
            )
            .await?;
            updated_fields.push("percent_complete_mode".into());
        }

        if let Sometimes::Present(manual_percent_complete) = params.manual_percent_complete {
            if let Some(pct) = manual_percent_complete
                && !(0..=100).contains(&pct)
            {
                invalid!(manual_percent_complete => "Percent complete must be between 0 and 100.");
            }
            if manual_percent_complete != issue.manual_percent_complete {
                let old = issue.manual_percent_complete;
                update!(issue { manual_percent_complete }).await?;
                record_activity(
                    issue.id,
                    actor_id,
                    "manual_percent_complete",
                    old.map(|v| json!(v)),
                    manual_percent_complete.map(|v| json!(v)),
                    old.map(|v| format!("{v}%")),
                    manual_percent_complete.map(|v| format!("{v}%")),
                )
                .await?;
                updated_fields.push("manual_percent_complete".into());
            }
        }

        if let Sometimes::Present(duration_minutes) = params.duration_minutes {
            if let Some(mins) = duration_minutes
                && mins < 0
            {
                invalid!(duration_minutes => "Duration cannot be negative.");
            }
            if duration_minutes != issue.duration_minutes {
                let old = issue.duration_minutes;
                update!(issue { duration_minutes }).await?;
                record_activity(
                    issue.id,
                    actor_id,
                    "duration_minutes",
                    old.map(|v| json!(v)),
                    duration_minutes.map(|v| json!(v)),
                    old.map(|v| format!("{v}m")),
                    duration_minutes.map(|v| format!("{v}m")),
                )
                .await?;
                updated_fields.push("duration_minutes".into());
            }
        }

        if let Sometimes::Present(duration_unit) = params.duration_unit
            && duration_unit != issue.duration_unit
        {
            update!(issue { duration_unit }).await?;
            updated_fields.push("duration_unit".into());
        }

        if let Sometimes::Present(duration_basis) = params.duration_basis
            && duration_basis != issue.duration_basis
        {
            update!(issue { duration_basis }).await?;
            updated_fields.push("duration_basis".into());
        }

        if let Sometimes::Present(is_milestone) = params.is_milestone
            && is_milestone != issue.is_milestone
        {
            let old = issue.is_milestone;
            update!(issue { is_milestone }).await?;
            record_activity(
                issue.id,
                actor_id,
                "is_milestone",
                Some(json!(old)),
                Some(json!(is_milestone)),
                Some(old.to_string()),
                Some(is_milestone.to_string()),
            )
            .await?;
            updated_fields.push("is_milestone".into());
        }

        if let Sometimes::Present(leveling_delay_minutes) = params.leveling_delay_minutes {
            if leveling_delay_minutes < 0 {
                invalid!(leveling_delay_minutes => "Leveling delay cannot be negative.");
            }
            if leveling_delay_minutes != issue.leveling_delay_minutes {
                let old = issue.leveling_delay_minutes;
                update!(issue { leveling_delay_minutes }).await?;
                record_activity(
                    issue.id,
                    actor_id,
                    "leveling_delay_minutes",
                    Some(json!(old)),
                    Some(json!(leveling_delay_minutes)),
                    Some(format!("{old}m")),
                    Some(format!("{leveling_delay_minutes}m")),
                )
                .await?;
                updated_fields.push("leveling_delay_minutes".into());
            }
        }

        if let Sometimes::Present(rollup_progress_mode) = params.rollup_progress_mode
            && rollup_progress_mode != issue.rollup_progress_mode
        {
            update!(issue { rollup_progress_mode }).await?;
            crate::actions::issues::hierarchy::recalculate_single_parent_rollup(issue.id).await?;
            updated_fields.push("rollup_progress_mode".into());
        }

        if let Sometimes::Present(is_on_hold) = params.is_on_hold
            && is_on_hold != issue.is_on_hold
        {
            let old = issue.is_on_hold;
            update!(issue { is_on_hold }).await?;
            record_activity(
                issue.id,
                actor_id,
                "is_on_hold",
                Some(json!(old)),
                Some(json!(is_on_hold)),
                Some(old.to_string()),
                Some(is_on_hold.to_string()),
            )
            .await?;
            updated_fields.push("is_on_hold".into());
        }

        if let Sometimes::Present(on_hold_reason) = params.on_hold_reason {
            let clean = on_hold_reason
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            if clean != issue.on_hold_reason {
                update!(issue { on_hold_reason: clean }).await?;
                updated_fields.push("on_hold_reason".into());
            }
        }

        if let Sometimes::Present(label_names) = params.labels {
            let normalized_labels = crate::services::quick_actions::normalize_scoped_labels(label_names);
            let mut label_ids = Vec::new();
            for name in normalized_labels {
                let label = match Label::first_where(Label::organization_id.eq(org_id) & Label::name.eq(&name)).await? {
                    Some(existing) => existing,
                    None => {
                        create!(Label {
                            organization_id: org_id,
                            name: &name,
                            color: Some("#0C66E4"),
                        })
                        .await?
                    }
                };
                label_ids.push(label.id);
            }
            issue.labels().sync(&label_ids).await?;
            updated_fields.push("labels".into());
        }

        if let Sometimes::Present(comp_ids) = params.component_ids {
            issue.components().sync(&comp_ids).await?;
            updated_fields.push("components".into());
        }
        if let Sometimes::Present(fv_ids) = params.fix_version_ids {
            issue.fix_versions().sync(&fv_ids).await?;
            updated_fields.push("fix_versions".into());
        }
        if let Sometimes::Present(av_ids) = params.affects_version_ids {
            issue.affects_versions().sync(&av_ids).await?;
            updated_fields.push("affects_versions".into());
        }

        if let Sometimes::Present(next_sec_id) = params.security_level_id
            && next_sec_id != issue.security_level_id
        {
            let old_id = issue.security_level_id;
            update!(issue {
                security_level_id: next_sec_id,
            })
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "security_level_id",
                old_id.map(|id| json!(id)),
                next_sec_id.map(|id| json!(id)),
                None,
                None,
            )
            .await?;
            updated_fields.push("security_level_id".into());
        }

        if !prepared_custom_fields.is_empty()
            && (api_transition || !updated_fields.iter().any(|field| field == "custom_fields"))
        {
            if let Some(raw_cf) = params.custom_fields.present()
                && !matches!(source, IssueEditSource::Internal | IssueEditSource::Automation(_))
            {
                let proj_for_sm = Project::find_or_fail(issue.project_id).await?;
                crate::services::field_rules::validate_custom_field_state_machines(
                    actor,
                    &proj_for_sm,
                    &issue,
                    &issue.custom_fields,
                    raw_cf,
                    false,
                )
                .await?;
            }
            let old_cf = issue.custom_fields.clone();
            let next_cf =
                CustomFieldService::sync_values_in_tx(issue.id, &issue.custom_fields, &prepared_custom_fields).await?;
            issue.custom_fields = next_cf;
            CustomFieldService::record_custom_field_activities_in_tx(
                issue.id,
                Some(actor_id),
                ActivityAction::Updated,
                &old_cf,
                &prepared_custom_fields,
            )
            .await?;
            record_activity(
                issue.id,
                actor_id,
                "custom_fields",
                None,
                None,
                None,
                Some("Updated custom fields".to_owned()),
            )
            .await?;
            if !updated_fields.iter().any(|field| field == "custom_fields") {
                updated_fields.push("custom_fields".into());
            }
        }

        if old_parent_id != issue.parent_id {
            crate::actions::issues::hierarchy::recalculate_ancestor_rollups(old_parent_id).await?;
            crate::actions::issues::hierarchy::recalculate_ancestor_rollups(issue.parent_id).await?;
        } else if issue.parent_id.is_some()
            && updated_fields.iter().any(|f| {
                matches!(
                    f.as_str(),
                    "status_id"
                        | "start_date"
                        | "due_date"
                        | "original_estimate_minutes"
                        | "manual_percent_complete"
                        | "time_spent_minutes"
                )
            })
        {
            crate::actions::issues::hierarchy::recalculate_ancestor_rollups(issue.parent_id).await?;
        }

        if !updated_fields.is_empty() {
            let computed_cf = crate::services::formula_engine::recalculate_issue_computed_fields(&issue).await?;
            issue.custom_fields = computed_cf;
            if let Some(pid) = issue.parent_id
                && let Some(parent_issue) = Issue::find(pid).await?
            {
                let _ = crate::services::formula_engine::recalculate_issue_computed_fields(&parent_issue).await?;
            }
        }

        Ok((
            issue,
            updated_fields,
            assignee_changed,
            board_moved,
            transition_comment_id,
            transition_comment_excerpt,
            old_epic_id,
            old_parent_id,
        ))
    })
    .await?;

    let issue_event = (!updated_fields.is_empty()).then(|| IssueUpdated {
        issue_id: updated_issue.id,
        organization_id: updated_issue.organization_id,
        project_id: updated_issue.project_id,
        issue_key: updated_issue.key.clone(),
        actor_id,
        updated_fields,
        description_version: updated_issue.description_version,
        assignee_changed,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth,
    });

    let board_event = board_moved.then(|| BoardCardMoved {
        project_id: updated_issue.project_id,
        issue_id: updated_issue.id,
        issue_key: updated_issue.key.clone(),
        status_id: updated_issue.status_id,
        sprint_id: updated_issue.sprint_id,
        rank: updated_issue.rank.clone(),
        actor_id,
    });

    let comment_event = transition_comment_id.map(|cid| {
        let excerpt = transition_comment_excerpt.unwrap_or_else(|| "Transition comment".to_owned());
        IssueCommented {
            issue_id: updated_issue.id,
            comment_id: cid,
            organization_id: updated_issue.organization_id,
            project_id: updated_issue.project_id,
            issue_key: updated_issue.key.clone(),
            actor_id,
            excerpt,
            mentioned_user_ids: Vec::new(),
            mentioned_team_ids: Vec::new(),
            automation_depth,
        }
    });

    let mut old_target_ids = Vec::new();
    if let Some(eid) = old_epic_id
        && Some(eid) != updated_issue.epic_id
    {
        old_target_ids.push(eid);
    }
    if let Some(pid) = old_parent_id
        && Some(pid) != updated_issue.parent_id
        && !old_target_ids.contains(&pid)
    {
        old_target_ids.push(pid);
    }
    let rollup_issue = updated_issue.clone();
    db::after_commit(async move || {
        if let Some(event) = issue_event {
            let _ = broadcast::event(event).to_others().await;
        }
        if let Some(event) = board_event {
            let _ = broadcast::event(event).to_others().await;
        }
        if let Some(event) = comment_event {
            let _ = broadcast::event(event).to_others().await;
        }
        let rollup = db::transaction(async |_| {
            crate::host::current()
                .recalculate_goal_rollups_for_issue(&rollup_issue)
                .await?;
            if !old_target_ids.is_empty() {
                crate::host::current()
                    .recalculate_goal_rollups(&old_target_ids, &[])
                    .await?;
            }
            Ok(())
        })
        .await;
        if let Err(error) = rollup {
            tracing::warn!(issue_id, %error, "Could not recalculate goals after issue update");
        }
        Ok(())
    })
    .await?;

    Ok(updated_issue)
}

pub async fn sync_active_subtask_epics(parent: &Issue) -> laravel::Result<()> {
    let parent_id = parent.id as i64;
    let project_id = parent.project_id as i64;
    let organization_id = parent.organization_id as i64;
    let epic_id = parent.epic_id.map(|id| id as i64);
    let now = laravel::now();
    // The project lock serializes reparenting and recovery; the child's Epic is derived from its parent.
    db::query!(
        "UPDATE issues child SET epic_id = {epic_id}, updated_at = {now}
         FROM issue_types t
         WHERE child.parent_id = {parent_id} AND child.project_id = {project_id}
           AND child.organization_id = {organization_id} AND child.id <> {parent_id}
           AND child.issue_type_id = t.id AND (t.is_subtask OR t.hierarchy_level = 0)
           AND child.deleted_at IS NULL AND child.archived_at IS NULL
           AND child.epic_id IS DISTINCT FROM {epic_id}"
    )
    .update()
    .await?;
    Ok(())
}

pub async fn update_description_optimistic(
    issue: Issue,
    actor: &User,
    description_json: Option<Value>,
    expected_version: i32,
) -> laravel::Result<Result<Issue, DescriptionConflictPayload>> {
    let description_text = description_json
        .as_ref()
        .map(tiptap::extract_text)
        .filter(|s| !s.is_empty());

    let mentions = description_json
        .as_ref()
        .map(tiptap::extract_mentions)
        .unwrap_or_default();

    let iid = issue.id as i64;
    let issue_id = issue.id;
    let actor_id = actor.id;
    let now = laravel::now();

    let tx_outcome = db::transaction(async |_| {
        let current = db::query!("SELECT * FROM issues WHERE id = {iid} FOR UPDATE")
            .select_one_as::<Issue>()
            .await?
            .or_abort(404)?;
        laravel::abort_unless(current.organization_id == issue.organization_id, 404)?;
        authorize_issue_edit(actor, &current, false).await?;
        if current.project_id != issue.project_id {
            return Err(laravel::abort_with(409, "Issue changed projects. Refresh and retry."));
        }
        if current.description_version != expected_version {
            let last_activity = IssueActivity::query()
                .filter(IssueActivity::issue_id.eq(issue_id) & IssueActivity::field_name.eq("description"))
                .order_by(IssueActivity::id.desc())
                .with(IssueActivity::actor)
                .first()
                .await?;
            let updated_by = last_activity.and_then(|a| a.actor.as_ref().map(|u| u.name.clone()));
            return Ok(Err(DescriptionConflictPayload {
                conflict: true,
                current_description_version: current.description_version,
                current_description_json: current.description_json,
                updated_by,
                updated_at: current.updated_at,
            }));
        }

        let (mentioned_user_ids, mentioned_team_ids) =
            resolve_mentioned_targets(current.organization_id, &mentions).await?;
        let refreshed = db::query!(
            "UPDATE issues
             SET description_json = {description_json},
                 description_text = {description_text},
                 description_version = description_version + 1,
                 updated_at = {now}
             WHERE id = {iid} AND description_version = {expected_version}
             RETURNING *"
        )
        .update_returning_as::<Issue>()
        .await?
        .or_abort(409)?;

        for &uid in &mentioned_user_ids {
            IssueWatcher::watch(issue_id, uid).await?;
        }

        record_activity(
            issue_id,
            actor_id,
            "description",
            None,
            None,
            None,
            Some("Updated description".to_owned()),
        )
        .await?;

        Ok(Ok((refreshed, mentioned_user_ids, mentioned_team_ids)))
    })
    .await?;

    let (refreshed, mentioned_user_ids, mentioned_team_ids) = match tx_outcome {
        Ok(updated) => updated,
        Err(conflict) => return Ok(Err(conflict)),
    };

    let event = IssueUpdated {
        issue_id: refreshed.id,
        organization_id: refreshed.organization_id,
        project_id: refreshed.project_id,
        issue_key: refreshed.key.clone(),
        actor_id,
        updated_fields: vec!["description".into()],
        description_version: refreshed.description_version,
        assignee_changed: false,
        mentioned_user_ids,
        mentioned_team_ids,
        automation_depth: 0,
    };
    db::after_commit(async move || {
        let _ = broadcast::event(event).to_others().await;
        Ok(())
    })
    .await?;

    Ok(Ok(refreshed))
}

/// Write a summary and its domain history under the caller's issue lock.
pub async fn update_summary_in_tx(issue: &mut Issue, actor_id: u64, summary: &str) -> laravel::Result<bool> {
    let trimmed = summary.trim().to_owned();
    if trimmed == issue.summary {
        return Ok(false);
    }
    let old = issue.summary.clone();
    update!(issue { summary: &trimmed }).await?;
    record_activity(
        issue.id,
        actor_id,
        "summary",
        Some(json!(old)),
        Some(json!(trimmed)),
        Some(old),
        Some(trimmed),
    )
    .await?;
    Ok(true)
}

pub async fn record_activity(
    issue_id: u64,
    actor_id: u64,
    field_name: &str,
    old_value: Option<Value>,
    new_value: Option<Value>,
    old_display: Option<String>,
    new_display: Option<String>,
) -> laravel::Result<IssueActivity> {
    let activity = create!(IssueActivity {
        issue_id,
        actor_id: Some(actor_id),
        action: ActivityAction::Updated,
        field_name: Some(field_name),
        old_value,
        new_value,
        old_display,
        new_display,
        created_at: laravel::now(),
    })
    .await?;
    crate::host::current().enqueue_agent_delivery(&activity).await?;
    Ok(activity)
}

pub async fn record_status_history_transition(
    issue_id: u64,
    from_status_id: Option<u64>,
    to_status_id: u64,
) -> laravel::Result<()> {
    let now: Timestamp = laravel::now().into();
    let iid = issue_id as i64;
    db::query!(
        "UPDATE issue_status_histories
         SET exited_at = {now},
             duration_seconds = GREATEST(0, EXTRACT(EPOCH FROM ({now} - entered_at))::bigint)
         WHERE issue_id = {iid} AND exited_at IS NULL"
    )
    .update()
    .await?;

    create!(IssueStatusHistory {
        issue_id,
        from_status_id,
        to_status_id,
        entered_at: now,
    })
    .await?;
    Ok(())
}
