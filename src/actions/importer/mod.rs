pub mod jira_csv;
pub mod jira_json;

use std::collections::HashMap;

use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::actions::projects::create::{CreateProjectParams, create_project};
use crate::models::{
    DefaultAssignee, ImportJob, IssueType, OrgRole, Organization, OrganizationMember, Priority, Project,
    ProjectTemplate, Status, StatusCategory, User,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ImportSummary {
    pub projects_created: usize,
    pub projects_reused: usize,
    pub users_created: usize,
    pub issues_imported: usize,
    pub comments_imported: usize,
    pub links_imported: usize,
    pub attachments_imported: usize,
    pub key_map: HashMap<String, String>,
}

pub async fn update_import_progress(
    job: &mut ImportJob,
    progress_percent: i32,
    summary: &ImportSummary,
    errors: &[String],
) -> laravel::Result<()> {
    let summary_val = serde_json::to_value(summary).unwrap_or_else(|_| json!({}));
    let err_val = Value::Array(errors.iter().map(|e| Value::String(e.clone())).collect());
    update!(job {
        progress_percent,
        summary: summary_val.clone(),
        error_log: err_val.clone(),
    })
    .await?;

    let _ = broadcast::private(format!("imports.{}", job.id))
        .send(
            "import.progress",
            json!({
                "import_job_id": job.id,
                "status": job.status,
                "progress_percent": progress_percent,
                "summary": summary_val,
                "error_count": errors.len(),
            }),
        )
        .await;

    Ok(())
}

pub async fn resolve_or_create_org_user(
    org_id: u64,
    email_or_name: &str,
    display_name: Option<&str>,
    users_cache: &mut HashMap<String, User>,
    summary: &mut ImportSummary,
) -> laravel::Result<Option<User>> {
    let raw = email_or_name.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let key = raw.to_ascii_lowercase();
    if let Some(u) = users_cache.get(&key) {
        return Ok(Some(u.clone()));
    }

    let email = if raw.contains('@') {
        key.clone()
    } else {
        let slug: String = key
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '.' })
            .collect();
        format!("{slug}@imported.local")
    };

    if let Some(u) = users_cache.get(&email) {
        return Ok(Some(u.clone()));
    }

    let existing = User::first_where(User::email.eq(&email)).await?;
    let user = match existing {
        Some(u) => {
            let is_member = OrganizationMember::query()
                .filter(OrganizationMember::organization_id.eq(org_id) & OrganizationMember::user_id.eq(u.id))
                .exists()
                .await?;
            if is_member {
                u
            } else {
                // Never enroll a user from another organization by email; isolate with an org-scoped placeholder.
                let slug: String = key
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '.' })
                    .collect();
                let scoped_email = format!("org{org_id}.{slug}@imported.local");
                if let Some(scoped_user) = User::first_where(User::email.eq(&scoped_email)).await? {
                    let scoped_member = OrganizationMember::query()
                        .filter(
                            OrganizationMember::organization_id.eq(org_id)
                                & OrganizationMember::user_id.eq(scoped_user.id),
                        )
                        .exists()
                        .await?;
                    if !scoped_member {
                        create!(OrganizationMember {
                            organization_id: org_id,
                            user_id: scoped_user.id,
                            role: OrgRole::Member,
                            joined_at: laravel::now(),
                        })
                        .await?;
                    }
                    scoped_user
                } else {
                    let name = display_name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(raw);
                    let created = create!(User {
                        name,
                        email: &scoped_email,
                        email_verified_at: Some(laravel::now()),
                        active_organization_id: Some(org_id),
                    })
                    .await?;
                    create!(OrganizationMember {
                        organization_id: org_id,
                        user_id: created.id,
                        role: OrgRole::Member,
                        joined_at: laravel::now(),
                    })
                    .await?;
                    summary.users_created += 1;
                    created
                }
            }
        }
        None => {
            let name = display_name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(raw);
            let created = create!(User {
                name,
                email: &email,
                email_verified_at: Some(laravel::now()),
                active_organization_id: Some(org_id),
            })
            .await?;
            create!(OrganizationMember {
                organization_id: org_id,
                user_id: created.id,
                role: OrgRole::Member,
                joined_at: laravel::now(),
            })
            .await?;
            summary.users_created += 1;
            created
        }
    };

    users_cache.insert(key, user.clone());
    users_cache.insert(email, user.clone());
    Ok(Some(user))
}

pub async fn resolve_or_create_project(
    org_id: u64,
    raw_key: &str,
    raw_name: Option<&str>,
    template: ProjectTemplate,
    lead: &User,
    projects_cache: &mut HashMap<String, Project>,
    summary: &mut ImportSummary,
) -> laravel::Result<Project> {
    let key = normalize_project_key(raw_key);
    if let Some(p) = projects_cache.get(&key) {
        return Ok(p.clone());
    }

    if let Some(existing) = Project::first_where(Project::organization_id.eq(org_id) & Project::key.eq(&key)).await? {
        summary.projects_reused += 1;
        projects_cache.insert(key, existing.clone());
        return Ok(existing);
    }

    let name = raw_name.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&key);
    let org = Organization::find_or_fail(org_id).await?;
    let created = create_project(CreateProjectParams {
        organization: &org,
        creator: lead,
        key: &key,
        name,
        description: None,
        template,
        lead_id: Some(lead.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;
    summary.projects_created += 1;
    projects_cache.insert(key, created.clone());
    Ok(created)
}

/// Imported issues keep their source type, so a type-scoped project is widened to accept it.
pub async fn ensure_project_allows_issue_type(
    mut project: Project,
    issue_type_id: u64,
    projects_cache: &mut HashMap<String, Project>,
) -> laravel::Result<Project> {
    if project.allows_issue_type(issue_type_id) {
        return Ok(project);
    }
    let mut ids = project.scoped_issue_type_ids().unwrap_or_default();
    ids.push(issue_type_id);
    update!(project {
        issue_type_ids: Some(json!(ids)),
    })
    .await?;
    projects_cache.insert(project.key.clone(), project.clone());
    Ok(project)
}

pub async fn resolve_or_create_issue_type(org_id: u64, raw_name: &str) -> laravel::Result<IssueType> {
    ensure_organization_metadata_defaults(org_id).await?;
    let name = raw_name.trim();
    let all = IssueType::query()
        .filter(IssueType::organization_id.eq(org_id))
        .get()
        .await?;
    if let Some(found) = all
        .iter()
        .find(|t| t.name.eq_ignore_ascii_case(name) || t.slug.eq_ignore_ascii_case(name))
    {
        return Ok(found.clone());
    }
    if name.is_empty() {
        return all
            .into_iter()
            .find(|t| t.hierarchy_level == 1 && !t.is_subtask)
            .or_abort(500);
    }
    let slug = slugify(name);
    let is_subtask = name.to_ascii_lowercase().contains("sub");
    let level = if name.eq_ignore_ascii_case("epic") {
        2
    } else if is_subtask {
        0
    } else {
        1
    };
    create!(IssueType {
        organization_id: org_id,
        name,
        slug: &slug,
        icon: if is_subtask { "subtask" } else { "task" },
        color: "#0C66E4",
        hierarchy_level: level,
        is_subtask,
        is_system: false,
    })
    .await
}

pub async fn resolve_or_create_status(org_id: u64, raw_name: &str) -> laravel::Result<Status> {
    ensure_organization_metadata_defaults(org_id).await?;
    let name = raw_name.trim();
    let all = Status::query().filter(Status::organization_id.eq(org_id)).get().await?;
    if let Some(found) = all
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name) || s.slug.eq_ignore_ascii_case(name))
    {
        return Ok(found.clone());
    }
    if name.is_empty() {
        return all.into_iter().next().or_abort(500);
    }
    let lower = name.to_ascii_lowercase();
    let category = if lower.contains("done") || lower.contains("closed") || lower.contains("resolved") {
        StatusCategory::Done
    } else if lower.contains("progress") || lower.contains("review") || lower.contains("testing") {
        StatusCategory::InProgress
    } else {
        StatusCategory::ToDo
    };
    let slug = slugify(name);
    create!(Status {
        organization_id: org_id,
        name,
        slug: &slug,
        category,
        is_system: false,
    })
    .await
}

pub async fn resolve_or_create_priority(org_id: u64, raw_name: &str) -> laravel::Result<Priority> {
    ensure_organization_metadata_defaults(org_id).await?;
    let name = raw_name.trim();
    let all = Priority::query()
        .filter(Priority::organization_id.eq(org_id))
        .order_by(Priority::rank.asc())
        .get()
        .await?;
    if let Some(found) = all
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name) || p.slug.eq_ignore_ascii_case(name))
    {
        return Ok(found.clone());
    }
    if name.is_empty() {
        return Ok(all
            .iter()
            .find(|p| p.is_default)
            .cloned()
            .unwrap_or_else(|| all.into_iter().next().unwrap()));
    }
    let next_rank = all.iter().map(|p| p.rank).max().unwrap_or(0) + 1;
    let slug = slugify(name);
    create!(Priority {
        organization_id: org_id,
        name,
        slug: &slug,
        rank: next_rank,
        color: "#626F86",
        icon: "medium",
        is_default: false,
    })
    .await
}

pub fn normalize_project_key(raw: &str) -> String {
    let mut cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if cleaned.len() < 2 {
        cleaned = format!("IMP{cleaned}");
    }
    if cleaned.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        cleaned = format!("P{cleaned}");
    }
    cleaned.chars().take(12).collect()
}

pub fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_end_matches('-').to_owned()
}

pub fn parse_link_type(raw: &str) -> crate::models::IssueLinkType {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("block") {
        crate::models::IssueLinkType::Blocks
    } else if lower.contains("clone") {
        crate::models::IssueLinkType::Clones
    } else if lower.contains("dup") {
        crate::models::IssueLinkType::Duplicates
    } else if lower.contains("cause") {
        crate::models::IssueLinkType::Causes
    } else {
        crate::models::IssueLinkType::RelatesTo
    }
}

pub async fn insert_issue_link_if_missing(
    source_issue_id: u64,
    target_issue_id: u64,
    link_type: crate::models::IssueLinkType,
    created_by: u64,
) -> laravel::Result<bool> {
    if source_issue_id == target_issue_id {
        return Ok(false);
    }
    let lt_str = match link_type {
        crate::models::IssueLinkType::Blocks => "blocks",
        crate::models::IssueLinkType::Clones => "clones",
        crate::models::IssueLinkType::Duplicates => "duplicates",
        crate::models::IssueLinkType::RelatesTo => "relates_to",
        crate::models::IssueLinkType::Causes => "causes",
    };
    let sid = source_issue_id as i64;
    let tid = target_issue_id as i64;
    let uid = created_by as i64;
    let now = laravel::now();
    let inserted = db::query!(
        "INSERT INTO issue_links (source_issue_id, target_issue_id, link_type, created_by, created_at)
         VALUES ({sid}, {tid}, {lt_str}, {uid}, {now})
         ON CONFLICT (source_issue_id, target_issue_id, link_type) DO NOTHING"
    )
    .insert()
    .await?;
    Ok(inserted.rows_affected() > 0)
}
