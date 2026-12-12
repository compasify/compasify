use std::collections::HashMap;

use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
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
}

pub async fn summary(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let raw_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
        .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
        .order_by(Issue::updated_at.desc())
        .get()
        .await?;
    let visible_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?;

    let now: Timestamp = laravel::now().into();
    let today = now.in_tz("UTC").map(|z| z.date()).unwrap_or(Date::ZERO);
    let seven_days_ago_sec = now.as_second() - 7 * 86_400;

    let total = visible_issues.len();
    let mut completed = 0_usize;
    let mut overdue = 0_usize;
    let mut created_last_7_days = 0_usize;

    let mut status_map: HashMap<u64, StatusBreakdownDto> = HashMap::new();
    let mut priority_map: HashMap<u64, PriorityBreakdownDto> = HashMap::new();
    let mut type_map: HashMap<u64, TypeBreakdownDto> = HashMap::new();
    let mut workload_map: HashMap<Option<u64>, WorkloadRowDto> = HashMap::new();
    let mut issue_lookup: HashMap<u64, (String, String)> = HashMap::with_capacity(visible_issues.len());
    let mut visible_ids: Vec<u64> = Vec::with_capacity(visible_issues.len());

    for iss in &visible_issues {
        visible_ids.push(iss.id);
        issue_lookup.insert(iss.id, (iss.key.clone(), iss.summary.clone()));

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

    let recent_activities: Vec<SummaryActivityDto> = if visible_ids.is_empty() {
        Vec::new()
    } else {
        IssueActivity::query()
            .filter(IssueActivity::issue_id.is_in(&visible_ids))
            .with(IssueActivity::actor)
            .order_by(IssueActivity::created_at.desc())
            .order_by(IssueActivity::id.desc())
            .limit(20)
            .get()
            .await?
            .into_iter()
            .filter_map(|act| {
                let (issue_key, issue_summary) = issue_lookup.get(&act.issue_id)?.clone();
                Some(SummaryActivityDto {
                    id: act.id,
                    issue_id: act.issue_id,
                    issue_key,
                    issue_summary,
                    actor: act.actor.as_ref().map(User::to_summary),
                    action: act.action,
                    field_name: act.field_name,
                    old_display: act.old_display,
                    new_display: act.new_display,
                    created_at: act.created_at,
                })
            })
            .collect()
    };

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

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "project": project,
            "stats": stats,
            "statusBreakdown": status_breakdown,
            "priorityBreakdown": priority_breakdown,
            "typeBreakdown": type_breakdown,
            "workload": workload,
            "recentActivities": recent_activities,
            "contributingTeams": contributing_teams,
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
        },
    )
    .into_response())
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

    let raw_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::archived_at.is_null() & Issue::deleted_at.is_null())
        .get()
        .await?;
    let visible_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?;

    let issue_map: HashMap<u64, (String, String)> =
        visible_issues.into_iter().map(|i| (i.id, (i.key, i.summary))).collect();
    let visible_ids: Vec<u64> = issue_map.keys().copied().collect();

    let raw_links = if visible_ids.is_empty() {
        Vec::new()
    } else {
        IssueDevLink::query()
            .filter(IssueDevLink::issue_id.is_in(&visible_ids))
            .order_by(IssueDevLink::occurred_at.desc())
            .order_by(IssueDevLink::id.desc())
            .get()
            .await?
    };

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
        },
    )
    .into_response())
}
