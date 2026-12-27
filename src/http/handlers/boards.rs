use std::collections::{HashMap, HashSet};

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::actions::projects::create::ensure_project_default_board;
use crate::actions::sprints::complete::sprint_completion_counts;
use crate::models::{
    Board, BoardColumn, BoardQuickFilter, BoardType, Component, CustomField, Issue, IssueDevLink, IssueLink,
    IssueLinkType, IssueStatusHistory, IssueType, Label, Organization, OrganizationMember, OrganizationPolicy,
    Priority, Project, ProjectPolicy, Resolution, Sprint, SprintState, Status, StatusCategory, SwimlaneBy, Team, User,
    UserSummary, Version,
};
use crate::services::board_filters::{BoardFilterContext, eval_jql_matching_ids, matches_filter_spec};
use crate::services::jql_executor::{JqlExecError, JqlExecutor};
use crate::services::workflow_engine::{AvailableTransitionDto, TransitionResolver};

/// The most cards one board page sends; the page tells people how many it left out.
const BOARD_ISSUE_LIMIT: usize = 1000;

#[derive(Clone, Debug, Serialize)]
pub struct StatusTimeStatDto {
    pub status_id: u64,
    pub status_name: String,
    pub status_category: StatusCategory,
    pub total_seconds: i64,
    pub avg_seconds: i64,
    pub issue_count: usize,
}

#[derive(Clone, Serialize)]
pub struct EpicSummaryMini {
    pub id: u64,
    pub key: String,
    pub summary: String,
    pub color: String,
}

#[derive(Serialize)]
pub struct BoardIssueDto {
    pub id: u64,
    pub project_id: u64,
    pub key: String,
    pub summary: String,
    pub description_text: Option<String>,
    pub issue_type_id: u64,
    pub status_id: u64,
    pub priority_id: u64,
    pub resolution_id: Option<u64>,
    pub assignee_id: Option<u64>,
    pub team_id: Option<u64>,
    pub reporter_id: u64,
    pub parent_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub sprint_id: Option<u64>,
    pub rank: String,
    pub story_points: Option<f64>,
    pub due_date: Option<laravel::time::civil::Date>,
    pub start_date: Option<laravel::time::civil::Date>,
    pub resolved_at: Option<laravel::time::Timestamp>,
    pub updated_at: laravel::time::Timestamp,
    pub issue_type: IssueType,
    pub status: Status,
    pub priority: Priority,
    pub assignee: Option<UserSummary>,
    pub team: Option<Team>,
    pub labels: Vec<Label>,
    pub components: Vec<Component>,
    pub fix_versions: Vec<Version>,
    pub epic: Option<EpicSummaryMini>,
    pub is_blocked: bool,
    pub is_flagged: bool,
    pub is_on_hold: bool,
    pub on_hold_reason: Option<String>,
    pub custom_fields: serde_json::Value,
    pub subtask_count: usize,
    pub dev_links: Vec<IssueDevLink>,
    pub available_transitions: Vec<AvailableTransitionDto>,
}

#[laravel::query]
pub struct BoardShowQuery {
    pub qf: Option<String>,
    pub q: Option<String>,
    pub jql: Option<String>,
    pub pinned: Option<String>,
    pub board_query: Option<String>,
}

pub async fn build_board_issue_dtos(
    user: &User,
    project: &Project,
    mut issues: Vec<Issue>,
    epics_map: &HashMap<u64, EpicSummaryMini>,
    blocked_ids: &HashSet<u64>,
    subtask_counts: &HashMap<u64, usize>,
) -> laravel::Result<Vec<BoardIssueDto>> {
    let issue_ids: Vec<u64> = issues.iter().map(|i| i.id).collect();
    let mut dev_links_by_issue: HashMap<u64, Vec<IssueDevLink>> = HashMap::new();
    if !issue_ids.is_empty() {
        let links = IssueDevLink::query()
            .filter(IssueDevLink::issue_id.is_in(&issue_ids) & IssueDevLink::verified_source_association())
            .order_by(IssueDevLink::occurred_at.desc())
            .get()
            .await?;
        for dl in links {
            dev_links_by_issue.entry(dl.issue_id).or_default().push(dl);
        }
    }

    let mut home_projects: HashMap<u64, Project> = HashMap::new();
    home_projects.insert(project.id, project.clone());
    let extra_project_ids: Vec<u64> = issues
        .iter()
        .map(|i| i.project_id)
        .filter(|pid| *pid != project.id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if !extra_project_ids.is_empty() {
        for hp in Project::find_many(extra_project_ids).await? {
            home_projects.insert(hp.id, hp);
        }
    }

    issues
        .load((
            Issue::issue_type,
            Issue::status,
            Issue::priority,
            Issue::assignee,
            Issue::team,
            Issue::labels,
            Issue::components,
            Issue::fix_versions,
        ))
        .await?;

    let mut resolver = TransitionResolver::new(user);
    let mut out = Vec::with_capacity(issues.len());
    for iss in issues {
        let home_project = home_projects.get(&iss.project_id).unwrap_or(project);
        let transitions = resolver.available(home_project, &iss).await?;
        let epic = iss.epic_id.and_then(|eid| epics_map.get(&eid).cloned());
        let is_blocked =
            blocked_ids.contains(&iss.id) || iss.labels.iter().any(|l| l.name.eq_ignore_ascii_case("blocked"));
        let subtask_count = subtask_counts.get(&iss.id).copied().unwrap_or(0);

        out.push(BoardIssueDto {
            id: iss.id,
            project_id: iss.project_id,
            key: iss.key,
            summary: iss.summary,
            description_text: iss.description_text,
            issue_type_id: iss.issue_type_id,
            status_id: iss.status_id,
            priority_id: iss.priority_id,
            resolution_id: iss.resolution_id,
            assignee_id: iss.assignee_id,
            team_id: iss.team_id,
            reporter_id: iss.reporter_id,
            parent_id: iss.parent_id,
            epic_id: iss.epic_id,
            sprint_id: iss.sprint_id,
            rank: iss.rank,
            story_points: iss.story_points,
            due_date: iss.due_date,
            start_date: iss.start_date,
            resolved_at: iss.resolved_at,
            updated_at: iss.updated_at,
            issue_type: (*iss.issue_type).clone(),
            status: (*iss.status).clone(),
            priority: (*iss.priority).clone(),
            assignee: iss.assignee.as_ref().map(User::to_summary),
            team: iss.team.as_ref().cloned(),
            labels: iss.labels.to_vec(),
            components: iss.components.to_vec(),
            fix_versions: iss.fix_versions.to_vec(),
            epic,
            is_blocked,
            is_flagged: iss.is_flagged,
            is_on_hold: iss.is_on_hold,
            on_hold_reason: iss.on_hold_reason,
            custom_fields: iss.custom_fields,
            subtask_count,
            dev_links: dev_links_by_issue.remove(&iss.id).unwrap_or_default(),
            available_transitions: transitions,
        });
    }
    Ok(out)
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<BoardShowQuery>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    if let Some(home) = project.home_without_board() {
        return Ok(Redirect::to(format!("/projects/{}/{home}", project.id)).into_response());
    }
    ensure_organization_metadata_defaults(project.organization_id).await?;
    let board = ensure_project_default_board(&project).await?;
    Ok(Box::pin(render_project_board(user, project, board, query))
        .await?
        .into_response())
}

pub async fn show_for_board(
    Authenticated(user): Authenticated<User>,
    project: Project,
    board: Board,
    Query(query): Query<BoardShowQuery>,
) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    if board.project_id != Some(project.id) {
        return Err(laravel::abort(404));
    }
    ensure_organization_metadata_defaults(project.organization_id).await?;
    Box::pin(render_project_board(user, project, board, query)).await
}

pub async fn show_cross_project(
    Authenticated(user): Authenticated<User>,
    board: Board,
    request: Request,
) -> laravel::Result<Response> {
    if board.project_id.is_some() {
        return Err(laravel::abort(404));
    }
    user.authorize(crate::models::BoardPolicy::view, &board).await?;

    let effective_jql = if let Some(fid) = board.saved_filter_id {
        if let Some(sf) = crate::models::SavedFilter::find(fid).await?
            && user.can(crate::models::SavedFilterPolicy::view, &sf).await?
        {
            sf.jql
        } else {
            board.filter_jql.clone().unwrap_or_default()
        }
    } else {
        board.filter_jql.clone().unwrap_or_default()
    };

    let (issue_ids, _) = JqlExecutor::search_ids(&user, board.organization_id, None, &effective_jql, 500, 0, false)
        .await
        .map_err(|_| laravel::abort(422))?;

    let issues = if issue_ids.is_empty() {
        Vec::new()
    } else {
        Issue::query()
            .filter(Issue::id.is_in(&issue_ids))
            .with((
                Issue::issue_type,
                Issue::status,
                Issue::priority,
                Issue::assignee,
                Issue::labels,
            ))
            .order_by(Issue::rank.asc())
            .order_by(Issue::id.asc())
            .get()
            .await?
    };

    let columns = BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board.id))
        .order_by(BoardColumn::position.asc())
        .order_by(BoardColumn::id.asc())
        .get()
        .await?;

    let statuses = Status::query()
        .filter(Status::organization_id.eq(board.organization_id))
        .order_by(Status::id)
        .get()
        .await?;
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(board.organization_id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(board.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let members: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    let can_delete = user.can(crate::models::BoardPolicy::delete, &board).await?;
    let mut can_edit = user.can(crate::models::BoardPolicy::update, &board).await?;
    if !can_edit {
        let seen_pids: Vec<u64> = issues
            .iter()
            .map(|i| i.project_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if !seen_pids.is_empty() {
            for p in Project::find_many(seen_pids).await? {
                if user.can(ProjectPolicy::edit_issues, &p).await?
                    || user.can(ProjectPolicy::transition_issues, &p).await?
                {
                    can_edit = true;
                    break;
                }
            }
        }
    }

    let payload = json!({
        "board": board,
        "columns": columns,
        "issues": issues,
        "jql": effective_jql,
        "statuses": statuses,
        "priorities": priorities,
        "members": members,
        "canEdit": can_edit,
        "canDelete": can_delete,
    });
    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(payload).into_response());
    }
    Ok(inertia::render("Boards/CrossProject", props! { "boardData" => payload }).into_response())
}

async fn render_project_board(
    user: User,
    project: Project,
    board: Board,
    mut query: BoardShowQuery,
) -> laravel::Result<Page> {
    if query.board_query.is_none()
        && query.qf.is_none()
        && query.q.is_none()
        && query.jql.is_none()
        && let Some(id) = query.pinned.as_deref()
    {
        let preferences = super::project_preferences::load(&user, &project).await?;
        if preferences["pinnedViews"]
            .as_array()
            .is_some_and(|pins| pins.iter().any(|pin| pin["id"] == id && pin["kind"] == "board"))
        {
            let snapshot = &preferences["viewSettings"][id]["boardFilters"];
            query.q = snapshot["search"].as_str().map(str::to_owned);
            query.jql = snapshot["jql"].as_str().map(str::to_owned);
            query.qf = snapshot["quickFilterIds"]
                .as_array()
                .map(|ids| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(","));
        }
    }

    let project_boards = Board::query()
        .filter(Board::project_id.eq(project.id))
        .order_by(Board::is_default.desc())
        .order_by(Board::position.asc())
        .order_by(Board::id.asc())
        .get()
        .await?;
    let columns = BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board.id))
        .order_by(BoardColumn::position.asc())
        .order_by(BoardColumn::id.asc())
        .get()
        .await?;
    let columns_fingerprint = super::board_settings::columns_fingerprint(board.id, &columns);
    let quick_filters = BoardQuickFilter::query()
        .filter(BoardQuickFilter::board_id.eq(board.id))
        .order_by(BoardQuickFilter::position.asc())
        .order_by(BoardQuickFilter::id.asc())
        .get()
        .await?;

    let active_sprint = if board.board_type == BoardType::Scrum {
        Sprint::first_where(Sprint::project_id.eq(project.id) & Sprint::state.eq(SprintState::Active)).await?
    } else {
        None
    };

    let active_sprint_counts = if let Some(ref sp) = active_sprint {
        Some(sprint_completion_counts(sp, &project, &user).await?)
    } else {
        None
    };

    let future_sprints = if board.board_type == BoardType::Scrum {
        Sprint::query()
            .filter(Sprint::project_id.eq(project.id) & Sprint::state.eq(SprintState::Future))
            .order_by(Sprint::position.asc())
            .order_by(Sprint::id.asc())
            .get()
            .await?
    } else {
        Vec::new()
    };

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

    let mut all_project_issues =
        crate::actions::issues::placements::visible_project_issues_with_placements(&user, &project).await?;

    // Apply board-level SavedFilter or inline JQL scope if configured on this board.
    let board_scope_jql = if let Some(fid) = board.saved_filter_id {
        if let Some(sf) = crate::models::SavedFilter::find(fid).await?
            && user.can(crate::models::SavedFilterPolicy::view, &sf).await?
        {
            Some(sf.jql)
        } else {
            board.filter_jql.clone()
        }
    } else {
        board.filter_jql.clone()
    };
    if let Some(ref scope_jql) = board_scope_jql
        && !scope_jql.trim().is_empty()
        && let Ok(matched_ids) =
            JqlExecutor::matching_issue_ids_in_set(&user, project.organization_id, project.id, scope_jql).await
    {
        all_project_issues.retain(|i| epic_type_ids.contains(&i.issue_type_id) || matched_ids.contains(&i.id));
    }

    let mut epics_map: HashMap<u64, EpicSummaryMini> = HashMap::new();
    let mut subtask_counts: HashMap<u64, usize> = HashMap::new();
    for iss in &all_project_issues {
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
        }
        if let Some(pid) = iss.parent_id {
            *subtask_counts.entry(pid).or_insert(0) += 1;
        }
    }

    let used_type_ids: HashSet<u64> = all_project_issues.iter().map(|i| i.issue_type_id).collect();
    let issue_types: Vec<IssueType> = issue_types
        .into_iter()
        .filter(|t| project.allows_issue_type(t.id) || used_type_ids.contains(&t.id))
        .collect();

    let raw_board_issues: Vec<Issue> = all_project_issues
        .into_iter()
        .filter(|i| !epic_type_ids.contains(&i.issue_type_id))
        .filter(|i| match board.board_type {
            BoardType::Scrum => active_sprint.as_ref().is_some_and(|sp| i.sprint_id == Some(sp.id)),
            BoardType::Kanban => true,
        })
        .collect();

    let raw_ids: Vec<u64> = raw_board_issues.iter().map(|i| i.id).collect();
    let mut status_totals = HashMap::<u64, usize>::new();
    for issue in &raw_board_issues {
        *status_totals.entry(issue.status_id).or_default() += 1;
    }
    let filter_ctx = BoardFilterContext::load_for_issues(user.id, &raw_ids).await?;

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
    let search_q = query.q.as_deref().map(str::trim).unwrap_or("").to_lowercase();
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

    let mut qf_eval_sets: HashMap<u64, HashSet<u64>> = HashMap::new();
    for qf in &active_qfs {
        if let Some(ref jql_str) = qf.jql
            && !jql_str.trim().is_empty()
            && let Some(set) = eval_jql_matching_ids(&user, project.organization_id, project.id, jql_str).await?
        {
            qf_eval_sets.insert(qf.id, set);
        }
    }

    let filtered_issues: Vec<Issue> = raw_board_issues
        .into_iter()
        .filter(|iss| {
            if !search_q.is_empty()
                && !iss.key.to_lowercase().contains(&search_q)
                && !iss.summary.to_lowercase().contains(&search_q)
            {
                return false;
            }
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
        })
        .collect();

    // Precompute query swimlane matches if swimlane_by == Query
    let mut query_swimlanes: Vec<serde_json::Value> = Vec::new();
    if board.swimlane_by == SwimlaneBy::Query
        && let Some(queries) = board.swimlane_queries.as_array()
    {
        for q in queries {
            let name = q.get("name").and_then(|v| v.as_str()).unwrap_or("Lane");
            let jql_opt = q.get("jql").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
            let spec = q.get("filter_spec").unwrap_or(&serde_json::Value::Null);
            let jql_set = if let Some(jql_str) = jql_opt {
                eval_jql_matching_ids(&user, project.organization_id, project.id, jql_str).await?
            } else {
                None
            };
            let matched_ids: Vec<u64> = if let Some(set) = jql_set {
                filtered_issues
                    .iter()
                    .filter(|iss| set.contains(&iss.id))
                    .map(|iss| iss.id)
                    .collect()
            } else {
                filtered_issues
                    .iter()
                    .filter(|iss| matches_filter_spec(iss, spec, &filter_ctx))
                    .map(|iss| iss.id)
                    .collect()
            };
            query_swimlanes.push(json!({
                "name": name,
                "issue_ids": matched_ids,
            }));
        }
    }

    let blocked_ids: HashSet<u64> = if raw_ids.is_empty() {
        HashSet::new()
    } else {
        IssueLink::query()
            .filter(IssueLink::target_issue_id.is_in(&raw_ids) & IssueLink::link_type.eq(IssueLinkType::Blocks))
            .pluck(IssueLink::target_issue_id)
            .await?
            .into_iter()
            .collect()
    };

    let filtered_ids: Vec<u64> = filtered_issues.iter().map(|i| i.id).collect();
    let matching_issue_count = filtered_issues.len();
    let board_issues = build_board_issue_dtos(
        &user,
        &project,
        limit_board_issues(filtered_issues, BOARD_ISSUE_LIMIT),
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
    let status_time_stats = compute_status_time_stats(&filtered_ids, &statuses).await?;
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

    let custom_fields = CustomField::query()
        .filter(CustomField::organization_id.eq(project.organization_id))
        .order_by(CustomField::id)
        .get()
        .await?;

    let epics_list: Vec<EpicSummaryMini> = epics_map.into_values().collect();
    let can_create = user.can(ProjectPolicy::create_issues, &project).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;
    let can_manage_schemes = can_administer
        && user
            .can(
                OrganizationPolicy::manage_schemes,
                &Organization::find_or_fail(project.organization_id).await?,
            )
            .await?;
    let creation_types: Vec<_> = issue_types
        .iter()
        .filter(|t| can_create && project.allows_issue_type(t.id) && !t.is_subtask && t.hierarchy_level < 2)
        .collect();
    let permissions = json!({
        "canCreate": can_create,
        "canEdit": user.can(ProjectPolicy::edit_issues, &project).await?,
        "canTransition": user.can(ProjectPolicy::transition_issues, &project).await?,
        "canAssign": user.can(ProjectPolicy::assign_issues, &project).await?,
        "canDelete": user.can(ProjectPolicy::delete_issues, &project).await?,
        "canLink": user.can(ProjectPolicy::link_issues, &project).await?,
        "canComment": user.can(ProjectPolicy::add_comments, &project).await?,
        "canWork": user.can(ProjectPolicy::work_on_issues, &project).await?,
        "canManageSprints": user.can(ProjectPolicy::manage_sprints, &project).await?,
        "canAdminister": can_administer,
    });

    Ok(inertia::render(
        "Projects/Board",
        props! {
            "project" => project,
            "board" => board,
            "projectBoards" => project_boards,
            "columns" => columns,
            "columnsFingerprint" => columns_fingerprint,
            "quickFilters" => quick_filters,
            "activeSprint" => active_sprint,
            "futureSprints" => future_sprints,
            "issues" => board_issues,
            "matchingIssueCount" => matching_issue_count,
            "statusTotals" => status_totals,
            "querySwimlanes" => query_swimlanes,
            "activeQuickFilterIds" => active_qf_ids.into_iter().collect::<Vec<u64>>(),
            "searchQuery" => query.q.unwrap_or_default(),
            "jqlQuery" => jql_query,
            "jqlError" => jql_error,
            "activeSprintCounts" => active_sprint_counts,
            "statusTimeStats" => status_time_stats,
            "permissions" => permissions,
            "canManageSchemes" => can_manage_schemes,
            "creationTypes" => creation_types,
            "metadata" => json!({
                "issueTypes": issue_types,
                "statuses": statuses,
                "priorities": priorities,
                "resolutions": resolutions,
                "users": users,
                "teams": teams,
                "epics": epics_list,
                "components": components,
                "versions": versions,
                "labels": labels,
                "customFields": custom_fields,
            }),
        },
    ))
}

/// Keeps board order and drops finished work first, so an oversized board still shows open work.
fn limit_board_issues(issues: Vec<Issue>, limit: usize) -> Vec<Issue> {
    if issues.len() <= limit {
        return issues;
    }
    let is_done = |issue: &Issue| issue.status.category == StatusCategory::Done;
    let mut open_slots = limit.min(issues.iter().filter(|issue| !is_done(issue)).count());
    let mut done_slots = limit - open_slots;
    issues
        .into_iter()
        .filter(|issue| {
            let slots = if is_done(issue) {
                &mut done_slots
            } else {
                &mut open_slots
            };
            let keep = *slots > 0;
            *slots = slots.saturating_sub(1);
            keep
        })
        .collect()
}

async fn compute_status_time_stats(issue_ids: &[u64], statuses: &[Status]) -> laravel::Result<Vec<StatusTimeStatDto>> {
    if issue_ids.is_empty() {
        return Ok(Vec::new());
    }

    let histories = IssueStatusHistory::query()
        .filter(IssueStatusHistory::issue_id.is_in(issue_ids))
        .get()
        .await?;
    let status_map: HashMap<u64, &Status> = statuses.iter().map(|s| (s.id, s)).collect();
    let now_ts: laravel::time::Timestamp = laravel::now().into();
    let now_secs = now_ts.as_second();
    let mut agg: HashMap<u64, (i64, HashSet<u64>)> = HashMap::new();

    for h in histories {
        let Some(st) = status_map.get(&h.to_status_id) else {
            continue;
        };
        let dur = if let Some(exited) = h.exited_at {
            (exited.as_second() - h.entered_at.as_second()).max(0)
        } else if st.category != StatusCategory::Done {
            (now_secs - h.entered_at.as_second()).max(0)
        } else {
            continue;
        };
        let entry = agg.entry(h.to_status_id).or_insert_with(|| (0, HashSet::new()));
        entry.0 += dur;
        entry.1.insert(h.issue_id);
    }

    let mut stats: Vec<StatusTimeStatDto> = agg
        .into_iter()
        .filter_map(|(status_id, (total_seconds, issues))| {
            let st = status_map.get(&status_id)?;
            let issue_count = issues.len();
            let avg_seconds = if issue_count > 0 {
                total_seconds / issue_count as i64
            } else {
                0
            };
            Some(StatusTimeStatDto {
                status_id,
                status_name: st.name.clone(),
                status_category: st.category,
                total_seconds,
                avg_seconds,
                issue_count,
            })
        })
        .collect();
    stats.sort_by(|a, b| {
        b.total_seconds
            .cmp(&a.total_seconds)
            .then_with(|| a.status_id.cmp(&b.status_id))
    });
    Ok(stats)
}
