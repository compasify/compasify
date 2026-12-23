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

use super::components::ProjectPerson;
use crate::models::{
    ConfluenceInstance, ConfluenceSpaceMapping, Issue, IssueDevLink, IssueType, MergeRequestSummary,
    OrganizationMember, Project, ProjectPolicy, StatusCategory, User, Version, VersionStatus,
};
use crate::services::enterprise_integrations::{
    ConfluenceService, confluence_instance_to_dto, confluence_space_mapping_to_dto,
};
use crate::services::issue_security::IssueSecurityService;

#[derive(Serialize)]
pub struct VersionSummaryDto {
    pub id: u64,
    pub project_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub status: VersionStatus,
    pub sharing_scope: crate::models::VersionSharingScope,
    pub start_date: Option<Date>,
    pub release_date: Option<Date>,
    pub released_at: Option<laravel::time::Timestamp>,
    pub lead_id: Option<u64>,
    lead: Option<ProjectPerson>,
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
    assignee: Option<ProjectPerson>,
    pub merge_requests: Vec<MergeRequestSummary>,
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
    pub lead_id: Option<u64>,
    #[serde(default)]
    pub sharing_scope: crate::models::VersionSharingScope,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateReleaseInput {
    #[validate(required, max_length(100))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub description: Sometimes<Option<String>>,
    #[validate(max_length(20000))]
    pub release_notes: Sometimes<Option<String>>,
    pub status: Sometimes<VersionStatus>,
    pub sharing_scope: Sometimes<crate::models::VersionSharingScope>,
    pub start_date: Sometimes<Option<Date>>,
    pub release_date: Sometimes<Option<Date>>,
    pub lead_id: Sometimes<Option<u64>>,
}

pub async fn index(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;

    let versions = Version::query()
        .filter(Version::project_id.eq(project.id))
        .with(Version::lead)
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
            .filter(
                Issue::project_id.eq(project.id)
                    & Issue::id.is_in(issue_ids)
                    & Issue::archived_at.is_null()
                    & Issue::deleted_at.is_null(),
            )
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
                sharing_scope: v.sharing_scope,
                start_date: v.start_date,
                release_date: v.release_date,
                released_at: v.released_at,
                lead_id: v.lead_id,
                lead: v.lead.as_ref().map(ProjectPerson::from),
                total_count: total,
                to_do_count: todo,
                in_progress_count: in_prog,
                done_count: done,
            }
        })
        .collect();

    let users: Vec<ProjectPerson> = if can_administer {
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(project.organization_id))
            .with(OrganizationMember::user)
            .get()
            .await?
            .into_iter()
            .map(|member| ProjectPerson::from(&*member.user))
            .collect()
    } else {
        Vec::new()
    };

    Ok(inertia::render(
        "Projects/Releases",
        props! {
            "project" => project,
            "versions" => dtos,
            "canAdminister" => can_administer,
            "users" => users,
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
    let lead = match version.lead_id {
        Some(id) => User::find(id).await?.as_ref().map(ProjectPerson::from),
        None => None,
    };

    let vid = version.id as i64;
    let rows = db::query!("SELECT issue_id, version_id FROM issue_fix_versions WHERE version_id = {vid}")
        .select_as::<IssueFixVersionRow>()
        .await?;
    let issue_ids: Vec<u64> = rows.into_iter().map(|r| r.issue_id as u64).collect();

    let issues = if issue_ids.is_empty() {
        Vec::new()
    } else {
        let raw_issues = Issue::query()
            .filter(
                Issue::project_id.eq(project.id)
                    & Issue::id.is_in(issue_ids)
                    & Issue::archived_at.is_null()
                    & Issue::deleted_at.is_null(),
            )
            .with((Issue::issue_type, Issue::status, Issue::priority, Issue::assignee))
            .order_by(Issue::issue_number.asc())
            .get()
            .await?;
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?
    };

    let shown_ids: Vec<u64> = issues.iter().map(|issue| issue.id).collect();
    let merge_requests = IssueDevLink::merge_requests(&shown_ids).await?;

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
            assignee: iss.assignee.as_ref().map(ProjectPerson::from),
            merge_requests: merge_requests.get(&iss.id).cloned().unwrap_or_default(),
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
            assignee: iss.assignee.as_ref().map(ProjectPerson::from),
            merge_requests: merge_requests.get(&iss.id).cloned().unwrap_or_default(),
        })
        .collect();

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
    let confluence_instances: Vec<serde_json::Value> = confluence_instances_raw
        .iter()
        .map(confluence_instance_to_dto)
        .collect();
    let confluence_space_mappings: Vec<serde_json::Value> = confluence_space_mappings_raw
        .iter()
        .map(|m| {
            let inst_name = confluence_instances_raw
                .iter()
                .find(|i| i.id == m.confluence_instance_id)
                .map(|i| i.name.as_str());
            confluence_space_mapping_to_dto(m, inst_name)
        })
        .collect();

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let members: Vec<ProjectPerson> = org_members.into_iter().map(|m| ProjectPerson::from(&*m.user)).collect();

    Ok(inertia::render(
        "Projects/ReleaseShow",
        props! {
            "project" => project,
            "version" => version,
            "lead" => lead,
            "members" => members,
            "progress" => json!({
                "total": flat_issues.len(),
                "to_do": to_do_count,
                "in_progress": in_progress_count,
                "done": done_count,
            }),
            "issues" => flat_issues,
            "releaseNotes" => release_notes,
            "canAdminister" => can_administer,
            "confluenceInstances" => confluence_instances,
            "confluenceSpaceMappings" => confluence_space_mappings,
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

    validate_release_lead(&project, form.lead_id).await?;
    let version = create!(Version {
        project_id: project.id,
        name: &name,
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        status: VersionStatus::Unreleased,
        sharing_scope: form.sharing_scope,
        start_date: form.start_date,
        release_date: form.release_date,
        lead_id: form.lead_id,
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(version).into_response());
    }

    inertia::flash("toast", format!("Version '{}' created.", version.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn list_shared(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let versions = crate::services::project_hierarchy::shared_versions_for_project(&project).await?;
    Ok(Json(serde_json::json!({ "versions": versions })).into_response())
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
    let prev_status = version.status;
    let (form, request) = input.into_parts();

    db::transaction(async |_| {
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
        if let Sometimes::Present(ref notes) = form.release_notes {
            update!(version {
                release_notes: notes.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            })
            .await?;
        }
        if let Sometimes::Present(sharing_scope) = form.sharing_scope {
            update!(version { sharing_scope }).await?;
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
        if let Sometimes::Present(lead_id) = form.lead_id {
            validate_release_lead(&project, lead_id).await?;
            update!(version { lead_id }).await?;
        }
        Ok(())
    })
    .await?;

    if prev_status != VersionStatus::Released && version.status == VersionStatus::Released {
        let _ = crate::actions::issues::close_loop::close_loop_for_release(&version).await;
        let prov = crate::support::provenance::current();
        let depth = laravel::context::get::<u8>("automation.depth").unwrap_or(
            if prov.actor_type == crate::support::provenance::ActorType::Automation {
                1
            } else {
                0
            },
        );
        if let Err(err) = (crate::events::board_events::ReleasePublished {
            version_id: version.id,
            organization_id: project.organization_id,
            project_id: project.id,
            version_name: version.name.clone(),
            actor_id: user.id,
            actor_type: prov.actor_type,
            correlation_id: Some(prov.correlation_id),
            automation_depth: depth,
        })
        .dispatch()
        .await
        {
            tracing::warn!(version_id = version.id, error = %err, "Failed to dispatch ReleasePublished event");
        }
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

async fn validate_release_lead(project: &Project, lead_id: Option<u64>) -> laravel::Result<()> {
    if let Some(id) = lead_id
        && !OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(id),
            )
            .exists()
            .await?
    {
        invalid!(lead_id => "Release lead must be a member of this organization.");
    }
    Ok(())
}

#[laravel::input]
#[validate(authenticated)]
pub struct PublishConfluenceReleaseNotesInput {
    pub confluence_instance_id: Option<u64>,
    #[validate(max_length(64))]
    pub space_key: Option<String>,
    #[validate(max_length(64))]
    pub parent_id: Option<String>,
    #[validate(max_length(255))]
    pub title: Option<String>,
}

pub async fn publish_confluence_release_notes(
    Authenticated(user): Authenticated<User>,
    project: Project,
    version: Version,
    input: ValidRequest<PublishConfluenceReleaseNotesInput>,
) -> laravel::Result<Response> {
    if version.project_id != project.id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let space_mapping = ConfluenceSpaceMapping::query()
        .filter(ConfluenceSpaceMapping::project_id.eq(project.id))
        .order_by(ConfluenceSpaceMapping::id.asc())
        .first()
        .await?;

    let inst_id = form
        .confluence_instance_id
        .or_else(|| space_mapping.as_ref().map(|m| m.confluence_instance_id));

    let instance = if let Some(id) = inst_id {
        ConfluenceInstance::first_where(
            ConfluenceInstance::id.eq(id)
                & ConfluenceInstance::organization_id.eq(project.organization_id)
                & ConfluenceInstance::is_active.eq(true),
        )
        .await?
        .or_abort(404)?
    } else {
        ConfluenceInstance::query()
            .filter(
                ConfluenceInstance::organization_id.eq(project.organization_id)
                    & ConfluenceInstance::is_active.eq(true),
            )
            .order_by(ConfluenceInstance::id.asc())
            .first()
            .await?
            .or_abort(422)?
    };

    let space_key = match form
        .space_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| space_mapping.map(|m| m.space_key))
    {
        Some(k) => k,
        None => invalid!(space_key => "Confluence space_key is required."),
    };

    let title = form
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{} — Release Notes {}", project.key, version.name));

    let vid = version.id as i64;
    let mappings: Vec<IssueFixVersionRow> = db::default_connection()?
        .query(laravel::db::AssertSqlSafe(
            "SELECT issue_id, version_id FROM issue_fix_versions WHERE version_id = $1".to_owned(),
        ))
        .bind(vid)
        .select_as::<IssueFixVersionRow>()
        .await?;
    let issue_ids: Vec<u64> = mappings.into_iter().map(|m| m.issue_id as u64).collect();

    let visible_issues = if issue_ids.is_empty() {
        Vec::new()
    } else {
        let raw_issues = Issue::query()
            .filter(
                Issue::project_id.eq(project.id)
                    & Issue::id.is_in(issue_ids)
                    & Issue::archived_at.is_null()
                    & Issue::deleted_at.is_null(),
            )
            .with(Issue::issue_type)
            .with(Issue::status)
            .with(Issue::priority)
            .order_by(Issue::id.asc())
            .get()
            .await?;
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?
    };

    let mut groups: Vec<(IssueType, Vec<Issue>)> = Vec::new();
    for iss in visible_issues {
        if let Some((_, list)) = groups.iter_mut().find(|(it, _)| it.id == iss.issue_type.id) {
            list.push(iss);
        } else {
            let it = (*iss.issue_type).clone();
            groups.push((it, vec![iss]));
        }
    }

    let storage_xhtml = ConfluenceService::build_release_notes_xhtml(&project, &version, &groups);
    let fallback_md = format!("# {title}\n\nRelease notes for {} ({}).", version.name, project.key);
    let page = ConfluenceService::create_page_from_storage(
        &instance,
        &space_key,
        &title,
        form.parent_id.as_deref(),
        &storage_xhtml,
        &fallback_md,
    )
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({ "ok": true, "page": page })).into_response());
    }

    inertia::flash("toast", format!("Published Confluence release notes '{}'.", page.title))?;
    Ok(Redirect::back().into_response())
}
