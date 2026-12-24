//! Writes approved issues, then their comments, history and relations, in batches.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque, hash_map::Entry};

use laravel::model::create;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::{db, prelude::*};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sync_redmine::staged::{NamedId, StagedIssue, StagedJournal};

use super::history::{Sources, last_status_change};
use super::import::{
    allocate_project_ranks, authorize_mapping, ensure_historical_author, existing_origins, join_ids,
    load_attachments_by_issue, load_staged_ids, map_relation_type, truncate_chars,
};
use super::prepare::{ensure_component, ensure_version, field_value};
use super::runs::{Next, Run, starter};
use super::{lock, markup};
use crate::actions::importer::insert_issue_link_if_missing;
use crate::models::{
    Comment, DefaultAssignee, Issue, IssueLinkType, IssueSecurityLevel, Project, Status, StatusCategory, WorkflowStatus,
};
use crate::services::custom_fields::CustomFieldService;
use crate::services::tiptap;
use crate::services::workflow_engine::WorkflowEngine;
use crate::support::lexorank;

/// Comments that this app pushed to Redmine carry this marker and must not come back.
const OWN_COMMENT: &str = "<!-- compasify-sync:comment:";

pub(super) fn instant(raw: Option<&str>) -> Option<Timestamp> {
    raw?.parse().ok()
}

pub(super) fn author_key(author: Option<&NamedId>) -> (String, String) {
    author.map_or_else(
        || ("0".to_owned(), "Redmine".to_owned()),
        |person| (person.id.to_string(), person.name.clone()),
    )
}

fn placement(run: &Run, issue: &StagedIssue) -> Option<i64> {
    run.mapping.projects.get(&issue.project_id).copied()
}

/// Loads a batch and reports approved issues that are no longer stored.
async fn batch(run: &mut Run, conn: &super::Connection, end: usize, report: bool) -> laravel::Result<Vec<StagedIssue>> {
    let ids = &run.ids[run.position..end];
    let issues: Vec<StagedIssue> = load_staged_ids(conn, ids)
        .await?
        .into_iter()
        .filter(|issue| run.mapping.projects.contains_key(&issue.project_id))
        .collect();
    if report {
        let found: BTreeSet<i64> = issues.iter().map(|issue| issue.id).collect();
        let gone: Vec<i64> = ids.iter().copied().filter(|id| !found.contains(id)).collect();
        for id in gone {
            run.report.warn(0, "issues_unavailable", format!("#{id}"), "");
        }
    }
    Ok(issues)
}

async fn default_level(project: &Project) -> laravel::Result<Option<u64>> {
    let Some(scheme) = project.issue_security_scheme_id else {
        return Ok(None);
    };
    Ok(IssueSecurityLevel::first_where(
        IssueSecurityLevel::issue_security_scheme_id.eq(scheme) & IssueSecurityLevel::is_default.eq(true),
    )
    .await?
    .map(|level| level.id))
}

pub(super) async fn issues(run: &mut Run, end: usize) -> laravel::Result<Next> {
    db::transaction(async |_| {
        let conn = lock(run.actor, run.connection).await?;
        let targets = authorize_mapping(run.actor, run.connection, &run.mapping, false).await?;
        let staged = batch(run, &conn, end, true).await?;
        let origins = existing_origins(run.connection).await?;
        let mut fresh = Vec::new();
        for item in staged {
            let project = item.project_id;
            let label = format!("#{}", item.id);
            if origins.contains_key(&item.id) {
                run.report.add(project, "skipped", 1);
            } else if !(run.mapping.trackers.contains_key(&item.tracker.id)
                && run.mapping.statuses.contains_key(&item.status.id)
                && run.mapping.priorities.contains_key(&item.priority.id))
            {
                // The source introduced a new value after the mapping was approved.
                run.report.warn(project, "issues_unmapped", label, "");
            } else if item.is_private
                && placement(run, &item).is_none_or(|target| !run.memo.private_levels.contains_key(&target))
            {
                run.report.warn(project, "private_issues_skipped", label, "");
            } else {
                fresh.push(item);
            }
        }
        if !fresh.is_empty() {
            Box::pin(create_issues(run, &targets, &fresh)).await?;
        }
        run.position = end;
        if run.position >= run.ids.len() {
            run.enter("content");
        }
        run.save().await
    })
    .await?;
    Ok(Next::More)
}

async fn create_issues(run: &mut Run, targets: &HashMap<i64, Project>, fresh: &[StagedIssue]) -> laravel::Result<()> {
    let starter = starter(run.actor).await?;
    let org = run.actor.org;
    let connection = run.connection;
    let now = laravel::now().timestamp();
    let remaining = run.ids.len() - run.position;

    let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
    for item in fresh {
        *counts.entry(run.mapping.projects[&item.project_id]).or_default() += 1;
    }
    let mut numbers: HashMap<i64, i64> = HashMap::new();
    let mut ranks: HashMap<i64, VecDeque<String>> = HashMap::new();
    let mut levels: HashMap<i64, Option<u64>> = HashMap::new();
    for (&target, &count) in &counts {
        let added = count as i64;
        let last = db::query!(
            "UPDATE projects SET issue_counter=issue_counter+{added} WHERE id={target} RETURNING issue_counter"
        )
        .scalar::<i64>()
        .await?
        .or_abort(404)?;
        numbers.insert(target, last - added + 1);
        ranks.insert(target, allocate_project_ranks(target, count, remaining).await?);
        levels.insert(target, default_level(targets.get(&target).or_abort(422)?).await?);
    }

    let statuses: HashMap<u64, Status> = Status::query()
        .filter(Status::organization_id.eq(org as u64))
        .get()
        .await?
        .into_iter()
        .map(|status| (status.id, status))
        .collect();
    let priorities = local_names("priorities", org).await?;
    let members = local_names("users", org).await?;
    let mut workflows: HashMap<(u64, u64), (u64, HashSet<u64>)> = HashMap::new();
    let mut authors = HashMap::new();

    for item in fresh {
        let source_project = item.project_id;
        let target = run.mapping.projects[&source_project];
        let project = targets.get(&target).or_abort(422)?;
        let issue_type_id = run.mapping.trackers[&item.tracker.id] as u64;
        let priority_id = run.mapping.priorities[&item.priority.id];
        let wanted = run.mapping.statuses[&item.status.id] as u64;

        let key = (project.id, issue_type_id);
        if let Entry::Vacant(slot) = workflows.entry(key) {
            let (initial, _) = WorkflowEngine::creation_statuses(project, issue_type_id, true).await?;
            let workflow = WorkflowEngine::resolve_workflow(project, issue_type_id)
                .await?
                .or_abort(422)?;
            let members: HashSet<u64> = WorkflowStatus::query()
                .filter(WorkflowStatus::workflow_id.eq(workflow.id))
                .get()
                .await?
                .into_iter()
                .map(|node| node.status_id)
                .collect();
            slot.insert((initial, members));
        }
        let (initial, allowed) = &workflows[&key];
        let status_id = if allowed.contains(&wanted) || wanted == *initial {
            wanted
        } else {
            let used = statuses.get(initial).map_or_else(String::new, |s| s.name.clone());
            run.report.warn(
                source_project,
                "status_fallbacks",
                format!("#{}", item.id),
                format!("{} -> {used}", item.status.name),
            );
            *initial
        };
        let status = statuses.get(&status_id).or_abort(422)?;

        let user_of = |person: Option<&NamedId>| {
            person
                .and_then(|p| run.mapping.users.get(&p.id).copied())
                .filter(|id| members.contains_key(id))
                .map(|id| id as u64)
        };
        let reporter_id = user_of(item.author.as_ref()).unwrap_or(starter.id);
        let assignee_id = user_of(item.assigned_to.as_ref()).or_else(|| {
            (project.default_assignee == DefaultAssignee::ProjectLead && !item.is_private)
                .then_some(project.lead_id)
                .flatten()
        });
        let assignee_name = assignee_id.and_then(|id| members.get(&(id as i64)).cloned());

        let created_at = instant(item.created_on.as_deref())
            .or_else(|| instant(item.updated_on.as_deref()))
            .unwrap_or(now);
        let updated_at = instant(item.updated_on.as_deref()).unwrap_or(created_at);
        let status_since = instant(last_status_change(item));
        let resolved_at = (status.category == StatusCategory::Done).then(|| {
            instant(item.closed_on.as_deref())
                .or(status_since)
                .unwrap_or(updated_at)
        });
        let entered_at = resolved_at.or(status_since).unwrap_or(created_at);

        let summary = truncate_chars(&item.subject, 500);
        let no_files = HashMap::new();
        let description_json = item
            .description
            .as_deref()
            .map(|raw| markup::to_issue_doc(raw, run.mapping.text_formatting, &no_files, &item.attachments));
        let description_text = description_json
            .as_ref()
            .map(tiptap::extract_text)
            .filter(|s| !s.is_empty());
        let estimate = item
            .estimated_hours
            .map(|hours| (hours * 60.0).round())
            .filter(|minutes| *minutes >= 0.0 && *minutes <= f64::from(i32::MAX))
            .map(|minutes| minutes as i32);

        let slot = numbers.get_mut(&target).or_abort(500)?;
        let issue_number = *slot;
        *slot += 1;
        let issue_key = format!("{}-{issue_number}", project.key);
        let rank = ranks
            .get_mut(&target)
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| lexorank::INITIAL_RANK.to_owned());
        let security_level_id = if item.is_private {
            Some(run.memo.private_levels.get(&target).copied().or_abort(409)? as u64)
        } else {
            levels.get(&target).copied().flatten()
        };

        let created = create!(Issue {
            organization_id: org as u64,
            project_id: project.id,
            issue_type_id,
            status_id: status.id,
            priority_id: priority_id as u64,
            key: &issue_key,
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
            original_estimate_minutes: estimate,
            remaining_estimate_minutes: estimate,
            time_spent_minutes: 0,
            start_date: item.start_date.as_deref().and_then(|s| s.parse::<Date>().ok()),
            due_date: item.due_date.as_deref().and_then(|s| s.parse::<Date>().ok()),
            security_level_id,
        })
        .await?;
        let local = created.id as i64;
        let reporter = reporter_id as i64;

        for watcher in BTreeSet::from([Some(reporter_id), assignee_id]).into_iter().flatten() {
            let watcher = watcher as i64;
            db::query!(
                "INSERT INTO issue_watchers (issue_id,user_id,created_at) VALUES ({local},{watcher},{created_at})
                 ON CONFLICT (issue_id,user_id) DO NOTHING"
            )
            .statement()
            .await?;
        }

        let created_display = format!("{issue_key} created");
        let status_value = json!(status.id);
        let status_name = &status.name;
        let priority_value = json!(priority_id);
        let priority_name = priorities.get(&priority_id).cloned();
        let assignee_value = assignee_id.map(|id| json!(id));
        db::query!(
            "INSERT INTO issue_activities (issue_id, actor_id, action, field_name, old_value, new_value, old_display, new_display, created_at)
             VALUES
               ({local}, {reporter}, 'created', NULL, NULL, NULL, NULL, {created_display}, {created_at}),
               ({local}, {reporter}, 'created', 'status_id', NULL, {status_value}, NULL, {status_name}, {created_at}),
               ({local}, {reporter}, 'created', 'priority_id', NULL, {priority_value}, NULL, {priority_name}, {created_at}),
               ({local}, {reporter}, 'created', 'assignee_id', NULL, {assignee_value}, NULL, {assignee_name}, {created_at})"
        )
        .statement()
        .await?;
        let local_status = status.id as i64;
        db::query!(
            "INSERT INTO issue_status_histories (issue_id, from_status_id, to_status_id, entered_at)
             VALUES ({local}, NULL, {local_status}, {entered_at})"
        )
        .statement()
        .await?;

        let (author_source, author_name) = author_key(item.author.as_ref());
        let author = ensure_historical_author(
            org,
            connection,
            &author_source,
            &author_name,
            item.author.as_ref().and_then(|a| run.mapping.users.get(&a.id).copied()),
            &mut authors,
        )
        .await?;
        let source_key = item.id.to_string();
        db::query!(
            "INSERT INTO sync_issue_origins(issue_id,connection_id,source_id,author_id)
             VALUES({local},{connection},{source_key},{author})"
        )
        .statement()
        .await?;
        db::query!(
            "INSERT INTO sync_redmine_issue_redirects(connection_id,source_id,issue_id)
             VALUES({connection},{source_key},{local}) ON CONFLICT (connection_id, source_id) DO NOTHING"
        )
        .statement()
        .await?;

        planning(run, item, target, local).await?;

        // Last write to the row: the model and the field service stamp the current time.
        let done = item.done_ratio.filter(|ratio| (1..=100).contains(ratio));
        db::query!(
            "UPDATE issues SET created_at={created_at},updated_at={updated_at},resolved_at={resolved_at}::timestamptz,
               percent_complete_mode=CASE WHEN {done}::integer IS NULL THEN percent_complete_mode ELSE 'manual' END,
               manual_percent_complete=COALESCE({done}::integer,manual_percent_complete)
             WHERE id={local}"
        )
        .update()
        .await?;

        run.report.add(source_project, "created", 1);
        run.report.add(
            source_project,
            "private_issues_restricted",
            usize::from(item.is_private),
        );
        run.report
            .add(source_project, "issues_without_details", usize::from(!item.has_detail));
    }
    Ok(())
}

/// Sets the version, category and custom fields. What the issue already has is kept.
async fn planning(run: &mut Run, item: &StagedIssue, target: i64, local: i64) -> laravel::Result<()> {
    let source_project = item.project_id;
    if let Some(version) = &item.fixed_version {
        let details = run.memo.versions.get(&version.id);
        let id = ensure_version(target, &version.name, details, &mut run.report, source_project).await?;
        db::query!(
            "INSERT INTO issue_fix_versions(issue_id,version_id) SELECT {local},{id}
             WHERE NOT EXISTS (SELECT 1 FROM issue_fix_versions WHERE issue_id={local})"
        )
        .statement()
        .await?;
    }
    if let Some(category) = &item.category {
        let id = ensure_component(target, &category.name, &mut run.report, source_project).await?;
        db::query!(
            "INSERT INTO issue_components(issue_id,component_id) SELECT {local},{id}
             WHERE NOT EXISTS (SELECT 1 FROM issue_components WHERE issue_id={local})"
        )
        .statement()
        .await?;
    }

    let mut values = HashMap::new();
    for source in &item.custom_fields {
        // Fields without a target were already reported during setup.
        let Some(field) = run.memo.fields.get(&source.id) else {
            continue;
        };
        let Some(value) = field_value(field, &source.values, &item.attachments) else {
            run.report.warn(
                source_project,
                "custom_values_skipped",
                format!("#{}", item.id),
                source.name.clone(),
            );
            continue;
        };
        let field_id = field.id;
        let filled = db::query!(
            "SELECT count(*) FROM issue_custom_field_values WHERE issue_id={local} AND custom_field_id={field_id}"
        )
        .scalar::<i64>()
        .await?;
        if filled.unwrap_or_default() == 0 {
            values.insert(field_id as u64, value);
        }
    }
    run.report.add(source_project, "custom_values_imported", values.len());
    let current = db::query!("SELECT custom_fields FROM issues WHERE id={local}")
        .scalar::<Value>()
        .await?
        .unwrap_or_else(|| json!({}));
    CustomFieldService::sync_values_in_tx(local as u64, &current, &values).await?;
    Ok(())
}

async fn local_names(kind: &str, org: i64) -> laravel::Result<BTreeMap<i64, String>> {
    #[derive(db::FromRow)]
    struct Named {
        id: i64,
        name: String,
    }
    let query = match kind {
        "users" => db::query!(
            "SELECT u.id,u.name FROM users u JOIN organization_members m ON m.user_id=u.id WHERE m.organization_id={org}"
        ),
        "statuses" => db::query!("SELECT id,name FROM statuses WHERE organization_id={org}"),
        "priorities" => db::query!("SELECT id,name FROM priorities WHERE organization_id={org}"),
        _ => db::query!("SELECT id,name FROM issue_types WHERE organization_id={org}"),
    };
    Ok(query
        .select_as::<Named>()
        .await?
        .into_iter()
        .map(|row| (row.id, row.name))
        .collect())
}

pub(super) async fn content(run: &mut Run, end: usize) -> laravel::Result<Next> {
    db::transaction(async |_| {
        let conn = lock(run.actor, run.connection).await?;
        let targets = authorize_mapping(run.actor, run.connection, &run.mapping, false).await?;
        let staged = batch(run, &conn, end, false).await?;
        let origins = existing_origins(run.connection).await?;
        for item in &staged {
            if let Some(&local) = origins.get(&item.id) {
                restrict_existing(run, item, local as i64, &targets).await?;
                attach_parent(run, item, local as i64, &origins).await?;
                complete_older_import(run, item, local as i64).await?;
            }
        }
        Box::pin(journals(run, &staged, &origins)).await?;
        relations(run, &staged, &origins).await?;
        run.position = end;
        if run.position >= run.ids.len() {
            run.enter("finish");
        }
        run.save().await
    })
    .await?;
    Ok(Next::More)
}

/// Protects private issues that were imported before they were recognised as private.
async fn restrict_existing(
    run: &mut Run,
    item: &StagedIssue,
    local: i64,
    targets: &HashMap<i64, Project>,
) -> laravel::Result<()> {
    if !item.is_private || local > run.memo.first_issue_id {
        return Ok(());
    }
    let project = db::query!("SELECT project_id FROM issues WHERE id={local}")
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
    let (Some(level), Some(target)) = (run.memo.private_levels.get(&project).copied(), targets.get(&project)) else {
        run.report
            .warn(item.project_id, "private_issues_exposed", format!("#{}", item.id), "");
        return Ok(());
    };
    let open = default_level(target).await?.map(|id| id as i64);
    let changed = db::query!(
        "UPDATE issues SET security_level_id={level} WHERE id={local}
         AND (security_level_id IS NULL OR security_level_id={open}::bigint)"
    )
    .update()
    .await?;
    run.report
        .add(item.project_id, "private_issues_restricted", changed as usize);
    Ok(())
}

/// Imports used to stamp the day of the import and leave planning data out. An issue that
/// looks younger than its source comes from one of them; later local changes are kept.
async fn complete_older_import(run: &mut Run, item: &StagedIssue, local: i64) -> laravel::Result<()> {
    let Some(created_at) = instant(item.created_on.as_deref()) else {
        return Ok(());
    };
    if local > run.memo.first_issue_id {
        return Ok(());
    }
    let Some(untouched) = db::query!(
        "SELECT updated_at <= created_at + interval '10 minutes' FROM issues
         WHERE id={local} AND created_at > {created_at}"
    )
    .scalar::<bool>()
    .await?
    else {
        return Ok(());
    };
    let target = db::query!("SELECT project_id FROM issues WHERE id={local}")
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
    planning(run, item, target, local).await?;

    let updated_at = instant(item.updated_on.as_deref()).unwrap_or(created_at);
    let status_since = instant(last_status_change(item));
    let closed_at = instant(item.closed_on.as_deref())
        .or(status_since)
        .unwrap_or(updated_at);
    let entered_at = instant(item.closed_on.as_deref())
        .or(status_since)
        .unwrap_or(created_at);
    db::query!(
        "UPDATE issue_status_histories h SET entered_at={entered_at} FROM issues i
         WHERE i.id={local} AND h.issue_id=i.id AND h.from_status_id IS NULL
           AND h.entered_at <= i.created_at + interval '10 minutes'"
    )
    .update()
    .await?;
    db::query!(
        "UPDATE issue_activities SET created_at={created_at}
         WHERE issue_id={local} AND action='created' AND created_at > {created_at}"
    )
    .update()
    .await?;
    let done = item.done_ratio.filter(|ratio| (1..=100).contains(ratio));
    db::query!(
        "UPDATE issues i SET created_at={created_at},
           updated_at=CASE WHEN {untouched} THEN {updated_at} ELSE i.updated_at END,
           resolved_at=CASE WHEN s.category::text='done'
               AND (i.resolved_at IS NULL OR i.resolved_at <= i.created_at + interval '10 minutes')
             THEN {closed_at} ELSE i.resolved_at END,
           manual_percent_complete=CASE WHEN i.percent_complete_mode::text='manual' THEN i.manual_percent_complete
             ELSE COALESCE({done}::integer,i.manual_percent_complete) END,
           percent_complete_mode=CASE WHEN {done}::integer IS NULL THEN i.percent_complete_mode ELSE 'manual' END
         FROM statuses s WHERE i.id={local} AND s.id=i.status_id"
    )
    .update()
    .await?;
    run.report.add(item.project_id, "older_issues_completed", 1);
    Ok(())
}

/// Only issues created by this run get a parent, so later local changes are kept.
async fn attach_parent(run: &Run, item: &StagedIssue, local: i64, origins: &HashMap<i64, u64>) -> laravel::Result<()> {
    if local <= run.memo.first_issue_id {
        return Ok(());
    }
    let Some(parent) = item.parent_id.and_then(|id| origins.get(&id)).map(|id| *id as i64) else {
        return Ok(());
    };
    db::query!(
        "UPDATE issues c SET parent_id=p.id FROM issues p WHERE c.id={local} AND p.id={parent} AND p.id<>c.id
         AND p.project_id=c.project_id AND p.deleted_at IS NULL AND c.parent_id IS NULL"
    )
    .update()
    .await?;
    Ok(())
}

#[derive(db::FromRow)]
struct ContentRow {
    id: i64,
    issue_id: Option<i64>,
}

pub(super) enum Claim {
    /// Imported earlier, also when the local copy was deleted afterwards.
    Known,
    Free,
}

/// Looks a source record up by its own id. A record left behind by a purged issue is
/// removed so that the content can be imported again.
pub(super) async fn claim(connection: i64, kind: &str, source: i64, issue: i64) -> laravel::Result<Claim> {
    let row = db::query!(
        "SELECT id,issue_id FROM sync_graph_content
         WHERE connection_id={connection} AND kind={kind} AND source_id={source}"
    )
    .select_one_as::<ContentRow>()
    .await?;
    match row {
        Some(row) if row.issue_id == Some(issue) => Ok(Claim::Known),
        Some(row) => {
            let id = row.id;
            db::query!("DELETE FROM sync_graph_content WHERE id={id}")
                .delete()
                .await?;
            Ok(Claim::Free)
        }
        None => Ok(Claim::Free),
    }
}

pub(super) struct Content<'a> {
    pub connection: i64,
    pub kind: &'a str,
    pub source: i64,
    pub author: i64,
    pub created_at: Timestamp,
    pub issue: i64,
    pub checked: &'a str,
}

/// Remembers which source record a local row came from.
pub(super) async fn remember(content: &Content<'_>) -> laravel::Result<i64> {
    let checksum = hex::encode(Sha256::digest(content.checked.as_bytes()));
    let (connection, kind, source) = (content.connection, content.kind, content.source);
    let (author, created, issue) = (content.author, content.created_at, content.issue);
    db::query!(
        "INSERT INTO sync_graph_content(connection_id,kind,source_id,author_id,created_on,source_checksum,issue_id)
         VALUES({connection},{kind},{source},{author},{created},{checksum},{issue}) RETURNING id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)
}

/// Comments without a recorded source, left by imports that did not keep one.
async fn unclaimed_comments(issue: i64) -> laravel::Result<Vec<(i64, String)>> {
    #[derive(db::FromRow)]
    struct Text {
        id: i64,
        body_text: String,
    }
    Ok(db::query!(
        "SELECT c.id,c.body_text FROM comments c WHERE c.issue_id={issue}
         AND NOT EXISTS (SELECT 1 FROM sync_graph_content s WHERE s.comment_id=c.id) ORDER BY c.id"
    )
    .select_as::<Text>()
    .await?
    .into_iter()
    .map(|row| (row.id, row.body_text.trim().to_owned()))
    .collect())
}

async fn journals(run: &mut Run, staged: &[StagedIssue], origins: &HashMap<i64, u64>) -> laravel::Result<()> {
    let starter = starter(run.actor).await?;
    let org = run.actor.org;
    let connection = run.connection;
    let mut targets = BTreeMap::new();
    for (kind, table) in [
        ("status", "statuses"),
        ("tracker", "issue_types"),
        ("priority", "priorities"),
        ("user", "users"),
    ] {
        targets.insert(kind.to_owned(), local_names(table, org).await?);
    }
    let local_ids: Vec<u64> = staged
        .iter()
        .filter_map(|item| origins.get(&item.id).copied())
        .collect();
    let files_by_issue = load_attachments_by_issue(&local_ids).await?;
    let no_files = HashMap::new();
    let mut authors = HashMap::new();
    let now = laravel::now().timestamp();

    for item in staged {
        let Some(&local_id) = origins.get(&item.id) else {
            continue;
        };
        let issue = local_id as i64;
        let files = files_by_issue.get(&local_id).unwrap_or(&no_files);
        let mut unclaimed = if issue <= run.memo.first_issue_id {
            unclaimed_comments(issue).await?
        } else {
            Vec::new()
        };
        for journal in &item.journals {
            if journal.private_notes {
                run.report.add(item.project_id, "private_notes_skipped", 1);
                continue;
            }
            if matches!(claim(connection, "journal", journal.id, issue).await?, Claim::Known) {
                continue;
            }
            let created_at = instant(journal.created_on.as_deref())
                .or_else(|| instant(item.created_on.as_deref()))
                .unwrap_or(now);
            let (source_author, name) = author_key(journal.author.as_ref());
            let mapped = journal
                .author
                .as_ref()
                .and_then(|person| run.mapping.users.get(&person.id).copied());
            let author = ensure_historical_author(org, connection, &source_author, &name, mapped, &mut authors).await?;
            let content = remember(&Content {
                connection,
                kind: "journal",
                source: journal.id,
                author,
                created_at,
                issue,
                checked: &journal.notes,
            })
            .await?;
            let actor = mapped.unwrap_or(starter.id as i64);

            if !journal.notes.trim().is_empty() && !journal.notes.contains(OWN_COMMENT) {
                let formatted = match &journal.author {
                    Some(person) if mapped.is_none() => format!("[Redmine · {}]\n{}", person.name, journal.notes),
                    _ => journal.notes.clone(),
                };
                let doc = markup::to_issue_doc(&formatted, run.mapping.text_formatting, files, &item.attachments);
                let extracted = tiptap::extract_text(&doc);
                let body = if extracted.trim().is_empty() {
                    formatted.trim().to_owned()
                } else {
                    extracted
                };
                let same = |text: &str| {
                    text == body.trim()
                        || text == formatted.trim()
                        || markup::plain_text_variants(&formatted, files, &item.attachments).contains(text)
                };
                let comment = if let Some(at) = unclaimed.iter().position(|(_, text)| same(text)) {
                    let known = unclaimed.remove(at).0;
                    db::query!(
                        "UPDATE issue_activities a SET created_at={created_at} FROM comments c
                         WHERE c.id={known} AND a.issue_id=c.issue_id AND a.action='commented'
                           AND a.sync_content_id IS NULL AND a.new_display=left(c.body_text,180)
                           AND a.created_at BETWEEN c.created_at - interval '1 minute'
                             AND c.created_at + interval '1 minute' AND a.created_at > {created_at}"
                    )
                    .update()
                    .await?;
                    db::query!(
                        "UPDATE comments SET created_at={created_at},
                           updated_at=CASE WHEN edited_at IS NULL THEN {created_at} ELSE updated_at END
                         WHERE id={known} AND created_at > {created_at}"
                    )
                    .update()
                    .await?;
                    known
                } else {
                    let comment = add_comment(run, journal, issue, actor, created_at, content, doc, &body).await?;
                    run.report.add(item.project_id, "comments_imported", 1);
                    comment
                };
                db::query!("UPDATE sync_graph_content SET comment_id={comment} WHERE id={content}")
                    .update()
                    .await?;
            }

            for detail in &journal.details {
                let sources = Sources {
                    mapping: &run.mapping,
                    names: &run.memo.names,
                    targets: &targets,
                    issues: origins,
                };
                let Some(change) = sources.change(detail) else {
                    run.report.add(item.project_id, "hidden_changes_skipped", 1);
                    continue;
                };
                let (field, old_value, new_value) = (change.field, change.old_value, change.new_value);
                let (old_display, new_display) = (change.old_display, change.new_display);
                db::query!(
                    "INSERT INTO issue_activities (issue_id,actor_id,action,field_name,old_value,new_value,
                       old_display,new_display,created_at,sync_content_id)
                     VALUES ({issue},{actor},'updated',{field},{old_value},{new_value},
                       {old_display},{new_display},{created_at},{content})"
                )
                .statement()
                .await?;
                run.report.add(item.project_id, "changes_imported", 1);
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn add_comment(
    run: &Run,
    journal: &StagedJournal,
    issue: i64,
    actor: i64,
    created_at: Timestamp,
    content: i64,
    doc: Value,
    body: &str,
) -> laravel::Result<i64> {
    let comment = create!(Comment {
        issue_id: issue as u64,
        author_id: actor as u64,
        body_json: doc,
        body_text: body,
    })
    .await?
    .id as i64;
    db::query!("UPDATE comments SET created_at={created_at},updated_at={created_at} WHERE id={comment}")
        .update()
        .await?;
    let preview: String = body.chars().take(180).collect();
    db::query!(
        "INSERT INTO issue_activities (issue_id,actor_id,action,field_name,new_display,created_at,sync_content_id)
         VALUES ({issue},{actor},'commented','comment',{preview},{created_at},{content})"
    )
    .statement()
    .await?;
    // A running two-way exchange must not send this comment back to Redmine.
    let connection = run.connection;
    let journal_id = journal.id;
    db::query!(
        "UPDATE sync_live_exchange_baselines SET synced_comment_ids=synced_comment_ids||to_jsonb({comment}::bigint),
           last_journal_id=GREATEST(last_journal_id,{journal_id})
         WHERE connection_id={connection} AND issue_id={issue}"
    )
    .update()
    .await?;
    Ok(comment)
}

async fn relations(run: &mut Run, staged: &[StagedIssue], origins: &HashMap<i64, u64>) -> laravel::Result<()> {
    let creator = run.actor.user as u64;
    for item in staged {
        for relation in &item.relations {
            let (Some(&source), Some(&target)) = (origins.get(&relation.issue_id), origins.get(&relation.issue_to_id))
            else {
                continue;
            };
            let kind = map_relation_type(&relation.relation_type);
            if insert_issue_link_if_missing(source, target, kind, creator).await? {
                run.report.add(item.project_id, "links_imported", 1);
            }
            if let Some(delay) = relation.delay.filter(|days| *days > 0)
                && kind == IssueLinkType::Precedes
            {
                let (source, target) = (source as i64, target as i64);
                db::query!(
                    "UPDATE issue_links SET delay_days={delay} WHERE source_issue_id={source}
                     AND target_issue_id={target} AND link_type='precedes' AND delay_days=0"
                )
                .update()
                .await?;
            }
        }
    }
    Ok(())
}

pub(super) async fn finish(run: &mut Run) -> laravel::Result<Next> {
    let connection = run.connection;
    let first = run.memo.first_issue_id;
    let list = join_ids(&run.ids);
    let created: Vec<u64> = db::transaction(async |_| {
        #[derive(db::FromRow)]
        struct Local {
            issue_id: i64,
        }
        lock(run.actor, connection).await?;
        // The approved mapping also drives the optional two-way exchange.
        super::super::exchange::live::seed_config(
            connection,
            run.actor.org,
            &run.mapping.statuses,
            &run.mapping.projects,
        )
        .await?;
        Ok(db::query!(
            "SELECT issue_id FROM sync_issue_origins WHERE connection_id={connection} AND issue_id>{first}
             AND source_id = ANY(string_to_array({list}::text, ','))"
        )
        .select_as::<Local>()
        .await?
        .into_iter()
        .map(|row| row.issue_id as u64)
        .collect())
    })
    .await?;
    let targets: Vec<u64> = run
        .mapping
        .projects
        .values()
        .map(|id| *id as u64)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !created.is_empty()
        && let Err(error) = compasify_work_core::host::current()
            .recalculate_goal_rollups(&created, &targets)
            .await
    {
        tracing::warn!(connection_id = connection, %error, "Could not recalculate goals after Redmine import");
    }
    Ok(Next::Done)
}
