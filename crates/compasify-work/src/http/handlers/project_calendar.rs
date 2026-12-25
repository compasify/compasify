use std::collections::HashSet;

use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan, civil::Date};
use serde::Serialize;
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::models::{
    Issue, IssueType, Label, OrganizationMember, Priority, Project, ProjectPolicy, Resolution, Sprint, SprintState,
    Status, Team, User, UserSummary, Version, VersionStatus,
};
use crate::services::issue_security::IssueSecurityService;

#[laravel::query]
pub struct CalendarQuery {
    pub view: Option<String>,
    pub pinned: Option<String>,
    pub date: Option<String>,
    pub q: Option<String>,
    pub assignee: Option<String>,
    #[serde(rename = "type")]
    pub issue_type: Option<String>,
    pub priority: Option<String>,
    pub label: Option<String>,
    pub epic: Option<String>,
    pub status: Option<String>,
}

#[derive(Serialize)]
pub struct CalendarIssueDto {
    pub id: u64,
    pub project_id: u64,
    pub key: String,
    pub summary: String,
    pub issue_type_id: u64,
    pub status_id: u64,
    pub priority_id: u64,
    pub assignee_id: Option<u64>,
    pub epic_id: Option<u64>,
    pub sprint_id: Option<u64>,
    pub is_flagged: bool,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    pub story_points: Option<f64>,
    pub issue_type: IssueType,
    pub status: Status,
    pub priority: Priority,
    pub assignee: Option<UserSummary>,
    pub labels: Vec<Label>,
}

#[derive(Serialize)]
pub struct CalendarSprintDto {
    pub id: u64,
    pub project_id: u64,
    pub name: String,
    pub goal: Option<String>,
    pub state: SprintState,
    pub position: i32,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub started_at: Option<Timestamp>,
    pub closed_at: Option<Timestamp>,
}

#[derive(Serialize)]
pub struct CalendarEpicOptionDto {
    pub id: u64,
    pub key: String,
    pub summary: String,
}

#[derive(Default)]
struct IdOrNoneFilter {
    ids: HashSet<u64>,
    include_none: bool,
}

impl IdOrNoneFilter {
    fn parse(raw: Option<&str>) -> Option<Self> {
        let raw = raw?.trim();
        if raw.is_empty() {
            return None;
        }
        let mut filter = Self::default();
        for token in raw.split(',') {
            let tok = token.trim();
            if tok.is_empty() {
                continue;
            }
            if tok.eq_ignore_ascii_case("none") || tok.eq_ignore_ascii_case("unassigned") {
                filter.include_none = true;
            } else if let Ok(id) = tok.parse::<u64>() {
                filter.ids.insert(id);
            }
        }
        if filter.ids.is_empty() && !filter.include_none {
            None
        } else {
            Some(filter)
        }
    }

    fn matches(&self, value: Option<u64>) -> bool {
        match value {
            Some(id) => self.ids.contains(&id),
            None => self.include_none,
        }
    }
}

fn parse_id_set(raw: Option<&str>) -> Option<HashSet<u64>> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    let set: HashSet<u64> = raw.split(',').filter_map(|s| s.trim().parse::<u64>().ok()).collect();
    if set.is_empty() { None } else { Some(set) }
}

fn compute_calendar_range(view: &str, anchor: Date) -> (Date, Date) {
    if view == "week" {
        let offset = anchor.weekday().to_monday_zero_offset() as i64;
        let start = anchor.minus(offset.days());
        let end = start.plus(6.days());
        (start, end)
    } else {
        let first_of_month = anchor.first_of_month();
        let last_of_month = anchor.last_of_month();
        let start_offset = first_of_month.weekday().to_monday_zero_offset() as i64;
        let end_offset = (6 - last_of_month.weekday().to_monday_zero_offset()) as i64;
        (
            first_of_month.minus(start_offset.days()),
            last_of_month.plus(end_offset.days()),
        )
    }
}

fn sprint_date_str(ts: Option<Timestamp>) -> Option<String> {
    ts.map(|t| t.format("%Y-%m-%d"))
}

fn date_ranges_overlap(a_start: Date, a_end: Date, b_start: Date, b_end: Date) -> bool {
    a_start <= b_end && a_end >= b_start
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<CalendarQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let view = match query.view.as_deref().map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("week") => "week",
        Some(_) => "month",
        None => {
            let preferences = super::project_preferences::load(&user, &project).await?;
            let scope = match query.pinned.as_deref() {
                None => Some("calendar"),
                Some(id) => preferences["pinnedViews"]
                    .as_array()
                    .filter(|pins| pins.iter().any(|pin| pin["id"] == id && pin["kind"] == "calendar"))
                    .map(|_| id),
            };
            match scope.and_then(|scope| preferences["viewSettings"][scope]["calendarMode"].as_str()) {
                Some("week") => "week",
                _ => "month",
            }
        }
    };

    let today = laravel::now().date();
    let anchor_date = query
        .date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<Date>().ok())
        .unwrap_or(today);

    let (range_start, range_end) = compute_calendar_range(view, anchor_date);

    let all_project_issue_types = IssueType::for_project(&project, &[]).await?;
    let epic_type_ids: HashSet<u64> = all_project_issue_types
        .iter()
        .filter(|t| t.hierarchy_level >= 2)
        .map(|t| t.id)
        .collect();
    let (subtask_types, issue_types): (Vec<IssueType>, Vec<IssueType>) =
        all_project_issue_types.into_iter().partition(|t| t.is_subtask);

    let raw_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
        .with((
            Issue::issue_type,
            Issue::status,
            Issue::priority,
            Issue::assignee,
            Issue::labels,
        ))
        .order_by(Issue::due_date.asc())
        .order_by(Issue::id.asc())
        .get()
        .await?;
    let visible_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?;

    let epics: Vec<CalendarEpicOptionDto> = visible_issues
        .iter()
        .filter(|iss| epic_type_ids.contains(&iss.issue_type_id))
        .map(|iss| CalendarEpicOptionDto {
            id: iss.id,
            key: iss.key.clone(),
            summary: iss.summary.clone(),
        })
        .collect();

    let search_q = query.q.as_deref().map(str::trim).unwrap_or("").to_lowercase();
    let assignee_filter = IdOrNoneFilter::parse(query.assignee.as_deref());
    let type_filter = parse_id_set(query.issue_type.as_deref());
    let priority_filter = parse_id_set(query.priority.as_deref());
    let label_filter = parse_id_set(query.label.as_deref());
    let epic_filter = IdOrNoneFilter::parse(query.epic.as_deref());
    let status_filter = parse_id_set(query.status.as_deref());

    let issues: Vec<CalendarIssueDto> = visible_issues
        .into_iter()
        .filter(|iss| {
            if !search_q.is_empty()
                && !iss.key.to_lowercase().contains(&search_q)
                && !iss.summary.to_lowercase().contains(&search_q)
            {
                return false;
            }
            if let Some(ref af) = assignee_filter
                && !af.matches(iss.assignee_id)
            {
                return false;
            }
            if let Some(ref tf) = type_filter
                && !tf.contains(&iss.issue_type_id)
            {
                return false;
            }
            if let Some(ref pf) = priority_filter
                && !pf.contains(&iss.priority_id)
            {
                return false;
            }
            if let Some(ref lf) = label_filter
                && !iss.labels.iter().any(|l| lf.contains(&l.id))
            {
                return false;
            }
            if let Some(ref ef) = epic_filter
                && !ef.matches(iss.epic_id)
            {
                return false;
            }
            if let Some(ref sf) = status_filter
                && !sf.contains(&iss.status_id)
            {
                return false;
            }
            true
        })
        .map(|iss| CalendarIssueDto {
            id: iss.id,
            project_id: iss.project_id,
            key: iss.key,
            summary: iss.summary,
            issue_type_id: iss.issue_type_id,
            status_id: iss.status_id,
            priority_id: iss.priority_id,
            assignee_id: iss.assignee_id,
            epic_id: iss.epic_id,
            sprint_id: iss.sprint_id,
            is_flagged: iss.is_flagged,
            start_date: iss.start_date,
            due_date: iss.due_date,
            story_points: iss.story_points,
            issue_type: (*iss.issue_type).clone(),
            status: (*iss.status).clone(),
            priority: (*iss.priority).clone(),
            assignee: iss.assignee.as_ref().map(User::to_summary),
            labels: iss.labels.to_vec(),
        })
        .collect();

    let all_sprints = Sprint::query()
        .filter(Sprint::project_id.eq(project.id))
        .order_by(Sprint::position.asc())
        .order_by(Sprint::id.asc())
        .get()
        .await?;

    let sprints: Vec<CalendarSprintDto> = all_sprints
        .into_iter()
        .filter(|sp| {
            if sp.state != SprintState::Closed {
                return true;
            }
            let start = sp.start_date.and_then(|t| t.format("%Y-%m-%d").parse::<Date>().ok());
            let end = sp.end_date.and_then(|t| t.format("%Y-%m-%d").parse::<Date>().ok());
            match (start, end) {
                (Some(s), Some(e)) => date_ranges_overlap(s, e, range_start, range_end),
                (Some(s), None) => s >= range_start && s <= range_end,
                (None, Some(e)) => e >= range_start && e <= range_end,
                (None, None) => false,
            }
        })
        .map(|sp| CalendarSprintDto {
            id: sp.id,
            project_id: sp.project_id,
            name: sp.name,
            goal: sp.goal,
            state: sp.state,
            position: sp.position,
            start_date: sprint_date_str(sp.start_date),
            end_date: sprint_date_str(sp.end_date),
            started_at: sp.started_at,
            closed_at: sp.closed_at,
        })
        .collect();

    let releases = Version::query()
        .filter(Version::project_id.eq(project.id) & Version::status.ne(VersionStatus::Archived))
        .order_by(Version::release_date.asc())
        .order_by(Version::id.desc())
        .get()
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
    let teams = Team::query()
        .filter(Team::organization_id.eq(project.organization_id))
        .order_by(Team::name)
        .get()
        .await?;
    let labels = Label::query()
        .filter(Label::organization_id.eq(project.organization_id))
        .order_by(Label::name)
        .get()
        .await?;

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let mut users: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();
    let mut seen_users = HashSet::new();
    users.retain(|u| seen_users.insert(u.id));
    users.sort_by(|a, b| a.name.cmp(&b.name));

    let metadata_sprints: Vec<&CalendarSprintDto> = sprints.iter().collect();

    let permissions = json!({
        "canCreate": user.can(ProjectPolicy::create_issues, &project).await?,
        "canEdit": user.can(ProjectPolicy::edit_issues, &project).await?,
        "canTransition": user.can(ProjectPolicy::transition_issues, &project).await?,
        "canAssign": user.can(ProjectPolicy::assign_issues, &project).await?,
        "canDelete": user.can(ProjectPolicy::delete_issues, &project).await?,
        "canLink": user.can(ProjectPolicy::link_issues, &project).await?,
        "canComment": user.can(ProjectPolicy::add_comments, &project).await?,
        "canWork": user.can(ProjectPolicy::work_on_issues, &project).await?,
        "canManageSprints": user.can(ProjectPolicy::manage_sprints, &project).await?,
        "canAdminister": user.can(ProjectPolicy::administer, &project).await?,
    });

    let metadata = json!({
        "issueTypes": issue_types,
        "subtaskTypes": subtask_types,
        "resolutions": resolutions,
        "teams": teams,
        "statuses": statuses,
        "priorities": priorities,
        "users": users,
        "labels": labels,
        "epics": epics,
        "sprints": metadata_sprints,
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "project": project,
            "view": view,
            "anchorDate": anchor_date,
            "rangeStart": range_start,
            "rangeEnd": range_end,
            "issues": issues,
            "sprints": sprints,
            "releases": releases,
            "metadata": metadata,
            "permissions": permissions,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Projects/Calendar",
        props! {
            "project" => project,
            "view" => view,
            "anchorDate" => anchor_date,
            "rangeStart" => range_start,
            "rangeEnd" => range_end,
            "issues" => issues,
            "sprints" => sprints,
            "releases" => releases,
            "metadata" => metadata,
            "permissions" => permissions,
        },
    )
    .into_response())
}
