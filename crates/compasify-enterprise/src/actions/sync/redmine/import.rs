//! Explicit, approval-bound import of staged Redmine inventory into Compasify projects.
//! Allows many-to-1 mappings for trackers, statuses, priorities, and users while
//! enforcing organization, project, and app-installation authorization on every target.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use laravel::model::{create, update};
use laravel::time::civil::Date;
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sync_redmine::staged::{StagedIssue, parse_staged_issue, summarize_inventory};

use super::markup::{self, TextFormatting};
use super::{Actor, Connection, lock, vault};
use crate::actions::importer::{ensure_project_allows_issue_type, insert_issue_link_if_missing, parse_link_type};
use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::actions::projects::create::{CreateProjectParams, create_sync_project};
use crate::models::{
    ActivityAction, Attachment, Board, BoardColumn, Comment, DefaultAssignee, Issue, IssueActivity, IssueLinkType,
    IssueSecurityLevel, IssueType, Organization, OrganizationPolicy, Priority, Project, ProjectPolicy,
    ProjectTemplate, Status, StatusCategory, User, Workflow, WorkflowStatus, WorkflowTransition,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::tiptap;
use crate::services::workflow_engine::WorkflowEngine;
use crate::support::lexorank;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ImportMapping {
    pub projects: BTreeMap<i64, i64>,
    pub trackers: BTreeMap<i64, i64>,
    pub statuses: BTreeMap<i64, i64>,
    pub priorities: BTreeMap<i64, i64>,
    #[serde(default)]
    pub users: BTreeMap<i64, i64>,
    #[serde(default)]
    pub text_formatting: TextFormatting,
}

#[derive(db::FromRow, Serialize)]
struct TargetOption {
    id: i64,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
}

#[derive(db::FromRow, Serialize)]
struct TargetUserOption {
    id: i64,
    name: String,
    email: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
}

#[derive(db::FromRow)]
struct IdentityUsernameRow {
    user_id: i64,
    external_username: String,
}

#[derive(db::FromRow)]
struct StagedRow {
    project_id: i64,
    source_id: i64,
    summary_cipher: String,
    detail_cipher: Option<String>,
    pending_detail: bool,
}

#[derive(db::FromRow)]
struct OriginRow {
    source_id: String,
    issue_id: i64,
}

async fn load_staged(conn: &Connection) -> laravel::Result<Vec<StagedIssue>> {
    let id = conn.connection_id;
    let rows = db::query!(
        "SELECT i.project_id,i.source_id,i.summary_cipher,i.detail_cipher,i.pending_detail
         FROM sync_redmine_inventory i
         JOIN sync_redmine_projects p USING(connection_id,project_id)
         WHERE i.connection_id={id} AND p.enabled AND i.verified
         ORDER BY i.project_id,i.source_id"
    )
    .select_as::<StagedRow>()
    .await?;

    let cipher = vault()?;
    let mut issues = Vec::with_capacity(rows.len());
    for row in rows {
        let use_detail = !row.pending_detail && row.detail_cipher.is_some();
        let (ciphertext, aad) = if use_detail {
            (
                row.detail_cipher.as_deref().unwrap_or(&row.summary_cipher),
                conn.aad(&format!("issue_details:{}:{}", row.project_id, row.source_id)),
            )
        } else {
            (
                row.summary_cipher.as_str(),
                conn.aad(&format!("issues:{}:{}", row.project_id, row.source_id)),
            )
        };
        let body: Value = cipher
            .decrypt_json(ciphertext, aad.as_bytes())
            .map_err(|_| laravel::abort(409))?;
        let parsed = parse_staged_issue(&body, row.project_id, use_detail).map_err(|_| laravel::abort(409))?;
        issues.push(parsed);
    }
    Ok(issues)
}

async fn existing_origins(connection_id: i64) -> laravel::Result<HashMap<i64, u64>> {
    let rows = db::query!("SELECT source_id,issue_id FROM sync_issue_origins WHERE connection_id={connection_id}")
        .select_as::<OriginRow>()
        .await?;
    let mut map = HashMap::with_capacity(rows.len());
    for row in rows {
        if let Ok(sid) = row.source_id.parse::<i64>() {
            map.insert(sid, row.issue_id as u64);
        }
    }
    Ok(map)
}

fn suggest_target(source_name: &str, targets: &[TargetOption]) -> Option<i64> {
    let lower = source_name.trim().to_lowercase();
    if let Some(exact) = targets.iter().find(|t| t.name.trim().to_lowercase() == lower) {
        return Some(exact.id);
    }
    // Common Redmine -> Compasify aliases
    let alias = match lower.as_str() {
        "new" | "open" | "reopened" | "feedback" => Some("to do"),
        "in progress" | "assigned" | "review" | "testing" => Some("in progress"),
        "resolved" | "closed" | "rejected" | "done" => Some("done"),
        "feature" | "enhancement" | "support" => Some("story"),
        "normal" => Some("medium"),
        "urgent" | "immediate" => Some("highest"),
        _ => None,
    };
    if let Some(target_alias) = alias
        && let Some(found) = targets.iter().find(|t| t.name.trim().to_lowercase() == target_alias)
    {
        return Some(found.id);
    }
    targets.first().map(|t| t.id)
}

fn suggest_project(source_name: &str, targets: &[TargetOption]) -> Option<i64> {
    let needle = source_name.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    let matches: Vec<i64> = targets
        .iter()
        .filter(|p| {
            p.name.trim().to_lowercase() == needle
                || p.key.as_deref().is_some_and(|k| k.trim().to_lowercase() == needle)
        })
        .map(|p| p.id)
        .collect();
    if matches.len() == 1 { Some(matches[0]) } else { None }
}

fn bare_username(raw: &str) -> String {
    let trimmed = raw.trim().to_lowercase();
    let after_slash = trimmed.rsplit('\\').next().unwrap_or(&trimmed);
    after_slash.split('@').next().unwrap_or(after_slash).trim().to_owned()
}

fn email_local_part(email: &str) -> Option<String> {
    let (local, _) = email.trim().split_once('@')?;
    let norm = local.trim().to_lowercase();
    (!norm.is_empty()).then_some(norm)
}

/// Auto-match a Redmine user display/login name to an active organization member.
/// Checks LDAP/external usernames first, then email, email local-part, and display name.
/// Returns `Some(id)` only when a tier yields a single unambiguous user.
fn suggest_user(
    source_name: &str,
    users: &[TargetUserOption],
    extra_usernames: &HashMap<i64, Vec<String>>,
) -> Option<i64> {
    let needle = source_name.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    let needle_bare = bare_username(&needle);

    let all_usernames = |u: &TargetUserOption| -> Vec<String> {
        let mut out = Vec::new();
        if let Some(primary) = &u.username {
            let trimmed = primary.trim().to_lowercase();
            if !trimmed.is_empty() {
                out.push(trimmed);
            }
        }
        if let Some(extras) = extra_usernames.get(&u.id) {
            for ext in extras {
                let trimmed = ext.trim().to_lowercase();
                if !trimmed.is_empty() && !out.contains(&trimmed) {
                    out.push(trimmed);
                }
            }
        }
        out
    };

    let check_tier = |predicate: &dyn Fn(&TargetUserOption) -> bool| -> Option<Option<i64>> {
        let matched: BTreeSet<i64> = users.iter().filter(|u| predicate(u)).map(|u| u.id).collect();
        match matched.len() {
            0 => None,
            1 => Some(matched.into_iter().next()),
            _ => Some(None),
        }
    };

    // 1. Exact external/LDAP username match
    if let Some(res) = check_tier(&|u| all_usernames(u).iter().any(|un| un == &needle)) {
        return res;
    }
    // 2. Bare external/LDAP username match (strips DOMAIN\ or @realm)
    if !needle_bare.is_empty()
        && let Some(res) = check_tier(&|u| all_usernames(u).iter().any(|un| bare_username(un) == needle_bare))
    {
        return res;
    }
    // 3. Exact full email match
    if let Some(res) = check_tier(&|u| u.email.trim().to_lowercase() == needle) {
        return res;
    }
    // 4. Email local-part match (e.g. "mau.tv" <-> "mau.tv@example.com")
    if !needle_bare.is_empty()
        && let Some(res) = check_tier(&|u| email_local_part(&u.email).is_some_and(|local| local == needle_bare))
    {
        return res;
    }
    // 5. Exact display name match
    if let Some(res) = check_tier(&|u| u.name.trim().to_lowercase() == needle) {
        return res;
    }

    None
}

fn compute_seal(actor: Actor, connection_id: i64, mapping: &ImportMapping, issues: &[StagedIssue]) -> String {
    let ids: Vec<(i64, i64, bool)> = issues.iter().map(|i| (i.project_id, i.id, i.has_detail)).collect();
    let payload = json!({
        "org": actor.org,
        "user": actor.user,
        "connection_id": connection_id,
        "mapping": mapping,
        "issues": ids,
    });
    hex::encode(Sha256::digest(payload.to_string().as_bytes()))
}

fn map_relation_type(raw: &str) -> IssueLinkType {
    match raw.trim().to_ascii_lowercase().as_str() {
        "blocks" | "blocked" => IssueLinkType::Blocks,
        "precedes" | "follows" => IssueLinkType::Precedes,
        "duplicates" | "duplicated" => IssueLinkType::Duplicates,
        "copied_to" | "copied_from" => IssueLinkType::CopiedTo,
        other => parse_link_type(other),
    }
}

async fn validate_mapping(
    actor: Actor,
    connection_id: i64,
    issues: &[StagedIssue],
    mapping: &ImportMapping,
    persist_targets: bool,
) -> laravel::Result<HashMap<i64, Project>> {
    let org = actor.org;
    let user = User::find_or_fail(actor.user as u64).await?;

    let src_projects: BTreeSet<i64> = issues.iter().map(|i| i.project_id).collect();
    let src_trackers: BTreeSet<i64> = issues.iter().map(|i| i.tracker.id).collect();
    let src_statuses: BTreeSet<i64> = issues.iter().map(|i| i.status.id).collect();
    let src_priorities: BTreeSet<i64> = issues.iter().map(|i| i.priority.id).collect();

    abort_unless(
        !src_projects.is_empty()
            && src_projects.iter().all(|id| mapping.projects.contains_key(id))
            && src_trackers.iter().all(|id| mapping.trackers.contains_key(id))
            && src_statuses.iter().all(|id| mapping.statuses.contains_key(id))
            && src_priorities.iter().all(|id| mapping.priorities.contains_key(id)),
        422,
    )?;

    let target_project_ids: Vec<i64> = mapping
        .projects
        .values()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    abort_unless(target_project_ids.iter().all(|id| *id > 0), 422)?;
    super::super::apps::redmine_import_targets(actor, connection_id, &target_project_ids, persist_targets).await?;

    let mut project_models = HashMap::new();
    for pid in target_project_ids {
        let project = Project::find_or_fail(pid as u64).await?;
        abort_unless(
            project.organization_id == org as u64 && project.archived_at.is_none(),
            422,
        )?;
        user.authorize(ProjectPolicy::administer, &project).await?;
        user.authorize(ProjectPolicy::browse, &project).await?;
        user.authorize(ProjectPolicy::create_issues, &project).await?;
        project_models.insert(pid, project);
    }

    for &tid in mapping.trackers.values().collect::<BTreeSet<_>>() {
        db::query!(
            "SELECT id FROM issue_types WHERE organization_id={org} AND id={tid}
             AND NOT is_subtask AND hierarchy_level > 0"
        )
        .scalar::<i64>()
        .await?
        .or_abort(422)?;
    }

    for &sid in mapping.statuses.values().collect::<BTreeSet<_>>() {
        db::query!("SELECT id FROM statuses WHERE organization_id={org} AND id={sid}")
            .scalar::<i64>()
            .await?
            .or_abort(422)?;
    }

    for &qid in mapping.priorities.values().collect::<BTreeSet<_>>() {
        db::query!("SELECT id FROM priorities WHERE organization_id={org} AND id={qid}")
            .scalar::<i64>()
            .await?
            .or_abort(422)?;
    }

    for &uid in mapping.users.values().collect::<BTreeSet<_>>() {
        db::query!(
            "SELECT u.id FROM users u JOIN organization_members m ON m.user_id=u.id
             WHERE m.organization_id={org} AND u.id={uid} AND u.suspended_at IS NULL AND u.auth_source<>'agent'"
        )
        .scalar::<i64>()
        .await?
        .or_abort(422)?;
    }

    Ok(project_models)
}

pub async fn import_options(actor: Actor, id: i64) -> laravel::Result<Value> {
    let org = actor.org;
    db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        let discovery = conn.discovery()?;
        let issues = load_staged(&conn).await?;
        let known_projects: Vec<(i64, String)> = discovery.projects.into_iter().map(|p| (p.id, p.name)).collect();
        let approved_ids: BTreeSet<i64> = super::active_ids(id).await?.into_iter().collect();
        let scoped_known: Vec<(i64, String)> = known_projects
            .into_iter()
            .filter(|(pid, _)| approved_ids.contains(pid))
            .collect();
        let catalog = summarize_inventory(&issues, &scoped_known);
        let origins = existing_origins(id).await?;
        let already_imported = issues.iter().filter(|i| origins.contains_key(&i.id)).count();

        let projects = db::query!(
            "SELECT id, name, key, NULL::text AS category FROM projects
             WHERE organization_id={org} AND archived_at IS NULL ORDER BY name, id"
        )
        .select_as::<TargetOption>()
        .await?;
        let issue_types = db::query!(
            "SELECT id, name, NULL::text AS key, NULL::text AS category FROM issue_types
             WHERE organization_id={org} AND NOT is_subtask AND hierarchy_level > 0
             ORDER BY (slug = 'task') DESC, id"
        )
        .select_as::<TargetOption>()
        .await?;
        let statuses = db::query!(
            "SELECT id, name, NULL::text AS key, category::text AS category FROM statuses
             WHERE organization_id={org} ORDER BY id"
        )
        .select_as::<TargetOption>()
        .await?;
        let priorities = db::query!(
            "SELECT id, name, NULL::text AS key, NULL::text AS category FROM priorities
             WHERE organization_id={org} ORDER BY is_default DESC, rank ASC, id"
        )
        .select_as::<TargetOption>()
        .await?;
        let users = db::query!(
            "SELECT u.id, u.name, u.email,
                    (SELECT ei.external_username
                     FROM external_identities ei
                     WHERE ei.organization_id = {org}
                       AND ei.user_id = u.id
                       AND ei.external_username IS NOT NULL
                       AND BTRIM(ei.external_username) <> ''
                     ORDER BY (ei.provider_type = 'ldap') DESC, ei.last_synced_at DESC NULLS LAST, ei.id DESC
                     LIMIT 1) AS username
             FROM users u
             JOIN organization_members m ON m.user_id=u.id
             WHERE m.organization_id={org} AND u.suspended_at IS NULL AND u.auth_source<>'agent'
             ORDER BY u.name, u.id"
        )
        .select_as::<TargetUserOption>()
        .await?;
        let identity_rows = db::query!(
            "SELECT ei.user_id, ei.external_username
             FROM external_identities ei
             JOIN organization_members m ON m.organization_id = ei.organization_id AND m.user_id = ei.user_id
             WHERE ei.organization_id = {org}
               AND ei.external_username IS NOT NULL
               AND BTRIM(ei.external_username) <> ''"
        )
        .select_as::<IdentityUsernameRow>()
        .await?;
        let mut extra_usernames: HashMap<i64, Vec<String>> = HashMap::new();
        for row in identity_rows {
            extra_usernames
                .entry(row.user_id)
                .or_default()
                .push(row.external_username);
        }

        #[derive(db::FromRow)]
        struct OriginProjectRow {
            source_id: String,
            project_id: i64,
        }
        let origin_projects: HashMap<i64, i64> = db::query!(
            "SELECT o.source_id, i.project_id
             FROM sync_issue_origins o
             JOIN issues i ON i.id = o.issue_id
             WHERE o.connection_id = {id}
               AND i.deleted_at IS NULL"
        )
        .select_as::<OriginProjectRow>()
        .await?
        .into_iter()
        .filter_map(|r| r.source_id.parse::<i64>().ok().map(|sid| (sid, r.project_id)))
        .collect();
        let active_target_ids: BTreeSet<i64> = projects.iter().map(|p| p.id).collect();
        let mut total_by_proj: HashMap<i64, usize> = HashMap::new();
        let mut detailed_by_proj: HashMap<i64, usize> = HashMap::new();
        let mut imported_by_proj: HashMap<i64, usize> = HashMap::new();
        let mut attachments_by_proj: HashMap<i64, usize> = HashMap::new();
        let mut imported_targets_by_proj: HashMap<i64, BTreeSet<i64>> = HashMap::new();
        for issue in &issues {
            *total_by_proj.entry(issue.project_id).or_insert(0) += 1;
            *attachments_by_proj.entry(issue.project_id).or_insert(0) += issue.attachments.len();
            if issue.has_detail {
                *detailed_by_proj.entry(issue.project_id).or_insert(0) += 1;
            }
            if let Some(&dst_pid) = origin_projects.get(&issue.id) {
                *imported_by_proj.entry(issue.project_id).or_insert(0) += 1;
                if active_target_ids.contains(&dst_pid) {
                    imported_targets_by_proj
                        .entry(issue.project_id)
                        .or_default()
                        .insert(dst_pid);
                }
            }
        }
        let attachments_available: usize = issues.iter().map(|i| i.attachments.len()).sum();
        let suggested_text_formatting = markup::detect_text_formatting(&issues);
        let source_projects: Vec<Value> = catalog
            .projects
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "total_issues": total_by_proj.get(&p.id).copied().unwrap_or(0),
                    "detailed_issues": detailed_by_proj.get(&p.id).copied().unwrap_or(0),
                    "already_imported": imported_by_proj.get(&p.id).copied().unwrap_or(0),
                    "attachments": attachments_by_proj.get(&p.id).copied().unwrap_or(0),
                })
            })
            .collect();

        let suggested_projects: BTreeMap<i64, i64> = catalog
            .projects
            .iter()
            .filter_map(|p| {
                let remembered = imported_targets_by_proj
                    .get(&p.id)
                    .filter(|set| set.len() == 1)
                    .and_then(|set| set.iter().next().copied());
                remembered
                    .or_else(|| suggest_project(&p.name, &projects))
                    .map(|pid| (p.id, pid))
            })
            .collect();
        let suggested_trackers: BTreeMap<i64, i64> = catalog
            .trackers
            .iter()
            .filter_map(|t| suggest_target(&t.name, &issue_types).map(|tid| (t.id, tid)))
            .collect();
        let suggested_statuses: BTreeMap<i64, i64> = catalog
            .statuses
            .iter()
            .filter_map(|s| suggest_target(&s.name, &statuses).map(|sid| (s.id, sid)))
            .collect();
        let suggested_priorities: BTreeMap<i64, i64> = catalog
            .priorities
            .iter()
            .filter_map(|p| suggest_target(&p.name, &priorities).map(|pid| (p.id, pid)))
            .collect();
        let suggested_users: BTreeMap<i64, i64> = catalog
            .users
            .iter()
            .filter_map(|u| suggest_user(&u.name, &users, &extra_usernames).map(|uid| (u.id, uid)))
            .collect();

        Ok(json!({
            "connection_id": id,
            "source": {
                "projects": source_projects,
                "trackers": catalog.trackers,
                "statuses": catalog.statuses,
                "priorities": catalog.priorities,
                "users": catalog.users,
                "total_issues": catalog.total_issues,
                "detailed_issues": catalog.detailed_issues,
                "already_imported": already_imported,
                "attachments_available": attachments_available,
            },
            "targets": {
                "projects": projects,
                "issue_types": issue_types,
                "statuses": statuses,
                "priorities": priorities,
                "users": users,
            },
            "suggested": {
                "projects": suggested_projects,
                "trackers": suggested_trackers,
                "statuses": suggested_statuses,
                "priorities": suggested_priorities,
                "users": suggested_users,
                "text_formatting": suggested_text_formatting,
            }
        }))
    })
    .await
}

pub async fn create_target_project(
    actor: Actor,
    id: i64,
    key: &str,
    name: &str,
    template: Option<&str>,
) -> laravel::Result<Value> {
    let key = key.trim().to_ascii_uppercase();
    let name = name.trim();
    abort_unless(
        (2..=10).contains(&key.len())
            && key.bytes().all(|b| b.is_ascii_alphanumeric())
            && !name.is_empty()
            && name.chars().count() <= 120,
        422,
    )?;
    let tpl = match template.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("scrum") => ProjectTemplate::Scrum,
        _ => ProjectTemplate::Kanban,
    };
    db::transaction(async |_| {
        let _ = lock(actor, id).await?;
        let user = User::find_or_fail(actor.user as u64).await?;
        let organization = Organization::find_or_fail(actor.org as u64).await?;
        let project = create_sync_project(CreateProjectParams {
            organization: &organization,
            creator: &user,
            key: &key,
            name,
            description: None,
            template: tpl,
            lead_id: Some(user.id),
            default_assignee: DefaultAssignee::Unassigned,
            avatar_color: None,
            permission_scheme_id: None,
            category_id: None,
            notification_scheme_id: None,
        })
        .await?;
        Ok(json!({ "id": project.id, "key": project.key, "name": project.name }))
    })
    .await
}

pub async fn create_target_issue_type(
    actor: Actor,
    id: i64,
    name: &str,
    hierarchy_level: Option<i32>,
) -> laravel::Result<Value> {
    let name = name.trim();
    abort_unless(!name.is_empty() && name.chars().count() <= 60, 422)?;
    let slug = name.slug();
    abort_unless(!slug.is_empty(), 422)?;
    let level = match hierarchy_level {
        Some(2) => 2,
        _ => 1,
    };
    let lower = name.to_lowercase();
    let (icon, color) = if level == 2 {
        ("zap", "#904EE2")
    } else if lower.contains("bug") || lower.contains("defect") || lower.contains("lỗi") {
        ("bug", "#C9372C")
    } else {
        ("bookmark", "#0C66E4")
    };

    db::transaction(async |_| {
        let _ = lock(actor, id).await?;
        let user = User::find_or_fail(actor.user as u64).await?;
        let organization = Organization::find_or_fail(actor.org as u64).await?;
        user.authorize(OrganizationPolicy::manage_schemes, &organization)
            .await?;
        ensure_organization_metadata_defaults(organization.id).await?;

        let exists = IssueType::query()
            .filter(IssueType::organization_id.eq(organization.id) & IssueType::slug.eq(&slug))
            .exists()
            .await?;
        abort_unless(!exists, 422)?;

        let created = create!(IssueType {
            organization_id: organization.id,
            name,
            slug: &slug,
            icon,
            color,
            hierarchy_level: level,
            is_subtask: false,
            is_system: false,
        })
        .await?;

        Ok(json!({ "id": created.id, "name": created.name }))
    })
    .await
}

pub async fn create_target_status(
    actor: Actor,
    id: i64,
    name: &str,
    category: &str,
    target_project_ids: &[i64],
) -> laravel::Result<Value> {
    let name = name.trim();
    abort_unless(!name.is_empty() && name.chars().count() <= 80, 422)?;
    let slug = name.slug();
    abort_unless(!slug.is_empty(), 422)?;
    let status_category = match category.trim().to_ascii_lowercase().as_str() {
        "to_do" => StatusCategory::ToDo,
        "in_progress" => StatusCategory::InProgress,
        "done" => StatusCategory::Done,
        _ => return Err(laravel::abort(422)),
    };

    let unique_project_ids: BTreeSet<i64> = target_project_ids.iter().copied().filter(|pid| *pid > 0).collect();

    db::transaction(async |_| {
        let _ = lock(actor, id).await?;
        let user = User::find_or_fail(actor.user as u64).await?;
        let organization = Organization::find_or_fail(actor.org as u64).await?;
        user.authorize(OrganizationPolicy::manage_schemes, &organization)
            .await?;
        ensure_organization_metadata_defaults(organization.id).await?;

        let status = Status::insert_if_slug_available(organization.id, name, &slug, status_category, None)
            .await?
            .or_abort(422)?;

        let mut workflow_ids = BTreeSet::new();
        if let Some(default_wf) =
            Workflow::first_where(Workflow::organization_id.eq(organization.id) & Workflow::is_default.eq(true)).await?
        {
            workflow_ids.insert(default_wf.id);
        }

        let mut admin_projects = Vec::new();
        let org_issue_type_ids: Vec<u64> = IssueType::query()
            .filter(IssueType::organization_id.eq(organization.id))
            .pluck(IssueType::id)
            .await?;

        for pid in unique_project_ids {
            if let Some(project) = Project::find(pid as u64).await?
                && project.organization_id == organization.id
                && project.archived_at.is_none()
                && user.can(ProjectPolicy::administer, &project).await?
            {
                for &type_id in &org_issue_type_ids {
                    if project.allows_issue_type(type_id)
                        && let Some(wf) = WorkflowEngine::resolve_workflow(&project, type_id).await?
                    {
                        workflow_ids.insert(wf.id);
                    }
                }
                admin_projects.push(project);
            }
        }

        let org_i64 = organization.id as i64;
        for workflow_id in workflow_ids {
            let wid = workflow_id as i64;
            db::query!("SELECT id FROM workflows WHERE id = {wid} AND organization_id = {org_i64} FOR UPDATE")
                .scalar::<i64>()
                .await?
                .or_abort(404)?;

            let existing_nodes = WorkflowStatus::query()
                .filter(WorkflowStatus::workflow_id.eq(workflow_id))
                .get()
                .await?;
            if existing_nodes.iter().any(|n| n.status_id == status.id) {
                continue;
            }
            let next_x = existing_nodes.iter().map(|n| n.pos_x).max().map_or(100, |x| x + 240);
            create!(WorkflowStatus {
                workflow_id,
                status_id: status.id,
                pos_x: next_x,
                pos_y: 160,
                is_initial: false,
            })
            .await?;

            let has_transition = WorkflowTransition::query()
                .filter(
                    WorkflowTransition::workflow_id.eq(workflow_id) & WorkflowTransition::to_status_id.eq(status.id),
                )
                .exists()
                .await?;
            if !has_transition {
                let post_functions = if status_category == StatusCategory::Done {
                    json!([{"type": "set_resolved_at"}])
                } else {
                    json!([{"type": "clear_resolution"}])
                };
                create!(WorkflowTransition {
                    workflow_id,
                    from_status_id: None,
                    to_status_id: status.id,
                    name: &status.name,
                    description: Some(&format!("Move issue to {}", status.name)),
                    post_functions,
                })
                .await?;
            }
        }

        if !admin_projects.is_empty() {
            let status_categories: HashMap<u64, StatusCategory> = Status::query()
                .filter(Status::organization_id.eq(organization.id))
                .get()
                .await?
                .into_iter()
                .map(|s| (s.id, s.category))
                .collect();

            for project in admin_projects {
                let Some(board) = Board::first_where(Board::project_id.eq(project.id)).await? else {
                    continue;
                };
                let bid = board.id as i64;
                db::query!("SELECT id FROM boards WHERE id = {bid} FOR NO KEY UPDATE")
                    .scalar::<i64>()
                    .await?;
                let columns = BoardColumn::query()
                    .filter(BoardColumn::board_id.eq(board.id))
                    .order_by(BoardColumn::position)
                    .get()
                    .await?;
                if columns.is_empty() {
                    continue;
                }
                let already_mapped = columns.iter().any(|col| {
                    serde_json::from_value::<Vec<u64>>(col.status_ids.clone())
                        .unwrap_or_default()
                        .contains(&status.id)
                });
                if already_mapped {
                    continue;
                }
                let target_col = columns
                    .iter()
                    .find(|col| {
                        serde_json::from_value::<Vec<u64>>(col.status_ids.clone())
                            .unwrap_or_default()
                            .iter()
                            .any(|sid| status_categories.get(sid) == Some(&status_category))
                    })
                    .or_else(|| match status_category {
                        StatusCategory::ToDo => columns.first(),
                        StatusCategory::Done => columns.last(),
                        StatusCategory::InProgress => columns.get(columns.len() / 2),
                    })
                    .cloned();
                if let Some(mut col) = target_col {
                    let mut ids: Vec<u64> = serde_json::from_value(col.status_ids.clone()).unwrap_or_default();
                    if !ids.contains(&status.id) {
                        ids.push(status.id);
                        update!(col { status_ids: json!(ids) }).await?;
                    }
                }
            }
        }

        Ok(json!({
            "id": status.id,
            "name": status.name,
            "category": status.category,
        }))
    })
    .await
}

pub async fn import_preview(actor: Actor, id: i64, mapping: ImportMapping) -> laravel::Result<Value> {
    db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        let approved: BTreeSet<i64> = super::active_ids(id).await?.into_iter().collect();
        abort_unless(
            !mapping.projects.is_empty() && mapping.projects.keys().all(|k| approved.contains(k)),
            422,
        )?;
        let issues: Vec<StagedIssue> = load_staged(&conn)
            .await?
            .into_iter()
            .filter(|i| mapping.projects.contains_key(&i.project_id))
            .collect();
        let _ = validate_mapping(actor, id, &issues, &mapping, false).await?;
        let origins = existing_origins(id).await?;
        let known_issue_ids: BTreeSet<i64> = issues.iter().map(|i| i.id).chain(origins.keys().copied()).collect();

        let to_create = issues.iter().filter(|i| !origins.contains_key(&i.id)).count();
        let already_imported = issues.len().saturating_sub(to_create);
        let detailed_issues = issues.iter().filter(|i| i.has_detail).count();
        let comments_available: usize = issues
            .iter()
            .flat_map(|i| i.journals.iter())
            .filter(|j| !j.private_notes && !j.notes.is_empty())
            .count();
        let relations_available: usize = issues
            .iter()
            .flat_map(|i| i.relations.iter())
            .filter(|r| known_issue_ids.contains(&r.issue_id) && known_issue_ids.contains(&r.issue_to_id))
            .count();
        let attachments_available: usize = issues.iter().map(|i| i.attachments.len()).sum();

        let seal = compute_seal(actor, id, &mapping, &issues);
        Ok(json!({
            "seal": seal,
            "total_issues": issues.len(),
            "to_create": to_create,
            "already_imported": already_imported,
            "detailed_issues": detailed_issues,
            "pending_details": issues.len().saturating_sub(detailed_issues),
            "comments_available": comments_available,
            "relations_available": relations_available,
            "attachments_available": attachments_available,
        }))
    })
    .await
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    let trimmed = input.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_owned()
    } else {
        trimmed.chars().take(max_chars).collect()
    }
}

async fn ensure_historical_author(
    org: i64,
    connection_id: i64,
    source_id: &str,
    display_name: &str,
    user_id: Option<i64>,
    cache: &mut HashMap<String, i64>,
) -> laravel::Result<i64> {
    if let Some(&existing) = cache.get(source_id) {
        return Ok(existing);
    }
    let inserted = db::query!(
        "INSERT INTO sync_historical_authors(organization_id,connection_id,source_id,display_name,user_id)
         VALUES({org},{connection_id},{source_id},{display_name},{user_id})
         ON CONFLICT (connection_id, source_id) DO UPDATE SET display_name=EXCLUDED.display_name
         RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    cache.insert(source_id.to_owned(), inserted);
    Ok(inserted)
}

async fn allocate_project_ranks(dst_pid: i64, count: usize) -> laravel::Result<VecDeque<String>> {
    #[derive(db::FromRow)]
    struct IdRow {
        id: i64,
    }
    let last_rank = db::query!("SELECT rank FROM issues WHERE project_id = {dst_pid} ORDER BY rank DESC LIMIT 1")
        .scalar::<String>()
        .await?;
    let needs_rebalance = last_rank
        .as_deref()
        .is_some_and(|r| r.len() > 9 || r >= "0|xzzzzz:" || lexorank::needs_rebalance(r));
    if needs_rebalance {
        let existing_ids: Vec<i64> = db::query!(
            "SELECT id FROM issues WHERE project_id = {dst_pid} ORDER BY rank ASC, id ASC FOR UPDATE"
        )
        .select_as::<IdRow>()
        .await?
        .into_iter()
        .map(|r| r.id)
        .collect();
        let all_ranks = lexorank::rebalance(existing_ids.len() + count);
        for (existing_id, new_rank) in existing_ids.iter().zip(all_ranks.iter()) {
            db::query!("UPDATE issues SET rank = {new_rank} WHERE id = {existing_id}")
                .update()
                .await?;
        }
        return Ok(all_ranks.into_iter().skip(existing_ids.len()).collect());
    }
    if last_rank.is_none() && count > 1 {
        return Ok(lexorank::rebalance(count).into_iter().collect());
    }
    let mut ranks = VecDeque::with_capacity(count);
    let mut prev = last_rank;
    for _ in 0..count {
        let next = match prev.as_deref() {
            Some(r) => lexorank::after(r),
            None => lexorank::INITIAL_RANK.to_owned(),
        };
        ranks.push_back(next.clone());
        prev = Some(next);
    }
    Ok(ranks)
}

pub async fn import_apply(
    actor: Actor,
    id: i64,
    mapping: ImportMapping,
    expected_seal: &str,
) -> laravel::Result<Value> {
    let starter = User::find_or_fail(actor.user as u64).await?;
    let org = actor.org;
    let org_u64 = org as u64;

    let (result, created_issue_ids, touched_project_ids) = db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        ensure_organization_metadata_defaults(org_u64).await?;
        let approved: BTreeSet<i64> = super::active_ids(id).await?.into_iter().collect();
        abort_unless(
            !mapping.projects.is_empty() && mapping.projects.keys().all(|k| approved.contains(k)),
            422,
        )?;
        let issues: Vec<StagedIssue> = load_staged(&conn)
            .await?
            .into_iter()
            .filter(|i| mapping.projects.contains_key(&i.project_id))
            .collect();
        let mut projects_by_id = validate_mapping(actor, id, &issues, &mapping, true).await?;

        let actual_seal = compute_seal(actor, id, &mapping, &issues);
        abort_unless(actual_seal == expected_seal, 409)?;

        let mut projects_cache: HashMap<String, Project> =
            projects_by_id.values().map(|p| (p.key.clone(), p.clone())).collect();

        // Ensure target projects allow all mapped issue types
        for (&src_pid, &dst_pid) in &mapping.projects {
            let needed_types: BTreeSet<u64> = issues
                .iter()
                .filter(|i| i.project_id == src_pid)
                .map(|i| mapping.trackers[&i.tracker.id] as u64)
                .collect();
            for tid in needed_types {
                if let Some(proj) = projects_by_id.get(&dst_pid).cloned() {
                    let updated = ensure_project_allows_issue_type(proj, tid, &mut projects_cache).await?;
                    projects_by_id.insert(dst_pid, updated);
                }
            }
        }

        // Preload target project permissions, security levels, metadata, users, and historical authors once.
        let mut can_transition_by_project: HashMap<i64, bool> = HashMap::new();
        let mut security_level_by_project: HashMap<i64, Option<u64>> = HashMap::new();
        for (&dst_pid, project) in &projects_by_id {
            let can_tr = starter.can(ProjectPolicy::transition_issues, project).await?;
            can_transition_by_project.insert(dst_pid, can_tr);
            let sec_level = if let Some(sid) = project.issue_security_scheme_id {
                let sid_i64 = sid as i64;
                db::query!("SELECT id FROM issue_security_schemes WHERE id = {sid_i64} FOR SHARE")
                    .scalar::<i64>()
                    .await?
                    .or_abort(404)?;
                IssueSecurityLevel::first_where(
                    IssueSecurityLevel::issue_security_scheme_id.eq(sid) & IssueSecurityLevel::is_default.eq(true),
                )
                .await?
                .map(|level| level.id)
            } else {
                None
            };
            security_level_by_project.insert(dst_pid, sec_level);
        }

        let statuses_by_id: HashMap<u64, Status> = Status::query()
            .filter(Status::organization_id.eq(org_u64))
            .get()
            .await?
            .into_iter()
            .map(|s| (s.id, s))
            .collect();
        let priorities_by_id: HashMap<u64, Priority> = Priority::query()
            .filter(Priority::organization_id.eq(org_u64))
            .get()
            .await?
            .into_iter()
            .map(|p| (p.id, p))
            .collect();
        let mapped_user_ids: Vec<u64> = mapping
            .users
            .values()
            .copied()
            .map(|u| u as u64)
            .chain(projects_by_id.values().filter_map(|p| p.lead_id))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let users_by_id: HashMap<u64, User> = if mapped_user_ids.is_empty() {
            HashMap::new()
        } else {
            User::query()
                .filter(User::id.is_in(&mapped_user_ids))
                .get()
                .await?
                .into_iter()
                .map(|u| (u.id, u))
                .collect()
        };

        #[derive(db::FromRow)]
        struct HistAuthorRow {
            id: i64,
            source_id: String,
        }
        let mut hist_author_cache: HashMap<String, i64> = db::query!(
            "SELECT id, source_id FROM sync_historical_authors WHERE connection_id = {id}"
        )
        .select_as::<HistAuthorRow>()
        .await?
        .into_iter()
        .map(|r| (r.source_id, r.id))
        .collect();

        let mut issue_map = existing_origins(id).await?;
        let preexisting_source_ids: BTreeSet<i64> = issue_map.keys().copied().collect();

        // Reserve issue numbers and evenly spaced LexoRanks per target project in one batch.
        let mut new_counts_by_project: BTreeMap<i64, i64> = BTreeMap::new();
        for item in &issues {
            if !issue_map.contains_key(&item.id) {
                let dst_pid = mapping.projects[&item.project_id];
                *new_counts_by_project.entry(dst_pid).or_insert(0) += 1;
            }
        }
        let mut next_number_by_project: HashMap<i64, i64> = HashMap::new();
        let mut ranks_by_project: HashMap<i64, VecDeque<String>> = HashMap::new();
        for (&dst_pid, &count) in &new_counts_by_project {
            if count <= 0 {
                continue;
            }
            let end_counter = db::query!(
                "UPDATE projects SET issue_counter = issue_counter + {count} WHERE id = {dst_pid} RETURNING issue_counter"
            )
            .scalar::<i64>()
            .await?
            .or_abort(404)?;
            next_number_by_project.insert(dst_pid, end_counter - count + 1);
            ranks_by_project.insert(dst_pid, allocate_project_ranks(dst_pid, count as usize).await?);
        }

        // Cache workflow creation statuses per (project_id, issue_type_id)
        let mut workflow_cache: HashMap<(u64, u64), (u64, BTreeSet<u64>)> = HashMap::new();
        let mut issue_project_map: HashMap<i64, u64> = HashMap::new();
        let mut newly_created: Vec<(i64, u64, u64, Option<i64>)> = Vec::new();
        let mut created_issue_ids: Vec<u64> = Vec::new();
        let mut created_count = 0usize;
        let mut skipped_count = 0usize;
        let mut comments_imported = 0usize;
        let mut links_imported = 0usize;
        let mut warnings: Vec<String> = Vec::new();
        let now = laravel::now();

        for item in &issues {
            let dst_pid = mapping.projects[&item.project_id];
            issue_project_map.insert(item.id, dst_pid as u64);

            if issue_map.contains_key(&item.id) {
                skipped_count += 1;
                continue;
            }

            let project = projects_by_id.get(&dst_pid).or_abort(422)?;
            let issue_type_id = mapping.trackers[&item.tracker.id] as u64;
            let mapped_status_id = mapping.statuses[&item.status.id] as u64;
            let priority_id = mapping.priorities[&item.priority.id] as u64;
            let priority = priorities_by_id.get(&priority_id).or_abort(422)?;

            let (initial, reachable) = if let Some(cached) = workflow_cache.get(&(project.id, issue_type_id)) {
                cached
            } else {
                let (init, reach) = WorkflowEngine::creation_statuses(project, issue_type_id, true).await?;
                let set: BTreeSet<u64> = reach.into_iter().collect();
                workflow_cache.entry((project.id, issue_type_id)).or_insert((init, set))
            };
            let initial_id = *initial;
            let can_transition = can_transition_by_project.get(&dst_pid).copied().unwrap_or(false);
            let status_id = if mapped_status_id == initial_id || (can_transition && reachable.contains(&mapped_status_id)) {
                mapped_status_id
            } else {
                if warnings.len() < 25 {
                    let fallback_name = statuses_by_id
                        .get(&initial_id)
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| format!("#{initial_id}"));
                    warnings.push(format!(
                        "Redmine #{}: status '{}' is not directly reachable on create; imported as '{}'.",
                        item.id, item.status.name, fallback_name
                    ));
                }
                initial_id
            };
            let status = statuses_by_id.get(&status_id).or_abort(422)?;

            let reporter_id = item
                .author
                .as_ref()
                .and_then(|a| mapping.users.get(&a.id).copied())
                .map(|uid| uid as u64)
                .filter(|uid| users_by_id.contains_key(uid))
                .unwrap_or(starter.id);

            let explicit_assignee_id = item
                .assigned_to
                .as_ref()
                .and_then(|u| mapping.users.get(&u.id).copied())
                .map(|uid| uid as u64);
            let assignee_id = explicit_assignee_id.or_else(|| {
                if project.default_assignee == DefaultAssignee::ProjectLead {
                    project.lead_id
                } else {
                    None
                }
            });
            let assignee_display = assignee_id.and_then(|aid| users_by_id.get(&aid).map(|u| u.name.clone()));

            let summary = truncate_chars(&item.subject, 500);
            let empty_attachments = HashMap::new();
            let description_json = item.description.as_deref().map(|raw| {
                markup::to_issue_doc(raw, mapping.text_formatting, &empty_attachments, &item.attachments)
            });
            let description_text = description_json
                .as_ref()
                .map(tiptap::extract_text)
                .filter(|s| !s.is_empty());
            let start_date = item.start_date.as_deref().and_then(|s| s.parse::<Date>().ok());
            let due_date = item.due_date.as_deref().and_then(|s| s.parse::<Date>().ok());
            let original_estimate_minutes = item.estimated_hours.map(|h| (h * 60.0).round()).and_then(|m| {
                if m >= 0.0 && m <= i32::MAX as f64 {
                    Some(m as i32)
                } else {
                    None
                }
            });

            let issue_number = {
                let slot = next_number_by_project.get_mut(&dst_pid).or_abort(500)?;
                let current = *slot;
                *slot += 1;
                current
            };
            let key = format!("{}-{issue_number}", project.key);
            let rank = ranks_by_project
                .get_mut(&dst_pid)
                .and_then(VecDeque::pop_front)
                .unwrap_or_else(|| lexorank::INITIAL_RANK.to_owned());
            let security_level_id = security_level_by_project.get(&dst_pid).copied().flatten();

            let created = create!(Issue {
                organization_id: org_u64,
                project_id: project.id,
                issue_type_id,
                status_id: status.id,
                priority_id: priority.id,
                key: &key,
                issue_number,
                summary: &summary,
                description_json,
                description_text,
                description_version: 1,
                assignee_id,
                team_id: None,
                reporter_id,
                parent_id: None,
                epic_id: None,
                sprint_id: None,
                rank: &rank,
                story_points: None,
                original_estimate_minutes,
                remaining_estimate_minutes: original_estimate_minutes,
                time_spent_minutes: 0,
                start_date,
                due_date,
                security_level_id,
            })
            .await?;

            let local_issue_id = created.id as i64;
            let reporter_i64 = reporter_id as i64;
            if let Some(aid) = assignee_id.filter(|&a| a != reporter_id) {
                let aid_i64 = aid as i64;
                db::query!(
                    "INSERT INTO issue_watchers (issue_id, user_id, created_at)
                     VALUES ({local_issue_id}, {reporter_i64}, {now}), ({local_issue_id}, {aid_i64}, {now})
                     ON CONFLICT (issue_id, user_id) DO NOTHING"
                )
                .statement()
                .await?;
            } else {
                db::query!(
                    "INSERT INTO issue_watchers (issue_id, user_id, created_at)
                     VALUES ({local_issue_id}, {reporter_i64}, {now})
                     ON CONFLICT (issue_id, user_id) DO NOTHING"
                )
                .statement()
                .await?;
            }

            let created_display = format!("{key} created");
            let status_val = json!(status.id);
            let status_name = &status.name;
            let priority_val = json!(priority.id);
            let priority_name = &priority.name;
            let assignee_val = assignee_id.map(|aid| json!(aid));
            db::query!(
                "INSERT INTO issue_activities (issue_id, actor_id, action, field_name, old_value, new_value, old_display, new_display, created_at)
                 VALUES
                   ({local_issue_id}, {reporter_i64}, 'created', NULL, NULL, NULL, NULL, {created_display}, {now}),
                   ({local_issue_id}, {reporter_i64}, 'created', 'status_id', NULL, {status_val}, NULL, {status_name}, {now}),
                   ({local_issue_id}, {reporter_i64}, 'created', 'priority_id', NULL, {priority_val}, NULL, {priority_name}, {now}),
                   ({local_issue_id}, {reporter_i64}, 'created', 'assignee_id', NULL, {assignee_val}, NULL, {assignee_display}, {now})"
            )
            .statement()
            .await?;

            let status_id_i64 = status.id as i64;
            db::query!(
                "INSERT INTO issue_status_histories (issue_id, from_status_id, to_status_id, entered_at)
                 VALUES ({local_issue_id}, NULL, {status_id_i64}, {now})"
            )
            .statement()
            .await?;

            let (author_source_id, author_display, author_user_id) = match &item.author {
                Some(a) => (a.id.to_string(), a.name.clone(), mapping.users.get(&a.id).copied()),
                None => ("0".to_owned(), "Redmine".to_owned(), None),
            };
            let hist_author_id = ensure_historical_author(
                org,
                id,
                &author_source_id,
                &author_display,
                author_user_id,
                &mut hist_author_cache,
            )
            .await?;
            let src_key = item.id.to_string();
            db::query!(
                "INSERT INTO sync_issue_origins(issue_id,connection_id,source_id,author_id)
                 VALUES({local_issue_id},{id},{src_key},{hist_author_id})
                 ON CONFLICT (connection_id, source_id) DO NOTHING"
            )
            .statement()
            .await?;
            db::query!(
                "INSERT INTO sync_redmine_issue_redirects(connection_id,source_id,issue_id)
                 VALUES({id},{src_key},{local_issue_id})
                 ON CONFLICT (connection_id, source_id) DO NOTHING"
            )
            .statement()
            .await?;

            issue_map.insert(item.id, created.id);
            created_issue_ids.push(created.id);
            newly_created.push((item.id, created.id, created.project_id, item.parent_id));
            created_count += 1;
        }

        // Second pass: wire parent_id for newly created issues when parent is in same Compasify project
        for (src_id, local_id, local_project_id, parent_src_id) in newly_created {
            let Some(parent_src) = parent_src_id else {
                continue;
            };
            if parent_src == src_id {
                continue;
            }
            if let Some(&parent_local_id) = issue_map.get(&parent_src)
                && issue_project_map.get(&parent_src).copied() == Some(local_project_id)
            {
                let lid = local_id as i64;
                let pid = parent_local_id as i64;
                let _ = db::query!("UPDATE issues SET parent_id = {pid} WHERE id = {lid} AND parent_id IS NULL")
                    .update()
                    .await;
            }
        }

        // Third pass: import public journals (deduplicated per issue) and relations
        let preexisting_journal_issue_ids: Vec<u64> = issues
            .iter()
            .filter(|item| !item.journals.is_empty() && preexisting_source_ids.contains(&item.id))
            .filter_map(|item| issue_map.get(&item.id).copied())
            .collect();
        let attachments_by_issue = load_attachments_by_issue(&preexisting_journal_issue_ids).await?;
        let empty_attachments = HashMap::new();
        for item in &issues {
            let Some(&local_issue_id) = issue_map.get(&item.id) else {
                continue;
            };
            if !item.journals.is_empty() {
                let mut existing_bodies: BTreeSet<String> = if preexisting_source_ids.contains(&item.id) {
                    Comment::query()
                        .filter(Comment::issue_id.eq(local_issue_id))
                        .get()
                        .await?
                        .into_iter()
                        .map(|c| c.body_text.trim().to_owned())
                        .collect()
                } else {
                    BTreeSet::new()
                };
                let issue_atts = attachments_by_issue.get(&local_issue_id).unwrap_or(&empty_attachments);

                for journal in &item.journals {
                    if journal.private_notes || journal.notes.trim().is_empty() {
                        continue;
                    }
                    let formatted = match &journal.author {
                        Some(a) if !mapping.users.contains_key(&a.id) => {
                            format!("[Redmine · {}]\n{}", a.name, journal.notes)
                        }
                        _ => journal.notes.clone(),
                    };
                    let doc = markup::to_issue_doc(&formatted, mapping.text_formatting, issue_atts, &item.attachments);
                    let extracted = tiptap::extract_text(&doc);
                    let body_text = if extracted.trim().is_empty() {
                        formatted.trim().to_owned()
                    } else {
                        extracted
                    };
                    let variants = markup::plain_text_variants(&formatted, issue_atts, &item.attachments);
                    if existing_bodies.contains(formatted.trim())
                        || existing_bodies.contains(body_text.trim())
                        || variants.iter().any(|v| existing_bodies.contains(v))
                    {
                        continue;
                    }
                    existing_bodies.insert(formatted.trim().to_owned());
                    existing_bodies.insert(body_text.trim().to_owned());
                    existing_bodies.extend(variants);
                    let author_id = journal
                        .author
                        .as_ref()
                        .and_then(|a| mapping.users.get(&a.id).copied())
                        .map(|uid| uid as u64)
                        .unwrap_or(starter.id);
                    create!(Comment {
                        issue_id: local_issue_id,
                        author_id,
                        body_json: doc,
                        body_text: &body_text,
                    })
                    .await?;
                    create!(IssueActivity {
                        issue_id: local_issue_id,
                        actor_id: Some(author_id),
                        action: ActivityAction::Commented,
                        field_name: Some("comment"),
                        new_display: Some(body_text.chars().take(180).collect::<String>()),
                        created_at: &now,
                    })
                    .await?;
                    comments_imported += 1;
                }
            }

            for rel in &item.relations {
                if let (Some(&src_local), Some(&dst_local)) =
                    (issue_map.get(&rel.issue_id), issue_map.get(&rel.issue_to_id))
                {
                    let link_type = map_relation_type(&rel.relation_type);
                    let inserted = insert_issue_link_if_missing(src_local, dst_local, link_type, starter.id).await?;
                    if inserted {
                        links_imported += 1;
                    }
                    if let Some(delay) = rel.delay.filter(|d| *d > 0)
                        && link_type == IssueLinkType::Precedes
                    {
                        let s_id = src_local as i64;
                        let d_id = dst_local as i64;
                        let _ = db::query!(
                            "UPDATE issue_links SET delay_days = {delay}
                             WHERE source_issue_id = {s_id} AND target_issue_id = {d_id}
                               AND link_type = 'precedes' AND delay_days = 0"
                        )
                        .update()
                        .await;
                    }
                }
            }
        }

        // Seed live bi-directional exchange configuration with the approved mapping.
        super::super::exchange::live::seed_config(id, org, &mapping.statuses, &mapping.projects).await?;

        let target_projects: Vec<Value> = projects_by_id
            .values()
            .map(|p| {
                json!({
                    "id": p.id,
                    "key": p.key,
                    "name": p.name,
                    "url": format!("/projects/{}/issues", p.id),
                })
            })
            .collect();
        let touched_project_ids: Vec<u64> = projects_by_id.values().map(|p| p.id).collect();

        Ok((
            json!({
                "created": created_count,
                "skipped": skipped_count,
                "comments_imported": comments_imported,
                "links_imported": links_imported,
                "warnings": warnings,
                "target_projects": target_projects,
            }),
            created_issue_ids,
            touched_project_ids,
        ))
    })
    .await?;

    if !created_issue_ids.is_empty()
        && let Err(error) = compasify_work_core::host::current()
            .recalculate_goal_rollups(&created_issue_ids, &touched_project_ids)
            .await
    {
        tracing::warn!(connection_id = id, %error, "Could not recalculate goals after Redmine import");
    }

    let _ = AuditLogger::record(
        org as u64,
        Some(starter.id),
        "sync",
        "redmine_import.completed",
        Some("SyncConnection"),
        Some(id as u64),
        format!(
            "Imported Redmine connection #{id}: {} created, {} skipped",
            result["created"], result["skipped"]
        ),
        json!({
            "created": result["created"],
            "skipped": result["skipped"],
            "comments_imported": result["comments_imported"],
            "links_imported": result["links_imported"],
        }),
        None,
    )
    .await;

    Ok(result)
}

#[derive(Default)]
struct ReformatStats {
    descriptions_updated: usize,
    descriptions_skipped_edited: usize,
    comments_updated: usize,
}

async fn load_attachments_by_issue(issue_ids: &[u64]) -> laravel::Result<HashMap<u64, HashMap<String, u64>>> {
    if issue_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let unique: Vec<u64> = issue_ids
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut rows = Attachment::query()
        .filter(Attachment::issue_id.is_in(&unique))
        .get()
        .await?;
    rows.retain(|a| a.deleted_at.is_none());
    rows.sort_by(|a, b| b.id.cmp(&a.id));
    let mut grouped: HashMap<u64, Vec<(u64, String)>> = HashMap::new();
    for att in rows {
        grouped.entry(att.issue_id).or_default().push((att.id, att.filename));
    }
    Ok(grouped
        .into_iter()
        .map(|(issue_id, entries)| (issue_id, markup::build_attachment_map(&entries)))
        .collect())
}

async fn reformat_imported_issues(
    staged_issues: &[StagedIssue],
    issue_map: &HashMap<i64, u64>,
    authorized_project_ids: &BTreeSet<i64>,
    format: TextFormatting,
    mapped_users: &BTreeMap<i64, i64>,
) -> laravel::Result<ReformatStats> {
    let mut stats = ReformatStats::default();
    if authorized_project_ids.is_empty() {
        return Ok(stats);
    }
    let local_ids: Vec<u64> = staged_issues
        .iter()
        .filter_map(|item| issue_map.get(&item.id).copied())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if local_ids.is_empty() {
        return Ok(stats);
    }

    let issues_by_id: HashMap<u64, Issue> = Issue::query()
        .filter(Issue::id.is_in(&local_ids))
        .get()
        .await?
        .into_iter()
        .filter(|i| i.deleted_at.is_none() && authorized_project_ids.contains(&(i.project_id as i64)))
        .map(|i| (i.id, i))
        .collect();
    if issues_by_id.is_empty() {
        return Ok(stats);
    }

    let eligible_ids: Vec<u64> = issues_by_id.keys().copied().collect();
    let attachments_by_issue = load_attachments_by_issue(&eligible_ids).await?;
    let empty_attachments = HashMap::new();

    let journal_issue_ids: Vec<u64> = staged_issues
        .iter()
        .filter(|item| item.journals.iter().any(|j| !j.private_notes && !j.notes.trim().is_empty()))
        .filter_map(|item| issue_map.get(&item.id).copied())
        .filter(|lid| issues_by_id.contains_key(lid))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut comments_by_issue: HashMap<u64, Vec<Comment>> = HashMap::new();
    if !journal_issue_ids.is_empty() {
        let mut loaded = Comment::query()
            .filter(Comment::issue_id.is_in(&journal_issue_ids))
            .get()
            .await?;
        loaded.sort_by_key(|c| c.id);
        for comment in loaded {
            comments_by_issue.entry(comment.issue_id).or_default().push(comment);
        }
    }

    for item in staged_issues {
        let Some(&local_id) = issue_map.get(&item.id) else {
            continue;
        };
        let Some(issue) = issues_by_id.get(&local_id) else {
            continue;
        };
        let issue_atts = attachments_by_issue.get(&local_id).unwrap_or(&empty_attachments);

        if let Some(raw_desc) = item.description.as_deref() {
            if issue.description_version != 1 {
                stats.descriptions_skipped_edited += 1;
            } else {
                let new_doc = markup::to_issue_doc(raw_desc, format, issue_atts, &item.attachments);
                let new_text = Some(tiptap::extract_text(&new_doc)).filter(|s| !s.is_empty());
                if issue.description_json.as_ref() != Some(&new_doc) || issue.description_text != new_text {
                    let iid = local_id as i64;
                    let affected = db::query!(
                        "UPDATE issues
                         SET description_json = {new_doc}, description_text = {new_text}
                         WHERE id = {iid} AND description_version = 1"
                    )
                    .update()
                    .await?;
                    if affected > 0 {
                        stats.descriptions_updated += 1;
                    } else {
                        stats.descriptions_skipped_edited += 1;
                    }
                }
            }
        }

        if let Some(issue_comments) = comments_by_issue.get(&local_id) {
            let mut used_comment_ids: BTreeSet<u64> = BTreeSet::new();
            for journal in &item.journals {
                if journal.private_notes || journal.notes.trim().is_empty() {
                    continue;
                }
                let prefixed = journal
                    .author
                    .as_ref()
                    .map(|a| format!("[Redmine · {}]\n{}", a.name, journal.notes));
                let author_unmapped = journal
                    .author
                    .as_ref()
                    .is_some_and(|a| !mapped_users.contains_key(&a.id));
                let mut candidates: Vec<&str> = Vec::with_capacity(2);
                if author_unmapped && let Some(ref p) = prefixed {
                    candidates.push(p.as_str());
                }
                candidates.push(journal.notes.as_str());
                if !author_unmapped && let Some(ref p) = prefixed {
                    candidates.push(p.as_str());
                }

                let mut matched: Option<(&Comment, &str)> = None;
                'outer: for candidate in candidates {
                    let variants = markup::plain_text_variants(candidate, issue_atts, &item.attachments);
                    for comment in issue_comments {
                        if comment.edited_at.is_some() || used_comment_ids.contains(&comment.id) {
                            continue;
                        }
                        if variants.contains(comment.body_text.trim()) {
                            matched = Some((comment, candidate));
                            break 'outer;
                        }
                    }
                }

                if let Some((comment, matched_raw)) = matched {
                    used_comment_ids.insert(comment.id);
                    let new_doc = markup::to_issue_doc(matched_raw, format, issue_atts, &item.attachments);
                    let extracted = tiptap::extract_text(&new_doc);
                    let new_text = if extracted.trim().is_empty() {
                        matched_raw.trim().to_owned()
                    } else {
                        extracted
                    };
                    if comment.body_json != new_doc || comment.body_text != new_text {
                        let cid = comment.id as i64;
                        let affected = db::query!(
                            "UPDATE comments
                             SET body_json = {new_doc}, body_text = {new_text}
                             WHERE id = {cid} AND edited_at IS NULL"
                        )
                        .update()
                        .await?;
                        if affected > 0 {
                            stats.comments_updated += 1;
                        }
                    }
                }
            }
        }
    }

    Ok(stats)
}

/// Re-renders stored descriptions and unmodified comments of already-imported
/// Redmine issues from the staged inventory using the chosen markup format and
/// any already-downloaded local attachments. Issues edited manually
/// (`description_version > 1`) and edited comments are never overwritten.
pub async fn import_reformat(
    actor: Actor,
    id: i64,
    project_ids: Vec<i64>,
    format: TextFormatting,
    users: BTreeMap<i64, i64>,
) -> laravel::Result<Value> {
    let Actor { user, org } = actor;
    let org_u64 = org as u64;
    let starter = User::find_or_fail(user as u64).await?;

    let stats = db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        let approved: BTreeSet<i64> = super::active_ids(id).await?.into_iter().collect();
        let requested: BTreeSet<i64> = project_ids.into_iter().collect();
        abort_unless(
            !requested.is_empty() && requested.iter().all(|pid| approved.contains(pid)),
            422,
        )?;
        let staged_issues: Vec<StagedIssue> = load_staged(&conn)
            .await?
            .into_iter()
            .filter(|item| requested.contains(&item.project_id))
            .collect();
        let issue_map = existing_origins(id).await?;
        let local_ids: Vec<u64> = staged_issues
            .iter()
            .filter_map(|item| issue_map.get(&item.id).copied())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let target_project_ids: BTreeSet<i64> = if local_ids.is_empty() {
            BTreeSet::new()
        } else {
            Issue::query()
                .filter(Issue::id.is_in(&local_ids))
                .get()
                .await?
                .into_iter()
                .filter(|i| i.deleted_at.is_none())
                .map(|i| i.project_id as i64)
                .collect()
        };
        for &dst_pid in &target_project_ids {
            let project = Project::find_or_fail(dst_pid as u64).await?;
            abort_unless(project.organization_id == org_u64, 404)?;
            starter.authorize(ProjectPolicy::browse, &project).await?;
            starter.authorize(ProjectPolicy::administer, &project).await?;
        }
        reformat_imported_issues(&staged_issues, &issue_map, &target_project_ids, format, &users).await
    })
    .await?;

    let _ = AuditLogger::record(
        org_u64,
        Some(starter.id),
        "sync",
        "redmine_import.reformatted",
        Some("SyncConnection"),
        Some(id as u64),
        format!(
            "Reformatted Redmine connection #{id} as {}: {} descriptions, {} comments updated ({} edited skipped)",
            format.as_str(),
            stats.descriptions_updated,
            stats.comments_updated,
            stats.descriptions_skipped_edited
        ),
        json!({
            "text_formatting": format.as_str(),
            "descriptions_updated": stats.descriptions_updated,
            "descriptions_skipped_edited": stats.descriptions_skipped_edited,
            "comments_updated": stats.comments_updated,
        }),
        None,
    )
    .await;

    Ok(json!({
        "text_formatting": format.as_str(),
        "descriptions_updated": stats.descriptions_updated,
        "descriptions_skipped_edited": stats.descriptions_skipped_edited,
        "comments_updated": stats.comments_updated,
    }))
}

/// Imports Redmine Wiki pages (into Native Docs), Time Entries (into Worklogs),
/// and binary Issue Attachments over the live REST API for an already-imported connection,
/// then links inline attachment references inside unmodified descriptions and comments.
/// All network calls execute strictly outside database transactions; re-runs are idempotent.
pub async fn import_extras(actor: Actor, id: i64, mapping: ImportMapping) -> laravel::Result<Value> {
    use crate::models::{PageAccess, PagePolicy, Worklog};
    use crate::services::docs;
    use compasify_core::services::file_storage::{UploadPolicy, store_validated_bytes};

    let Actor { user, org } = actor;
    let org_u64 = org as u64;
    let starter = User::find_or_fail(user as u64).await?;

    let (client, staged_issues, issue_map, existing_sized, existing_named) = db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        let approved: BTreeSet<i64> = super::active_ids(id).await?.into_iter().collect();
        abort_unless(
            !mapping.projects.is_empty() && mapping.projects.keys().all(|k| approved.contains(k)),
            422,
        )?;
        for &dst_pid in mapping.projects.values().collect::<BTreeSet<_>>() {
            let project = Project::find_or_fail(dst_pid as u64).await?;
            abort_unless(project.organization_id == org_u64, 404)?;
            starter.authorize(ProjectPolicy::browse, &project).await?;
            starter.authorize(ProjectPolicy::administer, &project).await?;
        }
        let client = super::live_client(actor, id).await?;
        let staged: Vec<StagedIssue> = load_staged(&conn)
            .await?
            .into_iter()
            .filter(|item| mapping.projects.contains_key(&item.project_id))
            .collect();
        let origins = existing_origins(id).await?;
        let local_ids: Vec<u64> = staged
            .iter()
            .filter_map(|item| origins.get(&item.id).copied())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut existing_sized: BTreeSet<(u64, String, i64)> = BTreeSet::new();
        let mut existing_named: BTreeSet<(u64, String)> = BTreeSet::new();
        if !local_ids.is_empty() {
            for att in Attachment::query().filter(Attachment::issue_id.is_in(&local_ids)).get().await? {
                if att.deleted_at.is_none() {
                    existing_sized.insert((att.issue_id, att.filename.clone(), att.size_bytes));
                    existing_named.insert((att.issue_id, att.filename));
                }
            }
        }
        Ok((client, staged, origins, existing_sized, existing_named))
    })
    .await?;

    // 1. Fetch wiki pages & time entries outside DB transactions
    let mut fetched_wikis: Vec<(i64, Vec<sync_redmine::WikiPageRow>)> = Vec::new();
    let mut fetched_time_entries: Vec<(i64, Vec<sync_redmine::TimeEntryRow>)> = Vec::new();
    for (&src_pid, &dst_pid) in &mapping.projects {
        if let Ok(pages) = client.wiki_pages(src_pid).await
            && !pages.is_empty()
        {
            fetched_wikis.push((dst_pid, pages));
        }
        if let Ok(entries) = client.time_entries(src_pid).await
            && !entries.is_empty()
        {
            fetched_time_entries.push((dst_pid, entries));
        }
    }

    // 2. Fetch binary attachments for imported issues outside DB transactions
    let mut downloaded_attachments: Vec<(u64, String, Vec<u8>)> = Vec::new();
    let mut attachments_failed = 0usize;
    for item in &staged_issues {
        let Some(&local_issue_id) = issue_map.get(&item.id) else {
            continue;
        };
        for att in &item.attachments {
            let already_stored = match att.filesize.and_then(|s| i64::try_from(s).ok()) {
                Some(size) => existing_sized.contains(&(local_issue_id, att.filename.clone(), size)),
                None => existing_named.contains(&(local_issue_id, att.filename.clone())),
            };
            if already_stored {
                continue;
            }
            let Some(url) = att.content_url.as_deref() else {
                continue;
            };
            match client.attachment(att.id as u64, url).await {
                Ok(bytes) if !bytes.is_empty() => {
                    downloaded_attachments.push((local_issue_id, att.filename.clone(), bytes));
                }
                Ok(_) => {}
                Err(_) => {
                    attachments_failed += 1;
                }
            }
        }
    }

    // 3. Materialize idempotently inside a transaction
    let mut wiki_pages_imported = 0usize;
    let mut time_entries_imported = 0usize;
    let mut attachments_imported = 0usize;

    let reformat_stats = db::transaction(async |_| {
        let mut projects_by_id: HashMap<i64, Project> = HashMap::new();
        for &dst_pid in mapping.projects.values() {
            if !projects_by_id.contains_key(&dst_pid) {
                let project = Project::find_or_fail(dst_pid as u64).await?;
                abort_unless(project.organization_id == org_u64, 404)?;
                starter.authorize(ProjectPolicy::browse, &project).await?;
                starter.authorize(ProjectPolicy::administer, &project).await?;
                projects_by_id.insert(dst_pid, project);
            }
        }

        // Wiki pages -> M8 Native Docs (parents before children)
        for (dst_pid, pages) in &fetched_wikis {
            let Some(project) = projects_by_id.get(dst_pid) else {
                continue;
            };
            if starter.authorize(PagePolicy::create_in_project, project).await.is_err() {
                continue;
            }
            let mut title_to_page_id: HashMap<String, u64> = HashMap::new();
            let mut remaining: Vec<&sync_redmine::WikiPageRow> = pages.iter().collect();
            for _pass in 0..=pages.len() {
                if remaining.is_empty() {
                    break;
                }
                let mut deferred = Vec::new();
                let mut progressed = false;
                for wp in remaining {
                    let parent_id = match &wp.parent_title {
                        Some(parent_title) => {
                            if let Some(&pid) = title_to_page_id.get(parent_title) {
                                Some(pid)
                            } else if pages.iter().any(|p| p.title == *parent_title) {
                                deferred.push(wp);
                                continue;
                            } else {
                                None
                            }
                        }
                        None => None,
                    };
                    let external_id = format!("{id}:{dst_pid}:{}", wp.title);
                    let existing_page = db::query!(
                        "SELECT id FROM pages
                         WHERE organization_id = {org} AND external_source = 'redmine' AND external_id = {external_id}
                         LIMIT 1"
                    )
                    .scalar::<i64>()
                    .await?;
                    let page_id = if let Some(pid) = existing_page {
                        pid as u64
                    } else {
                        let content_json = markup::to_page_doc(&wp.text, mapping.text_formatting);
                        let created = Box::pin(docs::create_page(
                            &starter,
                            docs::NewPage {
                                organization_id: org_u64,
                                project: Some(project),
                                parent_id,
                                title: docs::normalize_title(&wp.title),
                                icon_emoji: None,
                                cover_color: None,
                                access: PageAccess::Public,
                                content_json: Some(content_json),
                                external: Some(("redmine", external_id)),
                            },
                        ))
                        .await?;
                        wiki_pages_imported += 1;
                        created.id
                    };
                    title_to_page_id.insert(wp.title.clone(), page_id);
                    progressed = true;
                }
                remaining = deferred;
                if !progressed {
                    break;
                }
            }
        }

        // Time entries -> Worklogs
        for (_dst_pid, entries) in &fetched_time_entries {
            for entry in entries {
                let Some(src_issue_id) = entry.issue_id else {
                    continue;
                };
                let Some(&local_issue_id) = issue_map.get(&src_issue_id) else {
                    continue;
                };
                let marker = format!("[redmine:te:{}]", entry.id);
                let issue_i64 = local_issue_id as i64;
                let like_pattern = format!("%{marker}%");
                let exists = db::query!(
                    "SELECT EXISTS(
                        SELECT 1 FROM worklogs
                        WHERE issue_id = {issue_i64} AND description LIKE {like_pattern}
                    )"
                )
                .scalar::<bool>()
                .await?
                .unwrap_or(false);
                if exists {
                    continue;
                }
                let minutes = ((entry.hours * 60.0).round() as i32).max(1);
                let author_id = entry
                    .user_id
                    .and_then(|uid| mapping.users.get(&uid).copied())
                    .map(|uid| uid as u64)
                    .unwrap_or(starter.id);
                let mut desc_parts = Vec::new();
                if let Some(activity) = &entry.activity_name {
                    desc_parts.push(format!("[{activity}]"));
                }
                if let Some(comments) = &entry.comments {
                    desc_parts.push(comments.clone());
                }
                desc_parts.push(marker);
                let description = desc_parts.join(" ");
                let started_at = laravel::now().timestamp();
                create!(Worklog {
                    issue_id: local_issue_id,
                    author_id,
                    time_spent_minutes: minutes,
                    started_at,
                    description: Some(&description),
                })
                .await?;
                db::query!(
                    "UPDATE issues SET time_spent_minutes = time_spent_minutes + {minutes}
                     WHERE id = {issue_i64}"
                )
                .update()
                .await?;
                time_entries_imported += 1;
            }
        }

        // Attachments -> FileStorage + Attachment rows
        for (local_issue_id, filename, bytes) in &downloaded_attachments {
            let issue_i64 = *local_issue_id as i64;
            let size_i64 = bytes.len() as i64;
            let exists = db::query!(
                "SELECT EXISTS(
                    SELECT 1 FROM attachments
                    WHERE issue_id = {issue_i64} AND filename = {filename} AND size_bytes = {size_i64}
                      AND deleted_at IS NULL
                )"
            )
            .scalar::<bool>()
            .await?
            .unwrap_or(false);
            if exists {
                continue;
            }
            let dir = format!("attachments/org-{org_u64}/issue-{local_issue_id}");
            match store_validated_bytes(
                org_u64,
                &dir,
                None,
                filename,
                bytes,
                UploadPolicy::Attachment,
            )
            .await
            {
                Ok(Ok(stored)) => {
                    create!(Attachment {
                        issue_id: *local_issue_id,
                        uploader_id: starter.id,
                        filename: filename.as_str(),
                        storage_disk: stored.storage_disk.as_str(),
                        storage_path: stored.storage_path.as_str(),
                        mime_type: stored.mime_type.as_str(),
                        size_bytes: stored.size_bytes,
                    })
                    .await?;
                    attachments_imported += 1;
                }
                _ => {
                    attachments_failed += 1;
                }
            }
        }

        let authorized_project_ids: BTreeSet<i64> = projects_by_id.keys().copied().collect();
        reformat_imported_issues(
            &staged_issues,
            &issue_map,
            &authorized_project_ids,
            mapping.text_formatting,
            &mapping.users,
        )
        .await
    })
    .await?;

    Ok(json!({
        "wiki_pages_imported": wiki_pages_imported,
        "time_entries_imported": time_entries_imported,
        "attachments_imported": attachments_imported,
        "attachments_failed": attachments_failed,
        "descriptions_updated": reformat_stats.descriptions_updated,
        "descriptions_skipped_edited": reformat_stats.descriptions_skipped_edited,
        "comments_updated": reformat_stats.comments_updated,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_users() -> Vec<TargetUserOption> {
        vec![
            TargetUserOption {
                id: 1,
                name: "Trần Văn Mẫu".to_owned(),
                email: "mau.tv@example.com".to_owned(),
                username: Some("mau.tv".to_owned()),
            },
            TargetUserOption {
                id: 2,
                name: "Nguyen Van An".to_owned(),
                email: "an.nv@example.com".to_owned(),
                username: Some("ACME\\an.nv".to_owned()),
            },
            TargetUserOption {
                id: 3,
                name: "Le Minh".to_owned(),
                email: "minh.le@example.com".to_owned(),
                username: None,
            },
            TargetUserOption {
                id: 4,
                name: "Admin One".to_owned(),
                email: "admin@a.local".to_owned(),
                username: None,
            },
            TargetUserOption {
                id: 5,
                name: "Admin Two".to_owned(),
                email: "admin@b.local".to_owned(),
                username: None,
            },
        ]
    }

    #[test]
    fn suggest_user_matches_ldap_username_email_and_display_name_unambiguously() {
        let users = sample_users();
        let mut extras = HashMap::new();
        extras.insert(1, vec!["mau.tv".to_owned(), "MAU.TV".to_owned()]);
        extras.insert(3, vec!["le.minh.ldap".to_owned()]);

        // Tier 1: exact external_username (even with duplicate identity rows for same user)
        assert_eq!(suggest_user("mau.tv", &users, &extras), Some(1));
        assert_eq!(suggest_user("MAU.TV", &users, &extras), Some(1));
        assert_eq!(suggest_user("le.minh.ldap", &users, &extras), Some(3));

        // Tier 2: bare external_username strips DOMAIN\ prefix
        assert_eq!(suggest_user("an.nv", &users, &extras), Some(2));

        // Tier 3: exact full email
        assert_eq!(suggest_user("admin@b.local", &users, &extras), Some(5));

        // Tier 4: email local-part when no external_username matches
        assert_eq!(suggest_user("minh.le", &users, &extras), Some(3));
        // Ambiguous email local-part across two users returns None
        assert_eq!(suggest_user("admin", &users, &extras), None);

        // Tier 5: Unicode display name fallback
        assert_eq!(suggest_user("trần văn mẫu", &users, &extras), Some(1));
        assert_eq!(suggest_user("unknown.user", &users, &extras), None);
    }

    #[test]
    fn suggest_project_matches_unique_name_or_key() {
        let projects = vec![
            TargetOption {
                id: 10,
                name: "ACME Platform".to_owned(),
                key: Some("ACME".to_owned()),
                category: None,
            },
            TargetOption {
                id: 11,
                name: "Core".to_owned(),
                key: Some("CORE".to_owned()),
                category: None,
            },
        ];
        assert_eq!(suggest_project("ACME Platform", &projects), Some(10));
        assert_eq!(suggest_project("acme", &projects), Some(10));
        assert_eq!(suggest_project("Other", &projects), None);
    }
}
