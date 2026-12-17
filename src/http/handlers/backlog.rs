use std::collections::{HashMap, HashSet};

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::actions::projects::create::ensure_project_default_board;
use crate::actions::sprints::complete::{SprintCompletionCountsDto, sprint_completion_counts};
use crate::actions::sprints::reorder::{ReorderIssueParams, reorder_issues};
use crate::http::handlers::boards::{EpicSummaryMini, build_board_issue_dtos};
use crate::models::{
    BoardQuickFilter, Component, ConfluenceInstance, ConfluenceSpaceMapping, Issue, IssueLink, IssueLinkType,
    IssuePolicy, IssueType, Label, OrganizationMember, Priority, Project, ProjectPolicy, Resolution, Sprint,
    SprintState, Status, StatusCategory, Team, User, UserSummary, Version,
};
use crate::services::board_filters::{BoardFilterContext, eval_jql_matching_ids, matches_filter_spec};
use crate::services::enterprise_integrations::{confluence_instance_to_dto, confluence_space_mapping_to_dto};
use crate::services::issue_security::IssueSecurityService;
use crate::services::jql_executor::{JqlExecError, JqlExecutor};
use crate::services::workflow_engine::{TransitionError, TransitionInput};

#[laravel::query]
pub struct BacklogQuery {
    pub qf: Option<String>,
    pub jql: Option<String>,
}

#[derive(Serialize)]
pub struct EpicBacklogProgressDto {
    pub id: u64,
    pub key: String,
    pub summary: String,
    pub color: String,
    pub total_count: usize,
    pub done_count: usize,
    pub total_points: f64,
    pub done_points: f64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RankIssueInput {
    #[serde(default)]
    pub sprint_id: Sometimes<Option<u64>>,
    pub target_sprint_id: Sometimes<Option<u64>>,
    #[serde(default)]
    pub issue_ids: Vec<u64>,
    pub target_status_id: Option<u64>,
    pub prev_issue_id: Option<u64>,
    pub next_issue_id: Option<u64>,
    pub position: Option<String>,
    pub transition_id: Option<u64>,
    pub resolution_id: Option<u64>,
    pub assignee_id: Option<u64>,
    pub priority_id: Option<u64>,
    pub team_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub story_points: Option<f64>,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    pub comment: Option<String>,
    #[serde(default)]
    pub fields: HashMap<String, Value>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<BacklogQuery>,
) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;
    let board = ensure_project_default_board(&project).await?;
    let quick_filters = BoardQuickFilter::query()
        .filter(BoardQuickFilter::board_id.eq(board.id))
        .order_by(BoardQuickFilter::position.asc())
        .order_by(BoardQuickFilter::id.asc())
        .get()
        .await?;

    let sprints = Sprint::query()
        .filter(
            Sprint::project_id.eq(project.id)
                & (Sprint::state.eq(SprintState::Active) | Sprint::state.eq(SprintState::Future)),
        )
        .order_by(Sprint::state.asc())
        .order_by(Sprint::position.asc())
        .order_by(Sprint::id.asc())
        .get()
        .await?;

    let closed_sprint_ids: HashSet<u64> = Sprint::query()
        .filter(Sprint::project_id.eq(project.id) & Sprint::state.eq(SprintState::Closed))
        .pluck(Sprint::id)
        .await?
        .into_iter()
        .collect();

    let issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id))
        .order_by(IssueType::hierarchy_level.desc())
        .order_by(IssueType::id)
        .get()
        .await?;
    let epic_type_ids: HashSet<u64> = issue_types
        .iter()
        .filter(|t| t.hierarchy_level >= 2)
        .map(|t| t.id)
        .collect();

    let raw_all_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
        .with((Issue::issue_type, Issue::status, Issue::priority))
        .order_by(Issue::rank.asc())
        .order_by(Issue::id.asc())
        .get()
        .await?;
    let all_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_all_issues).await?;

    let mut epics_map: HashMap<u64, EpicSummaryMini> = HashMap::new();
    let mut epic_stats: HashMap<u64, (usize, usize, f64, f64)> = HashMap::new();
    let mut subtask_counts: HashMap<u64, usize> = HashMap::new();

    for iss in &all_issues {
        if epic_type_ids.contains(&iss.issue_type_id) {
            epics_map.insert(
                iss.id,
                EpicSummaryMini {
                    id: iss.id,
                    key: iss.key.clone(),
                    summary: iss.summary.clone(),
                    color: iss.issue_type.color.clone(),
                },
            );
        } else if let Some(eid) = iss.epic_id {
            let entry = epic_stats.entry(eid).or_insert((0, 0, 0.0, 0.0));
            let pts = iss.story_points.unwrap_or(0.0);
            entry.0 += 1;
            entry.2 += pts;
            if iss.status.category == StatusCategory::Done {
                entry.1 += 1;
                entry.3 += pts;
            }
        }
        if let Some(pid) = iss.parent_id {
            *subtask_counts.entry(pid).or_insert(0) += 1;
        }
    }

    let used_type_ids: HashSet<u64> = all_issues.iter().map(|i| i.issue_type_id).collect();
    let issue_types: Vec<IssueType> = issue_types
        .into_iter()
        .filter(|t| project.allows_issue_type(t.id) || used_type_ids.contains(&t.id))
        .collect();

    let epics_progress: Vec<EpicBacklogProgressDto> = epics_map
        .values()
        .map(|ep| {
            let (total_count, done_count, total_points, done_points) =
                epic_stats.get(&ep.id).copied().unwrap_or((0, 0, 0.0, 0.0));
            EpicBacklogProgressDto {
                id: ep.id,
                key: ep.key.clone(),
                summary: ep.summary.clone(),
                color: ep.color.clone(),
                total_count,
                done_count,
                total_points,
                done_points,
            }
        })
        .collect();

    let mut backlog_candidates: Vec<Issue> = all_issues
        .into_iter()
        .filter(|i| !epic_type_ids.contains(&i.issue_type_id))
        .filter(|i| i.sprint_id.is_none_or(|sid| !closed_sprint_ids.contains(&sid)))
        .collect();

    let active_qf_ids: HashSet<u64> = query
        .qf
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter_map(|s| s.trim().parse::<u64>().ok())
        .filter(|id| quick_filters.iter().any(|qf| qf.id == *id))
        .collect();
    let active_qfs: Vec<&BoardQuickFilter> = quick_filters
        .iter()
        .filter(|qf| active_qf_ids.contains(&qf.id))
        .collect();
    let jql_query = query.jql.as_deref().map(str::trim).unwrap_or("").to_owned();

    let (jql_match_set, jql_error) = if jql_query.is_empty() {
        (None, None)
    } else {
        match JqlExecutor::matching_issue_ids_in_set(&user, project.organization_id, project.id, &jql_query).await {
            Ok(ids) => (Some(ids), None),
            Err(JqlExecError::Jql(err)) => (None, Some(err.to_string())),
            Err(JqlExecError::Framework(e)) => return Err(e),
        }
    };

    if !active_qfs.is_empty() || jql_match_set.is_some() {
        let raw_ids: Vec<u64> = backlog_candidates.iter().map(|i| i.id).collect();
        let filter_ctx = BoardFilterContext::load_for_issues(user.id, &raw_ids).await?;
        let mut qf_eval_sets: HashMap<u64, HashSet<u64>> = HashMap::new();
        for qf in &active_qfs {
            if let Some(ref jql_str) = qf.jql
                && !jql_str.trim().is_empty()
                && let Some(set) = eval_jql_matching_ids(&user, project.organization_id, project.id, jql_str).await?
            {
                qf_eval_sets.insert(qf.id, set);
            }
        }
        backlog_candidates.retain(|iss| {
            if let Some(ref set) = jql_match_set
                && !set.contains(&iss.id)
            {
                return false;
            }
            for qf in &active_qfs {
                if let Some(set) = qf_eval_sets.get(&qf.id) {
                    if !set.contains(&iss.id) {
                        return false;
                    }
                } else if !matches_filter_spec(iss, &qf.filter_spec, &filter_ctx) {
                    return false;
                }
            }
            true
        });
    }
    let active_qf_list: Vec<u64> = quick_filters
        .iter()
        .filter(|qf| active_qf_ids.contains(&qf.id))
        .map(|qf| qf.id)
        .collect();

    let candidate_ids: Vec<u64> = backlog_candidates.iter().map(|i| i.id).collect();
    let blocked_ids: HashSet<u64> = if candidate_ids.is_empty() {
        HashSet::new()
    } else {
        IssueLink::query()
            .filter(IssueLink::target_issue_id.is_in(&candidate_ids) & IssueLink::link_type.eq(IssueLinkType::Blocks))
            .pluck(IssueLink::target_issue_id)
            .await?
            .into_iter()
            .collect()
    };

    let issue_dtos = build_board_issue_dtos(
        &user,
        &project,
        backlog_candidates,
        &epics_map,
        &blocked_ids,
        &subtask_counts,
    )
    .await?;

    let statuses = Status::query()
        .filter(Status::organization_id.eq(project.organization_id))
        .order_by(Status::id)
        .get()
        .await?;
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let resolutions = Resolution::query()
        .filter(Resolution::organization_id.eq(project.organization_id))
        .order_by(Resolution::id)
        .get()
        .await?;
    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let users: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();
    let teams = Team::query()
        .filter(Team::organization_id.eq(project.organization_id))
        .order_by(Team::name)
        .get()
        .await?;
    let components = Component::query()
        .filter(Component::project_id.eq(project.id))
        .order_by(Component::name)
        .get()
        .await?;
    let versions = Version::query()
        .filter(Version::project_id.eq(project.id))
        .order_by(Version::id.desc())
        .get()
        .await?;
    let labels = Label::query()
        .filter(Label::organization_id.eq(project.organization_id))
        .order_by(Label::name)
        .get()
        .await?;

    let epics_mini: Vec<EpicSummaryMini> = epics_map.into_values().collect();
    let can_create = user.can(ProjectPolicy::create_issues, &project).await?;
    let creation_types: Vec<_> = issue_types
        .iter()
        .filter(|t| can_create && project.allows_issue_type(t.id) && !t.is_subtask)
        .collect();
    let permissions = json!({
        "canCreate": can_create,
        "canEdit": user.can(ProjectPolicy::edit_issues, &project).await?,
        "canTransition": user.can(ProjectPolicy::transition_issues, &project).await?,
        "canAssign": user.can(ProjectPolicy::assign_issues, &project).await?,
        "canManageSprints": user.can(ProjectPolicy::manage_sprints, &project).await?,
        "canAdminister": user.can(ProjectPolicy::administer, &project).await?,
    });

    let confluence_instances_raw = ConfluenceInstance::query()
        .filter(
            ConfluenceInstance::organization_id.eq(project.organization_id) & ConfluenceInstance::is_active.eq(true),
        )
        .order_by(ConfluenceInstance::name.asc())
        .get()
        .await?;
    let confluence_space_mappings_raw = ConfluenceSpaceMapping::query()
        .filter(ConfluenceSpaceMapping::project_id.eq(project.id))
        .order_by(ConfluenceSpaceMapping::space_key.asc())
        .get()
        .await?;
    let confluence_instances: Vec<Value> = confluence_instances_raw
        .iter()
        .map(confluence_instance_to_dto)
        .collect();
    let confluence_space_mappings: Vec<Value> = confluence_space_mappings_raw
        .iter()
        .map(|m| {
            let inst_name = confluence_instances_raw
                .iter()
                .find(|i| i.id == m.confluence_instance_id)
                .map(|i| i.name.as_str());
            confluence_space_mapping_to_dto(m, inst_name)
        })
        .collect();

    let mut sprint_counts: HashMap<u64, SprintCompletionCountsDto> = HashMap::new();
    for sp in &sprints {
        sprint_counts.insert(sp.id, sprint_completion_counts(sp, &project, &user).await?);
    }

    Ok(inertia::render(
        "Projects/Backlog",
        props! {
            "project" => project,
            "sprints" => sprints,
            "sprintCounts" => sprint_counts,
            "epics" => epics_progress,
            "issues" => issue_dtos,
            "permissions" => permissions,
            "quickFilters" => quick_filters,
            "activeQuickFilterIds" => active_qf_list,
            "jqlQuery" => jql_query,
            "jqlError" => jql_error,
            "confluenceInstances" => confluence_instances,
            "confluenceSpaceMappings" => confluence_space_mappings,
            "creationTypes" => creation_types,
            "metadata" => json!({
                "issueTypes": issue_types,
                "statuses": statuses,
                "priorities": priorities,
                "resolutions": resolutions,
                "users": users,
                "teams": teams,
                "epics": epics_mini,
                "components": components,
                "versions": versions,
                "labels": labels,
            }),
        },
    ))
}

pub async fn rank(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<RankIssueInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;
    let (form, request) = input.into_parts();

    let target_sprint_id = match (form.target_sprint_id, form.sprint_id) {
        (Sometimes::Present(id), _) | (_, Sometimes::Present(id)) => Some(id),
        _ => None,
    };
    let batch = !form.issue_ids.is_empty();
    if batch {
        let unique: HashSet<_> = form.issue_ids.iter().copied().collect();
        if unique.len() != form.issue_ids.len()
            || unique.len() > 100
            || !unique.contains(&issue.id)
            || [form.prev_issue_id, form.next_issue_id]
                .into_iter()
                .flatten()
                .any(|id| unique.contains(&id))
        {
            invalid!(issue_ids => "Select up to 100 distinct issues including the dragged issue, excluding its rank neighbors.");
        }
        if form.transition_id.is_some() || (target_sprint_id.is_some() && form.target_status_id.is_some()) {
            invalid!(issue_ids => "Move multiple issues within the board or between sprints in one operation.");
        }
    }
    let transition_input = if !batch && (form.target_status_id.is_some() || form.transition_id.is_some()) {
        Some(TransitionInput {
            transition_id: form.transition_id,
            to_status_id: form.target_status_id,
            resolution_id: form.resolution_id,
            assignee_id: form.assignee_id,
            priority_id: form.priority_id,
            team_id: form.team_id,
            epic_id: form.epic_id,
            story_points: form.story_points,
            original_estimate_minutes: None,
            remaining_estimate_minutes: None,
            start_date: form.start_date,
            due_date: form.due_date,
            comment: form.comment,
            fields: form.fields,
        })
    } else {
        None
    };

    let mut prev_issue_id = form.prev_issue_id;
    let mut next_issue_id = form.next_issue_id;
    if let Some(raw_pos) = form.position.as_deref() {
        let pos = raw_pos.trim().to_ascii_lowercase();
        if batch || prev_issue_id.is_some() || next_issue_id.is_some() {
            invalid!(position => "Do not combine position with batch issue_ids or explicit rank neighbors.");
        }
        let base_filter = Issue::project_id.eq(issue.project_id)
            & Issue::id.ne(issue.id)
            & Issue::archived_at.is_null()
            & Issue::deleted_at.is_null();
        let candidates = match pos.as_str() {
            "top" => {
                Issue::query()
                    .filter(base_filter)
                    .order_by(Issue::rank.asc())
                    .order_by(Issue::id.asc())
                    .limit(50)
                    .get()
                    .await?
            }
            "bottom" => {
                Issue::query()
                    .filter(base_filter)
                    .order_by(Issue::rank.desc())
                    .order_by(Issue::id.desc())
                    .limit(50)
                    .get()
                    .await?
            }
            _ => invalid!(position => "Position must be 'top' or 'bottom'."),
        };
        let visible_anchor = IssueSecurityService::filter_visible_issues(&user, issue.organization_id, candidates)
            .await?
            .into_iter()
            .next();
        if let Some(anchor) = visible_anchor {
            if pos == "top" {
                next_issue_id = Some(anchor.id);
            } else {
                prev_issue_id = Some(anchor.id);
            }
        }
    }

    let params = ReorderIssueParams {
        target_sprint_id,
        target_status_id: form.target_status_id,
        prev_issue_id,
        next_issue_id,
        transition_input,
    };
    let issue_ids = if batch { form.issue_ids } else { vec![issue.id] };
    let result = reorder_issues(issue.project_id, issue_ids, &user, params).await;

    match result {
        Ok(moved) => {
            if request.wants_json() && request.header("x-inertia").is_none() {
                let mut visible = Vec::new();
                for issue in moved {
                    if let Some(current) = Issue::find(issue.id).await?
                        && current.archived_at.is_none()
                        && user.can(IssuePolicy::view, &current).await?
                    {
                        visible.push(current);
                    }
                }
                let updated = if batch {
                    json!({ "issues": visible })
                } else {
                    visible.pop().map_or_else(|| json!({}), |issue| json!(issue))
                };
                Ok(Json(updated).into_response())
            } else {
                Ok(Redirect::back().into_response())
            }
        }
        Err(TransitionError::NotFound) => Err(laravel::abort(404)),
        Err(TransitionError::Forbidden(msg)) => {
            if request.wants_json() && request.header("x-inertia").is_none() {
                Ok((StatusCode::FORBIDDEN, Json(json!({ "error": msg }))).into_response())
            } else {
                Err(laravel::abort(403))
            }
        }
        Err(TransitionError::Validation {
            message,
            requires_screen,
            requires_comment,
            missing_fields,
            transition_fields,
        }) => Ok((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "message": message,
                "requires_screen": requires_screen,
                "requires_comment": requires_comment,
                "missing_fields": missing_fields,
                "transition_fields": transition_fields,
            })),
        )
            .into_response()),
        Err(TransitionError::Internal(err)) => Err(err),
    }
}
