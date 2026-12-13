use std::collections::{BTreeMap, BTreeSet};

use laravel::{abort_unless, db, prelude::*};
use serde::Serialize;
use serde_json::{Value, json};

use super::{Actor, run};
use crate::models::{Issue, IssuePolicy, Project, ProjectPolicy, User};

#[derive(db::FromRow)]
struct Destination {
    kind: String,
    source_id: String,
    target_kind: String,
    target_id: i64,
    checksum: String,
    target_version: String,
    actual_version: Option<String>,
    actual_source: Option<String>,
}

#[derive(db::FromRow, Serialize)]
struct Operation {
    kind: String,
    source_id: String,
    decision: String,
}

#[derive(Default, Serialize)]
struct Totals {
    source: usize,
    matched: usize,
    operations: usize,
    missing: Vec<String>,
    extra: Vec<String>,
    duplicate: Vec<String>,
    different: Vec<String>,
    unmapped: Vec<String>,
    restricted: Vec<String>,
    errors: Vec<String>,
    pending: Vec<String>,
}

pub async fn report(actor: Actor, id: i64) -> laravel::Result<Value> {
    db::transaction(async |_| {
        let run = run::load(actor, id).await?;
        let org = actor.org;
        let connection = run.connection_id;
        let pid = run.project_id;
        let actor = User::find_or_fail(actor.user as u64).await?;
        let project = Project::find_or_fail(pid as u64).await?;
        abort_unless(project.organization_id == org as u64 && !project.is_archived(), 404)?;
        actor.authorize(ProjectPolicy::administer, &project).await?;
        actor.authorize(ProjectPolicy::browse, &project).await?;
        let manifest: Value = serde_json::from_str(&run.manifest).map_err(|_| laravel::abort(500))?;
        let entries: Vec<run::Entry> = serde_json::from_value(manifest["items"].clone()).map_err(|_| laravel::abort(500))?;
        let operations = db::query!(
            "SELECT i.source_entity_type AS kind, i.source_id, i.decision
             FROM sync_item_results i JOIN sync_wizard_attempts a ON a.run_id = i.run_id
             WHERE a.wizard_id = {id} ORDER BY i.id"
        ).select_as::<Operation>().await?;
        // The sample connector has one source project. Re-read actual targets and
        // their independent origin IDs, not just the version the ledger claims.
        let rows = db::query!(
            "SELECT m.source_entity_type AS kind, m.source_id, m.checksum, m.target_version,
                    m.compasify_entity_type AS target_kind, m.compasify_entity_id AS target_id,
                    COALESCE(a.source_id, o.source_id) AS actual_source,
                    CASE WHEN a.id IS NOT NULL THEN md5(to_jsonb(a)::text)
                         WHEN i.id IS NOT NULL AND o.issue_id IS NOT NULL THEN md5(to_jsonb(i)::text || to_jsonb(o)::text)
                    END AS actual_version
             FROM external_entity_mappings m
             LEFT JOIN sync_historical_authors a ON m.compasify_entity_type = 'historical_author'
                 AND a.id = m.compasify_entity_id AND a.connection_id = m.connection_id AND a.organization_id = {org}
             LEFT JOIN issues i ON m.compasify_entity_type = 'issue' AND i.id = m.compasify_entity_id
                 AND i.project_id = {pid} AND i.organization_id = {org} AND i.deleted_at IS NULL AND i.archived_at IS NULL
             LEFT JOIN sync_issue_origins o ON o.issue_id = i.id AND o.connection_id = m.connection_id
             WHERE m.connection_id = {connection} AND m.organization_id = {org} ORDER BY m.source_entity_type, m.source_id"
        ).select_as::<Destination>().await?;
        #[derive(db::FromRow)]
        struct Origin { kind: String, source_id: String, target_id: i64 }
        let origins = db::query!(
            "SELECT 'issue'::text AS kind, o.source_id, o.issue_id AS target_id
             FROM sync_issue_origins o JOIN issues i ON i.id = o.issue_id
             WHERE o.connection_id = {connection} AND i.organization_id = {org} AND i.project_id = {pid}
               AND i.deleted_at IS NULL AND i.archived_at IS NULL
             UNION ALL SELECT 'author', a.source_id, a.id FROM sync_historical_authors a
             WHERE a.connection_id = {connection} AND a.organization_id = {org}"
        ).select_as::<Origin>().await?;
        let mut totals = BTreeMap::<String, Totals>::new();
        let mut last = BTreeMap::new();
        for op in &operations {
            totals.entry(op.kind.clone()).or_default().operations += 1;
            last.insert((&op.kind, &op.source_id), op.decision.as_str());
        }
        let mut expected = BTreeSet::new();
        for entry in &entries {
            let result = totals.entry(entry.kind.clone()).or_default();
            let key = (&entry.kind, &entry.source_id);
            let source = &entry.source_id;
            if !expected.insert(key) {
                result.duplicate.push(source.clone());
                continue;
            }
            result.source += 1;
            let completed = match last.get(&key).copied() {
                Some("create" | "update" | "unchanged") => true,
                Some(_) => { result.errors.push(source.clone()); false }
                None => { result.pending.push(source.clone()); false }
            };
            let Some(row) = rows.iter().find(|row| (&row.kind, &row.source_id) == key) else {
                result.unmapped.push(source.clone());
                result.missing.push(source.clone());
                continue;
            };
            if rows.iter().filter(|x| x.target_kind == row.target_kind && x.target_id == row.target_id).count() > 1 {
                result.duplicate.push(source.clone());
            } else if row.actual_version.is_none() {
                result.missing.push(source.clone());
            } else if row.target_kind == "issue" && !can_view(&actor, row.target_id).await? {
                result.restricted.push(source.clone());
            } else if row.actual_source.as_ref() != Some(source) || row.checksum != entry.checksum
                || row.actual_version.as_ref() != Some(&row.target_version) {
                result.different.push(source.clone());
            } else if completed {
                result.matched += 1;
            }
        }
        for row in &rows {
            if !expected.contains(&(&row.kind, &row.source_id)) {
                totals.entry(row.kind.clone()).or_default().extra.push(row.source_id.clone());
            }
        }
        for origin in &origins {
            let kind = &origin.kind;
            let source = &origin.source_id;
            let counts = totals.entry(kind.clone()).or_default();
            if !expected.contains(&(kind, source)) && !counts.extra.contains(source) {
                counts.extra.push(source.clone());
            }
            if !rows.iter().any(|row| row.kind == *kind && row.source_id == *source && row.target_id == origin.target_id)
                && !counts.unmapped.contains(source) {
                counts.unmapped.push(source.clone());
            }
        }
        let matched: usize = totals.values().map(|t| t.matched).sum();
        let clean = totals.values().all(|t| t.extra.is_empty() && t.duplicate.is_empty() && t.unmapped.is_empty());
        let state = if run.state == "running" && !run.live { "expired" } else { &run.state };
        Ok(json!({"id":id,"state":state,"active_run_id":run.active_run_id,"processed":run.processed,
            "source_project":super::SCOPE,"project_id":pid,"total":expected.len(),"matched":matched,
            "reconciled":state=="completed" && clean && matched == expected.len(),
            "operations":operations,"by_type":totals}))
    }).await
}

async fn can_view(actor: &User, id: i64) -> laravel::Result<bool> {
    let Some(issue) = Issue::find(id as u64).await? else {
        return Ok(false);
    };
    actor.can(IssuePolicy::view, &issue).await
}
