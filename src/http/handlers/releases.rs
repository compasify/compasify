use std::collections::HashMap;

use laravel::db;
use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::json;

use crate::models::{
    Issue, IssueType, Project, ProjectPolicy, StatusCategory, User, UserSummary, Version, VersionStatus,
};
use crate::services::issue_security::IssueSecurityService;

#[derive(Serialize)]
pub struct VersionSummaryDto {
    pub id: u64,
    pub project_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub status: VersionStatus,
    pub start_date: Option<Date>,
    pub release_date: Option<Date>,
    pub released_at: Option<laravel::time::Timestamp>,
    pub total_count: usize,
    pub to_do_count: usize,
    pub in_progress_count: usize,
    pub done_count: usize,
}

#[derive(Serialize)]
pub struct ReleaseNoteGroup {
    pub issue_type: IssueType,
    pub issues: Vec<ReleaseIssueItem>,
}

#[derive(Serialize)]
pub struct ReleaseIssueItem {
    pub id: u64,
    pub key: String,
    pub summary: String,
    pub status_name: String,
    pub status_category: StatusCategory,
    pub priority_name: String,
    pub assignee: Option<UserSummary>,
}

#[derive(db::FromRow)]
struct IssueFixVersionRow {
    issue_id: i64,
    version_id: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreReleaseInput {
    #[validate(required, max_length(100))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    pub start_date: Option<Date>,
    pub release_date: Option<Date>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateReleaseInput {
    #[validate(required, max_length(100))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub description: Sometimes<Option<String>>,
    pub status: Sometimes<VersionStatus>,
    pub start_date: Sometimes<Option<Date>>,
    pub release_date: Sometimes<Option<Date>>,
}

pub async fn index(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;

    let versions = Version::query()
        .filter(Version::project_id.eq(project.id))
        .order_by(Version::id.desc())
        .get()
        .await?;

    let version_ids: Vec<i64> = versions.iter().map(|v| v.id as i64).collect();
    let mappings: Vec<IssueFixVersionRow> = if version_ids.is_empty() {
        Vec::new()
    } else {
        let mut placeholders = Vec::with_capacity(version_ids.len());
        for i in 1..=version_ids.len() {
            placeholders.push(format!("${i}"));
        }
        let sql = format!(
            "SELECT issue_id, version_id FROM issue_fix_versions WHERE version_id IN ({})",
            placeholders.join(", ")
        );
        let mut q = db::default_connection()?.query(laravel::db::AssertSqlSafe(sql));
        for vid in &version_ids {
            q = q.bind(*vid);
        }
        q.select_as::<IssueFixVersionRow>().await?
    };

    let issue_ids: Vec<u64> = mappings.iter().map(|m| m.issue_id as u64).collect();
    let issue_cat_map: HashMap<u64, StatusCategory> = if issue_ids.is_empty() {
        HashMap::new()
    } else {
        let raw_issues = Issue::query()
            .filter(Issue::project_id.eq(project.id) & Issue::id.is_in(issue_ids))
            .with(Issue::status)
            .get()
            .await?;
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues)
            .await?
            .into_iter()
            .map(|i| (i.id, i.status.category))
            .collect()
    };

    let mut counts: HashMap<u64, (usize, usize, usize, usize)> = HashMap::new();
    for m in mappings {
        let vid = m.version_id as u64;
        let iid = m.issue_id as u64;
        if let Some(cat) = issue_cat_map.get(&iid) {
            let entry = counts.entry(vid).or_insert((0, 0, 0, 0));
            entry.0 += 1;
            match cat {
                StatusCategory::ToDo => entry.1 += 1,
                StatusCategory::InProgress => entry.2 += 1,
                StatusCategory::Done => entry.3 += 1,
            }
        }
    }

    let dtos: Vec<VersionSummaryDto> = versions
        .into_iter()
        .map(|v| {
            let (total, todo, in_prog, done) = counts.get(&v.id).copied().unwrap_or((0, 0, 0, 0));
            VersionSummaryDto {
                id: v.id,
                project_id: v.project_id,
                name: v.name,
                description: v.description,
                status: v.status,
                start_date: v.start_date,
                release_date: v.release_date,
                released_at: v.released_at,
                total_count: total,
                to_do_count: todo,
                in_progress_count: in_prog,
                done_count: done,
            }
        })
        .collect();

    Ok(inertia::render(
        "Projects/Releases",
        props! {
            "project" => project,
            "versions" => dtos,
            "canAdminister" => can_administer,
        },
    ))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    project: Project,
    version: Version,
) -> laravel::Result<Page> {
    if version.project_id != project.id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;

    let vid = version.id as i64;
    let rows = db::query!("SELECT issue_id, version_id FROM issue_fix_versions WHERE version_id = {vid}")
        .select_as::<IssueFixVersionRow>()
        .await?;
    let issue_ids: Vec<u64> = rows.into_iter().map(|r| r.issue_id as u64).collect();

    let issues = if issue_ids.is_empty() {
        Vec::new()
    } else {
        let raw_issues = Issue::query()
            .filter(Issue::project_id.eq(project.id) & Issue::id.is_in(issue_ids))
            .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
            .order_by(Issue::issue_number.asc())
            .get()
            .await?;
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?
    };

    let mut to_do_count = 0_usize;
    let mut in_progress_count = 0_usize;
    let mut done_count = 0_usize;
    let mut groups_map: HashMap<u64, (IssueType, Vec<ReleaseIssueItem>)> = HashMap::new();

    for iss in &issues {
        match iss.status.category {
            StatusCategory::ToDo => to_do_count += 1,
            StatusCategory::InProgress => in_progress_count += 1,
            StatusCategory::Done => done_count += 1,
        }
        let item = ReleaseIssueItem {
            id: iss.id,
            key: iss.key.clone(),
            summary: iss.summary.clone(),
            status_name: iss.status.name.clone(),
            status_category: iss.status.category,
            priority_name: iss.priority.name.clone(),
            assignee: iss.assignee.as_ref().map(User::to_summary),
        };
        groups_map
            .entry(iss.issue_type_id)
            .or_insert_with(|| ((*iss.issue_type).clone(), Vec::new()))
            .1
            .push(item);
    }

    let mut release_notes: Vec<ReleaseNoteGroup> = groups_map
        .into_values()
        .map(|(issue_type, items)| ReleaseNoteGroup {
            issue_type,
            issues: items,
        })
        .collect();
    release_notes.sort_by_key(|g| g.issue_type.id);

    let flat_issues: Vec<ReleaseIssueItem> = issues
        .into_iter()
        .map(|iss| ReleaseIssueItem {
            id: iss.id,
            key: iss.key,
            summary: iss.summary,
            status_name: iss.status.name.clone(),
            status_category: iss.status.category,
            priority_name: iss.priority.name.clone(),
            assignee: iss.assignee.as_ref().map(User::to_summary),
        })
        .collect();

    Ok(inertia::render(
        "Projects/ReleaseShow",
        props! {
            "project" => project,
            "version" => version,
            "progress" => json!({
                "total": flat_issues.len(),
                "to_do": to_do_count,
                "in_progress": in_progress_count,
                "done": done_count,
            }),
            "issues" => flat_issues,
            "releaseNotes" => release_notes,
            "canAdminister" => can_administer,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreReleaseInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let name = form.name.trim().to_owned();
    let exists = Version::query()
        .filter(Version::project_id.eq(project.id) & Version::name.eq(&name))
        .exists()
        .await?;
    if exists {
        invalid!(name => "A release version with this name already exists in this project.");
    }

    let version = create!(Version {
        project_id: project.id,
        name: &name,
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        status: VersionStatus::Unreleased,
        start_date: form.start_date,
        release_date: form.release_date,
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(version).into_response());
    }

    inertia::flash("toast", format!("Version '{}' created.", version.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut version: Version,
    input: ValidRequest<UpdateReleaseInput>,
) -> laravel::Result<Response> {
    if version.project_id != project.id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    if let Sometimes::Present(ref name) = form.name {
        let trimmed = name.trim();
        if trimmed != version.name {
            let exists = Version::query()
                .filter(Version::project_id.eq(project.id) & Version::name.eq(trimmed) & Version::id.ne(version.id))
                .exists()
                .await?;
            if exists {
                invalid!(name => "A release version with this name already exists.");
            }
            update!(version { name: trimmed }).await?;
        }
    }
    if let Sometimes::Present(ref desc) = form.description {
        update!(version {
            description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(status) = form.status {
        let released_at = if status == VersionStatus::Released {
            version.released_at.or_else(|| Some(laravel::now().into()))
        } else if status == VersionStatus::Unreleased {
            None
        } else {
            version.released_at
        };
        update!(version { status, released_at }).await?;
    }
    if let Sometimes::Present(sd) = form.start_date {
        update!(version { start_date: sd }).await?;
    }
    if let Sometimes::Present(rd) = form.release_date {
        update!(version { release_date: rd }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(version).into_response());
    }

    inertia::flash("toast", "Version updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    version: Version,
) -> laravel::Result<Redirect> {
    if version.project_id != project.id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    version.delete().await?;
    inertia::flash("toast", "Version deleted.")?;
    Ok(Redirect::to(format!("/projects/{}/releases", project.id)))
}
