use std::collections::HashMap;

use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan, civil::Date};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::models::{
    ActivityAction, Attachment, DevLinkKind, GitLabInstance, GitLabRepoMapping, Issue, IssueActivity, IssueDevLink,
    IssuePolicy, Project, ProjectPolicy, ProjectTeam, StatusCategory, TeamMember, User, UserSummary,
};
use crate::services::enterprise_integrations::gitlab_repo_mapping_to_dto;
use crate::services::issue_security::IssueSecurityService;

#[derive(Serialize)]
struct StatusBreakdownDto {
    id: u64,
    name: String,
    slug: String,
    category: StatusCategory,
    count: usize,
}

#[derive(Serialize)]
struct PriorityBreakdownDto {
    id: u64,
    name: String,
    slug: String,
    rank: i32,
    color: String,
    count: usize,
}

#[derive(Serialize)]
struct TypeBreakdownDto {
    id: u64,
    name: String,
    slug: String,
    icon: String,
    color: String,
    count: usize,
}

#[derive(Serialize)]
struct WorkloadRowDto {
    assignee: Option<UserSummary>,
    count: usize,
    done_count: usize,
}

#[derive(Serialize)]
struct ContributingTeamDto {
    id: u64,
    name: String,
    handle: String,
    avatar_color: String,
    member_count: usize,
}

#[derive(Serialize)]
struct SummaryActivityDto {
    id: u64,
    issue_id: u64,
    issue_key: String,
    issue_summary: String,
    actor: Option<UserSummary>,
    action: ActivityAction,
    field_name: Option<String>,
    old_display: Option<String>,
    new_display: Option<String>,
    created_at: Timestamp,
}

#[derive(Serialize)]
struct WeeklyIssueDates {
    id: u64,
    created: Option<Date>,
    resolved: Option<Date>,
    updated: Option<Date>,
    due_soon: bool,
}

#[laravel::query]
pub struct ProjectSummaryQuery {
    pub activity_issue_ids: Option<String>,
}

#[laravel::query]
pub struct ProjectAttachmentsQuery {
    pub q: Option<String>,
    #[serde(rename = "type")]
    pub file_type: Option<String>,
}

#[laravel::query]
pub struct ProjectDevelopmentQuery {
    pub q: Option<String>,
    pub kind: Option<String>,
    pub issue: Option<String>,
}

pub async fn summary(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ProjectSummaryQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let wants_json = request.wants_json() && request.header("x-inertia").is_none();
    let live_issues = Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null();
    if let Some(raw_ids) = query.activity_issue_ids.filter(|_| wants_json) {
        let ids = raw_ids
            .split(',')
            .take(201)
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| laravel::abort(400))?;
        if ids.len() > 200 || ids.iter().any(|id| !(1..=9_007_199_254_740_991).contains(id)) {
            return Err(laravel::abort(400));
        }
        let candidates = Issue::query().filter(live_issues & Issue::id.is_in(&ids)).get().await?;
        let visible = IssueSecurityService::filter_visible_issues(&user, project.organization_id, candidates).await?;
        return Ok(Json(json!({ "recentActivities": summary_activities(&visible).await? })).into_response());
    }
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let raw_issues = Issue::query()
        .filter(live_issues)
        .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
        .order_by(Issue::updated_at.desc())
        .get()
        .await?;
    let visible_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?;

    let now: Timestamp = laravel::now().into();
    let today = now.in_tz("UTC").map(|z| z.date()).unwrap_or(Date::ZERO);
    let seven_days_ago_sec = now.as_second() - 7 * 86_400;
    let week_start = today.minus(6.days());
    let due_through = today.plus(7.days());
    let week_dates: Vec<_> = (0_i64..7).map(|offset| week_start.plus(offset.days())).collect();
    let recent_date = |timestamp: Timestamp| {
        timestamp
            .in_tz("UTC")
            .ok()
            .map(|z| z.date())
            .filter(|date| *date >= week_start && *date <= today)
    };
    let weekly_issues: Vec<_> = visible_issues
        .iter()
        .filter_map(|issue| {
            let created = recent_date(issue.created_at);
            let resolved = issue.resolved_at.and_then(recent_date);
            let updated = recent_date(issue.updated_at);
            let due_soon = issue.status.category != StatusCategory::Done
                && issue.due_date.is_some_and(|date| date >= today && date <= due_through);
            (created.is_some() || resolved.is_some() || updated.is_some() || due_soon).then_some(WeeklyIssueDates {
                id: issue.id,
                created,
                resolved,
                updated,
                due_soon,
            })
        })
        .collect();

    let total = visible_issues.len();
    let mut completed = 0_usize;
    let mut overdue = 0_usize;
    let mut created_last_7_days = 0_usize;

    let mut status_map: HashMap<u64, StatusBreakdownDto> = HashMap::new();
    let mut priority_map: HashMap<u64, PriorityBreakdownDto> = HashMap::new();
    let mut type_map: HashMap<u64, TypeBreakdownDto> = HashMap::new();
    let mut workload_map: HashMap<Option<u64>, WorkloadRowDto> = HashMap::new();

    for iss in &visible_issues {
        let is_done = iss.status.category == StatusCategory::Done;
        if is_done {
            completed += 1;
        } else if iss.due_date.is_some_and(|d| d < today) {
            overdue += 1;
        }
        if iss.created_at.as_second() >= seven_days_ago_sec {
            created_last_7_days += 1;
        }

        status_map
            .entry(iss.status.id)
            .or_insert_with(|| StatusBreakdownDto {
                id: iss.status.id,
                name: iss.status.name.clone(),
                slug: iss.status.slug.clone(),
                category: iss.status.category,
                count: 0,
            })
            .count += 1;

        priority_map
            .entry(iss.priority.id)
            .or_insert_with(|| PriorityBreakdownDto {
                id: iss.priority.id,
                name: iss.priority.name.clone(),
                slug: iss.priority.slug.clone(),
                rank: iss.priority.rank,
                color: iss.priority.color.clone(),
                count: 0,
            })
            .count += 1;

        type_map
            .entry(iss.issue_type.id)
            .or_insert_with(|| TypeBreakdownDto {
                id: iss.issue_type.id,
                name: iss.issue_type.name.clone(),
                slug: iss.issue_type.slug.clone(),
                icon: iss.issue_type.icon.clone(),
                color: iss.issue_type.color.clone(),
                count: 0,
            })
            .count += 1;

        let wl_entry = workload_map.entry(iss.assignee_id).or_insert_with(|| WorkloadRowDto {
            assignee: iss.assignee.as_ref().map(User::to_summary),
            count: 0,
            done_count: 0,
        });
        wl_entry.count += 1;
        if is_done {
            wl_entry.done_count += 1;
        }
    }

    let open = total.saturating_sub(completed);
    let stats = json!({
        "total": total,
        "completed": completed,
        "open": open,
        "overdue": overdue,
        "created_last_7_days": created_last_7_days,
    });

    let mut status_breakdown: Vec<StatusBreakdownDto> = status_map.into_values().collect();
    status_breakdown.sort_by_key(|s| s.id);

    let mut priority_breakdown: Vec<PriorityBreakdownDto> = priority_map.into_values().collect();
    priority_breakdown.sort_by_key(|p| (p.rank, p.id));

    let mut type_breakdown: Vec<TypeBreakdownDto> = type_map.into_values().collect();
    type_breakdown.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.id.cmp(&b.id)));

    let mut workload: Vec<WorkloadRowDto> = workload_map.into_values().collect();
    workload.sort_by(|a, b| {
        b.count.cmp(&a.count).then_with(|| {
            let a_name = a.assignee.as_ref().map(|u| u.name.as_str()).unwrap_or("~");
            let b_name = b.assignee.as_ref().map(|u| u.name.as_str()).unwrap_or("~");
            a_name.cmp(b_name)
        })
    });

    let recent_activities = summary_activities(&visible_issues).await?;

    let team_links = ProjectTeam::query()
        .filter(ProjectTeam::project_id.eq(project.id) & ProjectTeam::organization_id.eq(project.organization_id))
        .with(ProjectTeam::team)
        .get()
        .await?;
    let team_ids: Vec<u64> = team_links.iter().map(|l| l.team_id).collect();
    let mut team_member_counts: HashMap<u64, usize> = HashMap::new();
    if !team_ids.is_empty() {
        let member_team_ids = TeamMember::query()
            .filter(TeamMember::team_id.is_in(&team_ids))
            .pluck(TeamMember::team_id)
            .await?;
        for tid in member_team_ids {
            *team_member_counts.entry(tid).or_insert(0) += 1;
        }
    }
    let mut contributing_teams: Vec<ContributingTeamDto> = team_links
        .into_iter()
        .map(|l| ContributingTeamDto {
            id: l.team.id,
            name: l.team.name.clone(),
            handle: l.team.handle.clone(),
            avatar_color: l.team.avatar_color.clone(),
            member_count: team_member_counts.get(&l.team.id).copied().unwrap_or(0),
        })
        .collect();
    contributing_teams.sort_by(|a, b| a.name.cmp(&b.name));

    if wants_json {
        return Ok(Json(json!({
            "project": project,
            "stats": stats,
            "statusBreakdown": status_breakdown,
            "priorityBreakdown": priority_breakdown,
            "typeBreakdown": type_breakdown,
            "workload": workload,
            "recentActivities": recent_activities,
            "contributingTeams": contributing_teams,
            "weekDates": week_dates,
            "weeklyIssues": weekly_issues,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Projects/Summary",
        props! {
            "project" => project,
            "stats" => stats,
            "statusBreakdown" => status_breakdown,
            "priorityBreakdown" => priority_breakdown,
            "typeBreakdown" => type_breakdown,
            "workload" => workload,
            "recentActivities" => recent_activities,
            "contributingTeams" => contributing_teams,
            "weekDates" => week_dates,
            "weeklyIssues" => weekly_issues,
        },
    )
    .into_response())
}

async fn summary_activities(issues: &[Issue]) -> laravel::Result<Vec<SummaryActivityDto>> {
    if issues.is_empty() {
        return Ok(Vec::new());
    }
    let issue_lookup: HashMap<_, _> = issues.iter().map(|issue| (issue.id, issue)).collect();
    let ids: Vec<_> = issue_lookup.keys().copied().collect();
    Ok(IssueActivity::query()
        .filter(IssueActivity::issue_id.is_in(&ids))
        .with(IssueActivity::actor)
        .order_by(IssueActivity::created_at.desc())
        .order_by(IssueActivity::id.desc())
        .limit(20)
        .get()
        .await?
        .into_iter()
        .filter_map(|act| {
            let issue = issue_lookup.get(&act.issue_id)?;
            Some(SummaryActivityDto {
                id: act.id,
                issue_id: act.issue_id,
                issue_key: issue.key.clone(),
                issue_summary: issue.summary.clone(),
                actor: act.actor.as_ref().map(User::to_summary),
                action: act.action,
                field_name: act.field_name,
                old_display: act.old_display,
                new_display: act.new_display,
                created_at: act.created_at,
            })
        })
        .collect())
}

fn classify_mime(mime_type: &str) -> &'static str {
    let lower = mime_type.to_ascii_lowercase();
    if lower.starts_with("image/") {
        "image"
    } else if lower == "application/pdf"
        || lower.starts_with("text/")
        || lower.contains("word")
        || lower.contains("document")
        || lower.contains("spreadsheet")
        || lower.contains("excel")
        || lower.contains("presentation")
        || lower.contains("powerpoint")
        || lower == "application/json"
        || lower == "application/rtf"
    {
        "document"
    } else {
        "other"
    }
}

pub async fn attachments(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ProjectAttachmentsQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    let search_raw = query.q.unwrap_or_default();
    let search_lower = search_raw.trim().to_ascii_lowercase();
    let file_type = match query.file_type.as_deref() {
        Some("image") => "image",
        Some("document") => "document",
        Some("other") => "other",
        _ => "all",
    };

    let raw_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
        .get()
        .await?;
    let visible_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?;

    let issue_map: HashMap<u64, Issue> = visible_issues.into_iter().map(|i| (i.id, i)).collect();
    let visible_ids: Vec<u64> = issue_map.keys().copied().collect();

    let raw_attachments = if visible_ids.is_empty() {
        Vec::new()
    } else {
        Attachment::query()
            .filter(Attachment::issue_id.is_in(&visible_ids) & Attachment::deleted_at.is_null())
            .with(Attachment::uploader)
            .order_by(Attachment::created_at.desc())
            .order_by(Attachment::id.desc())
            .get()
            .await?
    };

    let mut can_edit_cache: HashMap<u64, bool> = HashMap::new();
    let mut items: Vec<Value> = Vec::new();

    for att in raw_attachments {
        let Some(issue) = issue_map.get(&att.issue_id) else {
            continue;
        };
        let category = classify_mime(&att.mime_type);
        if file_type != "all" && category != file_type {
            continue;
        }
        let uploader = att.uploader.to_summary();
        if !search_lower.is_empty()
            && !att.filename.to_ascii_lowercase().contains(&search_lower)
            && !issue.key.to_ascii_lowercase().contains(&search_lower)
            && !issue.summary.to_ascii_lowercase().contains(&search_lower)
            && !uploader.name.to_ascii_lowercase().contains(&search_lower)
        {
            continue;
        }

        let can_delete = if let Some(&cached) = can_edit_cache.get(&issue.id) {
            cached
        } else {
            let allowed = user.can(IssuePolicy::update, issue).await?;
            can_edit_cache.insert(issue.id, allowed);
            allowed
        };

        items.push(json!({
            "id": att.id,
            "issue_id": att.issue_id,
            "issue_key": issue.key,
            "issue_summary": issue.summary,
            "filename": att.filename,
            "mime_type": att.mime_type,
            "category": category,
            "size_bytes": att.size_bytes,
            "uploader": uploader,
            "url": format!("/attachments/{}", att.id),
            "download_url": format!("/attachments/{}?download=1", att.id),
            "can_delete": can_delete,
            "created_at": att.created_at,
        }));
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "project": project,
            "attachments": items,
            "searchQuery": search_raw,
            "fileType": file_type,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Projects/Attachments",
        props! {
            "project" => project,
            "attachments" => items,
            "searchQuery" => search_raw,
            "fileType" => file_type,
        },
    )
    .into_response())
}

pub async fn development(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<ProjectDevelopmentQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    let search_raw = query.q.unwrap_or_default();
    let search_lower = search_raw.trim().to_ascii_lowercase();
    let kind_filter = match query.kind.as_deref() {
        Some("branch") => "branch",
        Some("commit") => "commit",
        Some("pull_request") => "pull_request",
        Some("ci_run") => "ci_run",
        _ => "all",
    };

    let (issue_key, visible_issues) = development_issues(&user, &project, query.issue.as_deref()).await?;

    let issue_map: HashMap<u64, (String, String)> =
        visible_issues.into_iter().map(|i| (i.id, (i.key, i.summary))).collect();
    let visible_ids: Vec<u64> = issue_map.keys().copied().collect();

    let raw_links = IssueDevLink::query()
        .filter(IssueDevLink::issue_id.is_in(&visible_ids) & IssueDevLink::verified_source_association())
        .order_by(IssueDevLink::occurred_at.desc())
        .order_by(IssueDevLink::id.desc())
        .get()
        .await?;

    let mut branches = 0_usize;
    let mut commits = 0_usize;
    let mut pull_requests = 0_usize;
    let mut ci_runs = 0_usize;

    let mut filtered_links: Vec<Value> = Vec::new();

    for link in raw_links {
        let kind_str = match link.kind {
            DevLinkKind::Branch => {
                branches += 1;
                "branch"
            }
            DevLinkKind::Commit => {
                commits += 1;
                "commit"
            }
            DevLinkKind::PullRequest => {
                pull_requests += 1;
                "pull_request"
            }
            DevLinkKind::CiRun => {
                ci_runs += 1;
                "ci_run"
            }
        };

        if kind_filter != "all" && kind_str != kind_filter {
            continue;
        }

        let Some((issue_key, issue_summary)) = issue_map.get(&link.issue_id) else {
            continue;
        };

        if !search_lower.is_empty() {
            let branch_match = link
                .branch_name
                .as_deref()
                .is_some_and(|b| b.to_ascii_lowercase().contains(&search_lower));
            let author_match = link
                .author_name
                .as_deref()
                .is_some_and(|a| a.to_ascii_lowercase().contains(&search_lower));
            if !link.title.to_ascii_lowercase().contains(&search_lower)
                && !link.repo_name.to_ascii_lowercase().contains(&search_lower)
                && !link.external_id.to_ascii_lowercase().contains(&search_lower)
                && !issue_key.to_ascii_lowercase().contains(&search_lower)
                && !issue_summary.to_ascii_lowercase().contains(&search_lower)
                && !branch_match
                && !author_match
            {
                continue;
            }
        }

        filtered_links.push(json!({
            "id": link.id,
            "issue_id": link.issue_id,
            "issue_key": issue_key,
            "issue_summary": issue_summary,
            "dev_integration_id": link.dev_integration_id,
            "kind": link.kind,
            "external_id": link.external_id,
            "title": link.title,
            "url": link.url,
            "repo_name": link.repo_name,
            "branch_name": link.branch_name,
            "status": link.status,
            "author_name": link.author_name,
            "metadata": link.metadata,
            "occurred_at": link.occurred_at,
        }));
    }

    let counts = json!({
        "branches": branches,
        "commits": commits,
        "pull_requests": pull_requests,
        "ci_runs": ci_runs,
    });

    let gitlab_instances_raw = GitLabInstance::query()
        .filter(GitLabInstance::organization_id.eq(project.organization_id))
        .get()
        .await?;
    let gitlab_mappings_raw = GitLabRepoMapping::query()
        .filter(GitLabRepoMapping::project_id.eq(project.id))
        .order_by(GitLabRepoMapping::path_with_namespace.asc())
        .get()
        .await?;
    let repo_mappings: Vec<Value> = gitlab_mappings_raw
        .iter()
        .map(|m| {
            let inst_name = gitlab_instances_raw
                .iter()
                .find(|i| i.id == m.gitlab_instance_id)
                .map(|i| i.name.as_str());
            gitlab_repo_mapping_to_dto(m, inst_name)
        })
        .collect();

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "project": project,
            "devLinks": filtered_links,
            "counts": counts,
            "repoMappings": repo_mappings,
            "searchQuery": search_raw,
            "kindFilter": kind_filter,
            "issueKey": issue_key,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Projects/Development",
        props! {
            "project" => project,
            "devLinks" => filtered_links,
            "counts" => counts,
            "repoMappings" => repo_mappings,
            "searchQuery" => search_raw,
            "kindFilter" => kind_filter,
            "issueKey" => issue_key,
        },
    )
    .into_response())
}

pub(super) async fn development_issues(
    user: &User,
    project: &Project,
    key: Option<&str>,
) -> laravel::Result<(Option<String>, Vec<Issue>)> {
    let key = key
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_ascii_uppercase);
    let mut query = Issue::query().filter(
        Issue::organization_id.eq(project.organization_id)
            & Issue::project_id.eq(project.id)
            & Issue::archived_at.is_null()
            & Issue::deleted_at.is_null(),
    );
    if let Some(key) = &key {
        query = query.filter(Issue::key.eq(key));
    }
    let issues = IssueSecurityService::filter_visible_issues(user, project.organization_id, query.get().await?).await?;
    if key.is_some() && issues.is_empty() {
        return Err(laravel::abort(404));
    }
    Ok((key, issues))
}
