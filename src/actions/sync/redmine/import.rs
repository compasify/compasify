//! Explicit, approval-bound import of staged Redmine inventory into Compasify projects.
//! Allows many-to-1 mappings for trackers, statuses, priorities, and users while
//! enforcing organization, project, and app-installation authorization on every target.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use laravel::model::{create, update};
use laravel::time::civil::Date;
use laravel::{abort_unless, db, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sync_redmine::staged::{StagedIssue, parse_staged_issue, summarize_inventory};

use super::{Actor, Connection, lock, vault};
use crate::actions::importer::{ensure_project_allows_issue_type, insert_issue_link_if_missing, parse_link_type};
use crate::actions::issues::create::{CreateIssueParams, create_imported_issue};
use crate::actions::projects::create::{CreateProjectParams, create_sync_project};
use crate::models::{
    ActivityAction, Comment, DefaultAssignee, Issue, IssueActivity, IssueLinkType, Organization, Project,
    ProjectPolicy, ProjectTemplate, Status, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::tiptap;
use crate::services::workflow_engine::WorkflowEngine;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ImportMapping {
    pub projects: BTreeMap<i64, i64>,
    pub trackers: BTreeMap<i64, i64>,
    pub statuses: BTreeMap<i64, i64>,
    pub priorities: BTreeMap<i64, i64>,
    #[serde(default)]
    pub users: BTreeMap<i64, i64>,
}

#[derive(db::FromRow, Serialize)]
struct TargetOption {
    id: i64,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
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
         WHERE i.connection_id={id} AND i.verified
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
    let rows = db::query!(
        "SELECT source_id,issue_id FROM sync_issue_origins WHERE connection_id={connection_id}"
    )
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
    let lower = source_name.trim().to_ascii_lowercase();
    if let Some(exact) = targets.iter().find(|t| t.name.to_ascii_lowercase() == lower) {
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
        && let Some(found) = targets.iter().find(|t| t.name.to_ascii_lowercase() == target_alias)
    {
        return Some(found.id);
    }
    targets.first().map(|t| t.id)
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
    super::super::apps::redmine_targets(actor, connection_id, &target_project_ids, persist_targets).await?;

    let mut project_models = HashMap::new();
    for pid in target_project_ids {
        let project = Project::find_or_fail(pid as u64).await?;
        abort_unless(project.organization_id == org as u64 && project.archived_at.is_none(), 422)?;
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
        let approved_ids: BTreeSet<i64> = super::ids(id).await?.into_iter().collect();
        let scoped_known: Vec<(i64, String)> = known_projects
            .into_iter()
            .filter(|(pid, _)| approved_ids.contains(pid))
            .collect();
        let catalog = summarize_inventory(&issues, &scoped_known);
        let origins = existing_origins(id).await?;
        let already_imported = issues.iter().filter(|i| origins.contains_key(&i.id)).count();

        let projects = db::query!(
            "SELECT id, name, key FROM projects WHERE organization_id={org} AND archived_at IS NULL ORDER BY name, id"
        )
        .select_as::<TargetOption>()
        .await?;
        let issue_types = db::query!(
            "SELECT id, name, NULL::text AS key FROM issue_types
             WHERE organization_id={org} AND NOT is_subtask AND hierarchy_level > 0
             ORDER BY (slug = 'task') DESC, id"
        )
        .select_as::<TargetOption>()
        .await?;
        let statuses = db::query!(
            "SELECT id, name, NULL::text AS key FROM statuses WHERE organization_id={org} ORDER BY id"
        )
        .select_as::<TargetOption>()
        .await?;
        let priorities = db::query!(
            "SELECT id, name, NULL::text AS key FROM priorities WHERE organization_id={org} ORDER BY is_default DESC, rank ASC, id"
        )
        .select_as::<TargetOption>()
        .await?;
        let users = db::query!(
            "SELECT u.id, u.name, NULL::text AS key FROM users u
             JOIN organization_members m ON m.user_id=u.id
             WHERE m.organization_id={org} AND u.suspended_at IS NULL AND u.auth_source<>'agent'
             ORDER BY u.name, u.id"
        )
        .select_as::<TargetOption>()
        .await?;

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

        Ok(json!({
            "connection_id": id,
            "source": {
                "projects": catalog.projects,
                "trackers": catalog.trackers,
                "statuses": catalog.statuses,
                "priorities": catalog.priorities,
                "users": catalog.users,
                "total_issues": catalog.total_issues,
                "detailed_issues": catalog.detailed_issues,
                "already_imported": already_imported,
            },
            "targets": {
                "projects": projects,
                "issue_types": issue_types,
                "statuses": statuses,
                "priorities": priorities,
                "users": users,
            },
            "suggested": {
                "trackers": suggested_trackers,
                "statuses": suggested_statuses,
                "priorities": suggested_priorities,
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

pub async fn import_preview(actor: Actor, id: i64, mapping: ImportMapping) -> laravel::Result<Value> {
    db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        let issues = load_staged(&conn).await?;
        let _ = validate_mapping(actor, id, &issues, &mapping, false).await?;
        let origins = existing_origins(id).await?;
        let known_issue_ids: BTreeSet<i64> = issues
            .iter()
            .map(|i| i.id)
            .chain(origins.keys().copied())
            .collect();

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
        }))
    })
    .await
}

async fn ensure_historical_author(
    org: i64,
    connection_id: i64,
    source_id: &str,
    display_name: &str,
    user_id: Option<i64>,
) -> laravel::Result<i64> {
    if let Some(existing) = db::query!(
        "SELECT id FROM sync_historical_authors WHERE connection_id={connection_id} AND source_id={source_id}"
    )
    .scalar::<i64>()
    .await?
    {
        return Ok(existing);
    }
    db::query!(
        "INSERT INTO sync_historical_authors(organization_id,connection_id,source_id,display_name,user_id)
         VALUES({org},{connection_id},{source_id},{display_name},{user_id})
         ON CONFLICT (connection_id, source_id) DO UPDATE SET display_name=EXCLUDED.display_name
         RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)
}

pub async fn import_apply(
    actor: Actor,
    id: i64,
    mapping: ImportMapping,
    expected_seal: &str,
) -> laravel::Result<Value> {
    let starter = User::find_or_fail(actor.user as u64).await?;
    let org = actor.org;

    let result = db::transaction(async |_| {
        let conn = lock(actor, id).await?;
        let issues = load_staged(&conn).await?;
        let mut projects_by_id = validate_mapping(actor, id, &issues, &mapping, true).await?;

        let actual_seal = compute_seal(actor, id, &mapping, &issues);
        abort_unless(actual_seal == expected_seal, 409)?;

        let mut projects_cache: HashMap<String, Project> = projects_by_id
            .values()
            .map(|p| (p.key.clone(), p.clone()))
            .collect();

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

        // Cache workflow creation statuses per (project_id, issue_type_id)
        let mut workflow_cache: HashMap<(u64, u64), (u64, BTreeSet<u64>)> = HashMap::new();
        let mut issue_map = existing_origins(id).await?;
        let mut issue_project_map: HashMap<i64, u64> = HashMap::new();
        let mut newly_created: Vec<(i64, u64, u64, Option<i64>)> = Vec::new();
        let mut created_count = 0usize;
        let mut skipped_count = 0usize;
        let mut comments_imported = 0usize;
        let mut links_imported = 0usize;
        let mut warnings: Vec<String> = Vec::new();

        for item in &issues {
            let dst_pid = mapping.projects[&item.project_id];
            issue_project_map.insert(item.id, dst_pid as u64);

            if issue_map.contains_key(&item.id) {
                skipped_count += 1;
                continue;
            }

            let project = projects_by_id.get(&dst_pid).cloned().or_abort(422)?;
            let issue_type_id = mapping.trackers[&item.tracker.id] as u64;
            let mapped_status_id = mapping.statuses[&item.status.id] as u64;
            let priority_id = mapping.priorities[&item.priority.id] as u64;

            let (initial, reachable) = if let Some(cached) = workflow_cache.get(&(project.id, issue_type_id)) {
                cached.clone()
            } else {
                let (init, reach) = WorkflowEngine::creation_statuses(&project, issue_type_id, true).await?;
                let set: BTreeSet<u64> = reach.into_iter().collect();
                workflow_cache.insert((project.id, issue_type_id), (init, set.clone()));
                (init, set)
            };

            let status_id = if mapped_status_id == initial || reachable.contains(&mapped_status_id) {
                Some(mapped_status_id)
            } else {
                if warnings.len() < 25 {
                    let fallback_name = Status::find(initial)
                        .await?
                        .map(|s| s.name)
                        .unwrap_or_else(|| format!("#{initial}"));
                    warnings.push(format!(
                        "Redmine #{}: status '{}' is not directly reachable on create; imported as '{}'.",
                        item.id, item.status.name, fallback_name
                    ));
                }
                None
            };

            let reporter = if let Some(author) = &item.author
                && let Some(&uid) = mapping.users.get(&author.id)
            {
                User::find(uid as u64).await?.unwrap_or_else(|| starter.clone())
            } else {
                starter.clone()
            };

            let assignee_id = item
                .assigned_to
                .as_ref()
                .and_then(|u| mapping.users.get(&u.id).copied())
                .map(|uid| uid as u64);

            let description_json = item.description.as_deref().map(tiptap::plain_text_to_doc);
            let start_date = item.start_date.as_deref().and_then(|s| s.parse::<Date>().ok());
            let due_date = item.due_date.as_deref().and_then(|s| s.parse::<Date>().ok());
            let original_estimate_minutes = item
                .estimated_hours
                .map(|h| (h * 60.0).round())
                .and_then(|m| if m >= 0.0 && m <= i32::MAX as f64 { Some(m as i32) } else { None });

            let created = create_imported_issue(
                CreateIssueParams {
                    project,
                    reporter: reporter.clone(),
                    issue_type_id,
                    status_id,
                    priority_id: Some(priority_id),
                    summary: item.subject.clone(),
                    description_json,
                    assignee_id,
                    team_id: None,
                    parent_id: None,
                    epic_id: None,
                    story_points: None,
                    original_estimate_minutes,
                    start_date,
                    due_date,
                    labels: Vec::new(),
                    component_ids: Vec::new(),
                    fix_version_ids: Vec::new(),
                    affects_version_ids: Vec::new(),
                    automation_depth: 1,
                },
                &starter,
            )
            .await?;

            let (author_source_id, author_display, author_user_id) = match &item.author {
                Some(a) => (
                    a.id.to_string(),
                    a.name.clone(),
                    mapping.users.get(&a.id).copied(),
                ),
                None => ("0".to_owned(), "Redmine".to_owned(), None),
            };
            let hist_author_id =
                ensure_historical_author(org, id, &author_source_id, &author_display, author_user_id).await?;
            let src_key = item.id.to_string();
            let local_issue_id = created.id as i64;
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
                && let Some(mut issue) = Issue::find(local_id).await?
                && issue.parent_id.is_none()
            {
                let _ = update!(issue {
                    parent_id: Some(parent_local_id),
                })
                .await;
            }
        }

        // Third pass: import public journals (deduplicated per issue) and relations
        for item in &issues {
            let Some(&local_issue_id) = issue_map.get(&item.id) else {
                continue;
            };
            if !item.journals.is_empty() {
                let existing_bodies: BTreeSet<String> = Comment::query()
                    .filter(Comment::issue_id.eq(local_issue_id))
                    .get()
                    .await?
                    .into_iter()
                    .map(|c| c.body_text)
                    .collect();

                for journal in &item.journals {
                    if journal.private_notes || journal.notes.is_empty() {
                        continue;
                    }
                    let formatted = match &journal.author {
                        Some(a) if !mapping.users.contains_key(&a.id) => {
                            format!("[Redmine · {}]\n{}", a.name, journal.notes)
                        }
                        _ => journal.notes.clone(),
                    };
                    if existing_bodies.contains(&formatted) {
                        continue;
                    }
                    let author_id = journal
                        .author
                        .as_ref()
                        .and_then(|a| mapping.users.get(&a.id).copied())
                        .map(|uid| uid as u64)
                        .unwrap_or(starter.id);
                    let doc = tiptap::plain_text_to_doc(&formatted);
                    create!(Comment {
                        issue_id: local_issue_id,
                        author_id,
                        body_json: doc,
                        body_text: &formatted,
                    })
                    .await?;
                    create!(IssueActivity {
                        issue_id: local_issue_id,
                        actor_id: Some(author_id),
                        action: ActivityAction::Commented,
                        field_name: Some("comment"),
                        new_display: Some(formatted.chars().take(180).collect::<String>()),
                        created_at: laravel::now(),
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
                    if insert_issue_link_if_missing(src_local, dst_local, link_type, starter.id).await? {
                        links_imported += 1;
                    }
                }
            }
        }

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

        Ok(json!({
            "created": created_count,
            "skipped": skipped_count,
            "comments_imported": comments_imported,
            "links_imported": links_imported,
            "warnings": warnings,
            "target_projects": target_projects,
        }))
    })
    .await?;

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
