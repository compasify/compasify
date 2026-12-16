mod jira_provenance;

use std::collections::HashMap;

use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sync_jira::archive::{ArchiveDescription, ArchiveProvenance, ArchiveTemplate, JiraArchive};

use crate::actions::issues::create::CreateIssueParams;
use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::actions::projects::create::{CreateProjectParams, create_project};
use crate::models::{
    ActivityAction, Attachment, Comment, DefaultAssignee, ImportJob, Issue, IssueActivity, IssueType, OrgRole,
    Organization, OrganizationMember, Priority, Project, ProjectTemplate, Status, User,
};
use crate::services::tiptap;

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

    // Only preflighted projects may be reused. A concurrent creation must
    // conflict instead of silently switching to an unchecked destination.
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

async fn import_issue(
    mut params: CreateIssueParams,
    starter: &User,
    job_id: u64,
    source: Option<ArchiveProvenance>,
    old_key: &str,
    status_name: Option<&str>,
    errors: &mut Vec<String>,
) -> laravel::Result<Option<Issue>> {
    let name = status_name.map(str::trim).filter(|s| !s.is_empty());
    if let Some(name) = name {
        let statuses = Status::query()
            .filter(Status::organization_id.eq(params.project.organization_id))
            .get()
            .await?;
        let mut matches = statuses
            .iter()
            .filter(|s| s.name.eq_ignore_ascii_case(name) || s.slug.eq_ignore_ascii_case(name));
        if let Some(found) = matches.next()
            && matches.next().is_none()
        {
            params.status_id = Some(found.id);
        }
    }
    let requested = params.status_id;
    // A valid legacy issue without a stable source is still imported. Record
    // that uncertainty in the same transaction as the native issue.
    let imported = Box::pin(db::transaction(async |_| {
        let issue = crate::actions::issues::create::create_imported_issue(params, starter).await?;
        jira_provenance::record(job_id, old_key, source, &issue).await?;
        Ok(issue)
    }))
    .await;
    match imported {
        Ok(issue) => {
            if let Some(name) = name
                && Some(issue.status_id) != requested
            {
                let actual = Status::find_or_fail(issue.status_id).await?;
                errors.push(format!("Warning: {old_key} imported as {} in initial status '{}'. Jira status '{name}' was not uniquely matched or permitted by the workflow. Review and transition manually.",issue.key,actual.name));
            }
            Ok(Some(issue))
        }
        Err(err) if matches!(err.status().as_u16(), 403 | 404 | 422) => {
            errors.push(format!(
                "Issue '{old_key}' not imported: check project access, fields and workflow initial status ({err})."
            ));
            Ok(None)
        }
        Err(err) => Err(err),
    }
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
        crate::models::IssueLinkType::Precedes => "precedes",
        crate::models::IssueLinkType::CopiedTo => "copied_to",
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

pub async fn apply_archive(
    job: &mut ImportJob,
    archive: JiraArchive,
    revision: i64,
) -> laravel::Result<ImportSummary> {
    let org_id = job.organization_id;
    let starter = User::find_or_fail(job.started_by).await?;
    let mut summary = ImportSummary::default();
    let mut users_cache: HashMap<String, User> = HashMap::new();
    let mut projects_cache = crate::actions::sync::apps::archive_targets(job, &archive, revision).await?;
    summary.projects_reused = projects_cache.len();
    let mut errors = archive.parse_errors;
    let mut imported_issues_by_old_key: HashMap<String, Issue> = HashMap::new();
    let mut pending_links: Vec<(u64, String, String)> = Vec::new();

    for u in &archive.users {
        if let Err(e) = resolve_or_create_org_user(
            org_id,
            &u.identifier,
            u.display_name.as_deref(),
            &mut users_cache,
            &mut summary,
        )
        .await
        {
            errors.push(format!("User '{}': {e}", u.identifier));
        }
    }
    update_import_progress(job, 15, &summary, &errors).await?;

    for proj in &archive.projects {
        let tpl = match proj.template {
            ArchiveTemplate::Kanban => ProjectTemplate::Kanban,
            ArchiveTemplate::Scrum => ProjectTemplate::Scrum,
        };
        let lead = if let Some(lead_ident) = proj.lead_identifier.as_deref() {
            resolve_or_create_org_user(org_id, lead_ident, None, &mut users_cache, &mut summary)
                .await?
                .unwrap_or_else(|| starter.clone())
        } else {
            starter.clone()
        };
        if let Err(e) = resolve_or_create_project(
            org_id,
            &proj.key,
            proj.name.as_deref(),
            tpl,
            &lead,
            &mut projects_cache,
            &mut summary,
        )
        .await
        {
            errors.push(format!("Project '{}': {e}", proj.key));
        }
    }
    update_import_progress(job, 30, &summary, &errors).await?;

    let total = archive.issues.len().max(1);
    for (idx, item) in archive.issues.into_iter().enumerate() {
        let project = match resolve_or_create_project(
            org_id,
            &item.project_key,
            item.project_name.as_deref(),
            ProjectTemplate::Scrum,
            &starter,
            &mut projects_cache,
            &mut summary,
        )
        .await
        {
            Ok(p) => p,
            Err(e) => {
                errors.push(format!("Issue '{}' project error: {e}", item.old_key));
                continue;
            }
        };

        let issue_type = resolve_or_create_issue_type(org_id, &item.issue_type).await?;
        let project = ensure_project_allows_issue_type(project, issue_type.id, &mut projects_cache).await?;
        let priority = resolve_or_create_priority(org_id, &item.priority).await?;

        let reporter = if let Some(rep_ident) = item.reporter_identifier.as_deref() {
            resolve_or_create_org_user(
                org_id,
                rep_ident,
                item.reporter_display_name.as_deref(),
                &mut users_cache,
                &mut summary,
            )
            .await?
            .unwrap_or_else(|| starter.clone())
        } else {
            starter.clone()
        };

        let assignee_id = if let Some(ass_ident) = item.assignee_identifier.as_deref() {
            resolve_or_create_org_user(
                org_id,
                ass_ident,
                item.assignee_display_name.as_deref(),
                &mut users_cache,
                &mut summary,
            )
            .await?
            .map(|u| u.id)
        } else {
            None
        };

        let description_json = item.description.and_then(|desc| match desc {
            ArchiveDescription::PlainText(s) => Some(tiptap::plain_text_to_doc(&s)),
            ArchiveDescription::RichDoc(doc) => {
                let text = tiptap::extract_text(&doc);
                if text.is_empty() {
                    None
                } else {
                    Some(tiptap::plain_text_to_doc(&text))
                }
            }
        });

        let parent_id = item
            .parent_old_key
            .as_deref()
            .and_then(|pk| imported_issues_by_old_key.get(pk))
            .map(|p| p.id);

        let Some(created) = import_issue(
            CreateIssueParams {
                project,
                reporter: reporter.clone(),
                issue_type_id: issue_type.id,
                status_id: None,
                priority_id: Some(priority.id),
                summary: item.summary,
                description_json,
                assignee_id,
                team_id: None,
                parent_id,
                epic_id: None,
                story_points: item.story_points,
                original_estimate_minutes: None,
                start_date: None,
                due_date: None,
                labels: item.labels,
                component_ids: Vec::new(),
                fix_version_ids: Vec::new(),
                affects_version_ids: Vec::new(),
                automation_depth: 1,
            },
            &starter,
            job.id,
            item.provenance,
            &item.old_key,
            item.status.as_deref(),
            &mut errors,
        )
        .await?
        else {
            continue;
        };

        summary.issues_imported += 1;
        summary.key_map.insert(item.old_key.clone(), created.key.clone());

        for comment in item.comments {
            let c_author = if let Some(ca) = comment.author_identifier.as_deref() {
                resolve_or_create_org_user(org_id, ca, None, &mut users_cache, &mut summary)
                    .await?
                    .unwrap_or_else(|| reporter.clone())
            } else {
                reporter.clone()
            };
            let doc = tiptap::plain_text_to_doc(&comment.body);
            create!(Comment {
                issue_id: created.id,
                author_id: c_author.id,
                body_json: doc,
                body_text: &comment.body,
            })
            .await?;
            create!(IssueActivity {
                issue_id: created.id,
                actor_id: Some(c_author.id),
                action: ActivityAction::Commented,
                field_name: Some("comment"),
                new_display: Some(comment.body.chars().take(180).collect::<String>()),
                created_at: laravel::now(),
            })
            .await?;
            summary.comments_imported += 1;
        }

        for att in item.attachments {
            let size_bytes = att.content.len() as i64;
            let path = format!(
                "attachments/{}/imported_{}_{}",
                created.id,
                summary.attachments_imported + 1,
                att.filename
            );
            let stored = db::transaction(async |_| {
                crate::actions::sync::snapshot::fence::issue_file(&created).await?;
                if storage::disk("local")?.put(&path, &att.content).await.is_err() {
                    return Ok(false);
                }
                create!(Attachment {
                    issue_id: created.id,
                    uploader_id: reporter.id,
                    filename: &att.filename,
                    storage_disk: "local",
                    storage_path: &path,
                    mime_type: &att.mime_type,
                    size_bytes,
                    created_at: laravel::now(),
                })
                .await?;
                Ok(true)
            })
            .await?;
            if stored {
                summary.attachments_imported += 1;
            }
        }

        for link in item.links {
            pending_links.push((created.id, link.target_key, link.link_type));
        }

        imported_issues_by_old_key.insert(item.old_key, created);

        if idx % 5 == 0 || idx + 1 == total {
            let pct = 30 + (((idx + 1) * 55) / total) as i32;
            update_import_progress(job, pct.min(85), &summary, &errors).await?;
        }
    }

    for link in archive.top_links {
        if let Some(src) = imported_issues_by_old_key.get(&link.source_key) {
            pending_links.push((src.id, link.target_key, link.link_type));
        }
    }

    for (src_id, target_key, link_type) in pending_links {
        if let Some(target) = imported_issues_by_old_key.get(&target_key)
            && insert_issue_link_if_missing(src_id, target.id, parse_link_type(&link_type), starter.id).await?
        {
            summary.links_imported += 1;
        }
    }

    update_import_progress(job, 100, &summary, &errors).await?;
    Ok(summary)
}
