use std::collections::{HashMap, HashSet};

use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::time::{Dates, ToSpan, civil::Date};
use serde::Serialize;
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::models::{
    Issue, IssueType, Label, Organization, OrganizationMember, Priority, Project, ProjectPermission, Resolution,
    Status, StatusCategory, Team, User, UserSummary,
};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::{PermissionContext, PermissionService};
use crate::services::workflow_engine::{AvailableTransitionDto, TransitionResolver};

/// The most tasks one page lists; the page tells people how many it left out.
const TASK_LIMIT: usize = 300;

#[laravel::query]
pub struct MyTasksQuery {
    pub group_by: Option<String>,
    pub org_id: Option<u64>,
    pub project_id: Option<u64>,
    pub q: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DueDateBucket {
    Overdue,
    Today,
    ThisWeek,
    Later,
    NoDueDate,
}

impl DueDateBucket {
    pub fn as_key(self) -> &'static str {
        match self {
            Self::Overdue => "overdue",
            Self::Today => "today",
            Self::ThisWeek => "this_week",
            Self::Later => "later",
            Self::NoDueDate => "no_due_date",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Overdue => "Overdue",
            Self::Today => "Today",
            Self::ThisWeek => "This week",
            Self::Later => "Later",
            Self::NoDueDate => "No due date",
        }
    }
}

#[derive(Clone, Serialize)]
pub struct MyTaskIssueDto {
    pub id: u64,
    pub organization_id: u64,
    pub organization_name: String,
    pub project_id: u64,
    pub project_key: String,
    pub project_name: String,
    pub project_avatar_color: String,
    pub key: String,
    pub summary: String,
    pub issue_type: IssueType,
    pub status: Status,
    pub priority: Priority,
    pub assignee: Option<UserSummary>,
    pub start_date: Option<Date>,
    pub due_date: Option<Date>,
    pub story_points: Option<f64>,
    pub due_bucket: DueDateBucket,
    pub status_category: StatusCategory,
    pub can_edit: bool,
    pub can_transition: bool,
    pub labels: Vec<Label>,
    pub available_transitions: Vec<AvailableTransitionDto>,
}

#[derive(Serialize)]
pub struct MyTaskGroupSummaryDto {
    pub key: String,
    pub label: String,
    pub count: usize,
    pub items: Vec<MyTaskIssueDto>,
}

#[derive(Serialize)]
pub struct MyTasksOrgOption {
    pub id: u64,
    pub name: String,
}

#[derive(Serialize)]
pub struct MyTasksProjectOption {
    pub id: u64,
    pub organization_id: u64,
    pub key: String,
    pub name: String,
}

#[derive(Serialize)]
pub struct MyTasksOrgUserDto {
    pub organization_id: u64,
    #[serde(flatten)]
    pub user: UserSummary,
}

fn compute_due_bucket(due_date: Option<Date>, today: Date) -> DueDateBucket {
    let Some(due) = due_date else {
        return DueDateBucket::NoDueDate;
    };
    if due < today {
        DueDateBucket::Overdue
    } else if due == today {
        DueDateBucket::Today
    } else if due <= today.plus(7.days()) {
        DueDateBucket::ThisWeek
    } else {
        DueDateBucket::Later
    }
}

fn group_key(group_by: &str, issue: &Issue, today: Date) -> &'static str {
    if group_by == "status" {
        status_category_key(issue.status.category)
    } else {
        compute_due_bucket(issue.due_date, today).as_key()
    }
}

fn status_category_key(cat: StatusCategory) -> &'static str {
    match cat {
        StatusCategory::ToDo => "to_do",
        StatusCategory::InProgress => "in_progress",
        StatusCategory::Done => "done",
    }
}

fn status_category_label(cat: StatusCategory) -> &'static str {
    match cat {
        StatusCategory::ToDo => "To Do",
        StatusCategory::InProgress => "In Progress",
        StatusCategory::Done => "Done",
    }
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<MyTasksQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let today = laravel::now().date();
    let group_by = match query.group_by.as_deref().map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("status") => "status",
        _ => "due_date",
    };
    let search_query = query.q.as_deref().map(str::trim).unwrap_or("").to_owned();
    let search_lower = search_query.to_lowercase();

    let memberships = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .with(OrganizationMember::organization)
        .get()
        .await?;

    let mut orgs: Vec<Organization> = memberships.into_iter().map(|m| (*m.organization).clone()).collect();
    let mut seen_org_ids = HashSet::new();
    orgs.retain(|o| seen_org_ids.insert(o.id));
    orgs.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));

    let org_options: Vec<MyTasksOrgOption> = orgs
        .iter()
        .map(|o| MyTasksOrgOption {
            id: o.id,
            name: o.name.clone(),
        })
        .collect();

    let mut all_project_options: Vec<MyTasksProjectOption> = Vec::new();
    let mut browsable_by_org: HashMap<u64, Vec<Project>> = HashMap::new();

    for org in &orgs {
        ensure_organization_metadata_defaults(org.id).await?;
        let browsable = PermissionService::browsable_projects(&user, org.id).await?;
        for p in &browsable {
            all_project_options.push(MyTasksProjectOption {
                id: p.id,
                organization_id: org.id,
                key: p.key.clone(),
                name: p.name.clone(),
            });
        }
        browsable_by_org.insert(org.id, browsable);
    }

    let mut candidates: Vec<(&Organization, &Project, Issue)> = Vec::new();
    let mut target_org_ids: Vec<u64> = Vec::new();

    for org in &orgs {
        if let Some(filter_org_id) = query.org_id
            && org.id != filter_org_id
        {
            continue;
        }
        target_org_ids.push(org.id);

        let Some(org_projects) = browsable_by_org.get(&org.id) else {
            continue;
        };
        let scoped_projects: Vec<&Project> = org_projects
            .iter()
            .filter(|p| query.project_id.is_none_or(|pid| p.id == pid))
            .collect();
        if scoped_projects.is_empty() {
            continue;
        }

        let project_map: HashMap<u64, &Project> = scoped_projects.iter().map(|p| (p.id, *p)).collect();
        let project_ids: Vec<u64> = scoped_projects.iter().map(|p| p.id).collect();

        let raw_issues = Issue::query()
            .filter(
                Issue::organization_id.eq(org.id)
                    & Issue::project_id.is_in(&project_ids)
                    & Issue::assignee_id.eq(user.id)
                    & Issue::archived_at.is_null()
                    & Issue::deleted_at.is_null(),
            )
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

        let visible_issues = IssueSecurityService::filter_visible_issues(&user, org.id, raw_issues).await?;

        for iss in visible_issues {
            let Some(&proj) = project_map.get(&iss.project_id) else {
                continue;
            };
            if !search_lower.is_empty()
                && !iss.key.to_lowercase().contains(&search_lower)
                && !iss.summary.to_lowercase().contains(&search_lower)
                && !proj.key.to_lowercase().contains(&search_lower)
                && !proj.name.to_lowercase().contains(&search_lower)
            {
                continue;
            }

            candidates.push((org, proj, iss));
        }
    }

    candidates.sort_by(|(_, _, a), (_, _, b)| {
        match (a.due_date, b.due_date) {
            (Some(da), Some(db)) => da.cmp(&db),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
        .then_with(|| a.priority.rank.cmp(&b.priority.rank))
        .then_with(|| a.id.cmp(&b.id))
    });

    let total_count = candidates.len();
    let mut group_counts: HashMap<&'static str, usize> = HashMap::new();
    for (_, _, iss) in &candidates {
        *group_counts.entry(group_key(group_by, iss, today)).or_default() += 1;
    }
    if total_count > TASK_LIMIT {
        // Finished work gives way first, so open tasks stay listed as far as they fit...
        let (mut kept, done): (Vec<_>, Vec<_>) = candidates
            .into_iter()
            .partition(|(_, _, iss)| iss.status.category != StatusCategory::Done);
        kept.extend(done);
        kept.truncate(TASK_LIMIT);
        candidates = kept;
    }

    let mut resolver = TransitionResolver::new(&user);
    let mut permissions: HashMap<(u64, bool), (bool, bool)> = HashMap::new();
    let mut tasks: Vec<MyTaskIssueDto> = Vec::with_capacity(candidates.len());
    for (org, proj, iss) in candidates {
        // Every task here is assigned to this user, so only the project and the reporter matter...
        let permission_key = (proj.id, iss.reporter_id == user.id);
        let (can_edit, can_transition) = match permissions.get(&permission_key) {
            Some(&known) => known,
            None => {
                let context = PermissionContext {
                    reporter_id: Some(iss.reporter_id),
                    assignee_id: iss.assignee_id,
                };
                let can_edit =
                    PermissionService::can_project_with_context(&user, proj, ProjectPermission::EditIssues, context)
                        .await?;
                let can_transition = PermissionService::can_project_with_context(
                    &user,
                    proj,
                    ProjectPermission::TransitionIssues,
                    context,
                )
                .await?;
                permissions.insert(permission_key, (can_edit, can_transition));
                (can_edit, can_transition)
            }
        };
        let available_transitions = if can_transition {
            resolver.available(proj, &iss).await?
        } else {
            Vec::new()
        };

        let due_bucket = compute_due_bucket(iss.due_date, today);
        let status_category = iss.status.category;

        tasks.push(MyTaskIssueDto {
            id: iss.id,
            organization_id: org.id,
            organization_name: org.name.clone(),
            project_id: proj.id,
            project_key: proj.key.clone(),
            project_name: proj.name.clone(),
            project_avatar_color: proj.avatar_color.clone(),
            key: iss.key,
            summary: iss.summary,
            issue_type: (*iss.issue_type).clone(),
            status: (*iss.status).clone(),
            priority: (*iss.priority).clone(),
            assignee: iss.assignee.as_ref().map(User::to_summary),
            start_date: iss.start_date,
            due_date: iss.due_date,
            story_points: iss.story_points,
            due_bucket,
            status_category,
            can_edit,
            can_transition,
            labels: iss.labels.to_vec(),
            available_transitions,
        });
    }

    let groups: Vec<MyTaskGroupSummaryDto> = if group_by == "status" {
        let cats = [StatusCategory::ToDo, StatusCategory::InProgress, StatusCategory::Done];
        cats.into_iter()
            .map(|cat| {
                let items: Vec<MyTaskIssueDto> = tasks.iter().filter(|t| t.status_category == cat).cloned().collect();
                MyTaskGroupSummaryDto {
                    key: status_category_key(cat).to_owned(),
                    label: status_category_label(cat).to_owned(),
                    count: group_counts.get(status_category_key(cat)).copied().unwrap_or_default(),
                    items,
                }
            })
            .collect()
    } else {
        let buckets = [
            DueDateBucket::Overdue,
            DueDateBucket::Today,
            DueDateBucket::ThisWeek,
            DueDateBucket::Later,
            DueDateBucket::NoDueDate,
        ];
        buckets
            .into_iter()
            .map(|bucket| {
                let items: Vec<MyTaskIssueDto> = tasks.iter().filter(|t| t.due_bucket == bucket).cloned().collect();
                MyTaskGroupSummaryDto {
                    key: bucket.as_key().to_owned(),
                    label: bucket.label().to_owned(),
                    count: group_counts.get(bucket.as_key()).copied().unwrap_or_default(),
                    items,
                }
            })
            .collect()
    };

    let (statuses, resolutions, priorities, teams, org_users) = if target_org_ids.is_empty() {
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new())
    } else {
        let st = Status::query()
            .filter(Status::organization_id.is_in(&target_org_ids))
            .order_by(Status::id)
            .get()
            .await?;
        let res = Resolution::query()
            .filter(Resolution::organization_id.is_in(&target_org_ids))
            .order_by(Resolution::id)
            .get()
            .await?;
        let prios = Priority::query()
            .filter(Priority::organization_id.is_in(&target_org_ids))
            .order_by(Priority::rank)
            .order_by(Priority::id)
            .get()
            .await?;
        let tms = Team::query()
            .filter(Team::organization_id.is_in(&target_org_ids))
            .order_by(Team::name)
            .order_by(Team::id)
            .get()
            .await?;
        let org_members = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.is_in(&target_org_ids))
            .with(OrganizationMember::user)
            .get()
            .await?;
        let mut seen_org_user_pairs = HashSet::new();
        let mut users_out: Vec<MyTasksOrgUserDto> = org_members
            .into_iter()
            .filter(|m| seen_org_user_pairs.insert((m.organization_id, m.user_id)))
            .map(|m| MyTasksOrgUserDto {
                organization_id: m.organization_id,
                user: m.user.to_summary(),
            })
            .collect();
        users_out.sort_by(|a, b| {
            a.organization_id
                .cmp(&b.organization_id)
                .then_with(|| a.user.name.cmp(&b.user.name))
                .then_with(|| a.user.id.cmp(&b.user.id))
        });
        (st, res, prios, tms, users_out)
    };

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "groupBy": group_by,
            "selectedOrgId": query.org_id,
            "selectedProjectId": query.project_id,
            "searchQuery": search_query,
            "organizations": org_options,
            "projects": all_project_options,
            "statuses": statuses,
            "resolutions": resolutions,
            "priorities": priorities,
            "teams": teams,
            "orgUsers": org_users,
            "groups": groups,
            "tasks": tasks,
            "totalCount": total_count,
            "today": today,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "MyTasks/Index",
        props! {
            "groupBy" => group_by,
            "selectedOrgId" => query.org_id,
            "selectedProjectId" => query.project_id,
            "searchQuery" => search_query,
            "organizations" => org_options,
            "projects" => all_project_options,
            "statuses" => statuses,
            "resolutions" => resolutions,
            "priorities" => priorities,
            "teams" => teams,
            "orgUsers" => org_users,
            "groups" => groups,
            "tasks" => tasks,
            "totalCount" => total_count,
            "today" => today,
        },
    )
    .into_response())
}
