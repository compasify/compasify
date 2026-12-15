//! Reconciliation is read-only. The wizard seals these exact job/issue pairs
//! for review and must re-run the same check inside the apply transaction.
use std::collections::BTreeSet;

use laravel::{abort_unless, db, prelude::*};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::actions::sync::wizard::Actor;
use crate::models::{Issue, IssuePolicy, Project, ProjectPolicy, SyncPolicy, User};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Relink {
    pub job_id: i64,
    pub source_id: String,
    pub issue_id: i64,
}

/// A key map is only a brake on duplicate creation, never a source of links.
/// Check every completed job's cardinality (duplicate keys collapse in JSON),
/// native key drift and receipt coverage. Pre-receipt jobs may be excluded only
/// when all their local keys still resolve unambiguously outside this target.
async fn require_unambiguous_history(org: i64, target: i64) -> laravel::Result<()> {
    let blocked = db::query!(
        "WITH jobs AS MATERIALIZED (
            SELECT id,source_type,status,progress_percent,finished_at,summary->'issues_imported' AS imported,
                CASE WHEN jsonb_typeof(summary->'key_map')='object' THEN summary->'key_map' END AS keys
            FROM import_jobs j WHERE organization_id={org} AND (source_type IN ('jira_json','jira_csv')
                OR EXISTS (SELECT 1 FROM jira_import_evidence e WHERE e.job_id=j.id))
            ORDER BY id FOR SHARE
        )
        SELECT j.id FROM jobs j CROSS JOIN LATERAL (
            SELECT count(*) AS mapped, count(DISTINCT k.value) AS targets, count(e.job_id) AS verified,
                bool_or(i.id IS NULL OR i.deleted_at IS NOT NULL OR i.archived_at IS NOT NULL
                    OR btrim(k.key)='' OR (i.project_id={target} AND e.source_id IS NULL)
                    OR (e.job_id IS NOT NULL AND (e.local_key<>i.key OR e.project_id<>i.project_id
                        OR e.source_key_hash<>encode(sha256(convert_to(k.key,'UTF8')),'hex')))
                    OR (e.job_id IS NULL AND EXISTS (SELECT 1 FROM issue_key_redirects r
                        WHERE r.organization_id={org} AND r.old_key=k.value))) AS uncertain
            FROM jsonb_each_text(j.keys) k
            LEFT JOIN issues i ON i.organization_id={org} AND i.key=k.value
            LEFT JOIN jira_import_evidence e ON e.job_id=j.id AND e.issue_id=i.id
        ) a
        WHERE j.source_type NOT IN ('jira_json','jira_csv') OR j.status<>'completed'
            OR j.progress_percent<>100 OR j.finished_at IS NULL OR j.keys IS NULL
            OR j.imported IS DISTINCT FROM to_jsonb(a.mapped) OR a.targets<>a.mapped OR a.uncertain
            OR a.verified<>(SELECT count(*) FROM jira_import_evidence e WHERE e.job_id=j.id)
        LIMIT 1"
    )
    .scalar::<i64>()
    .await?;
    abort_unless(blocked.is_none(), 409)
}

#[derive(db::FromRow)]
struct Receipt {
    job_id: i64,
    source_id: String,
    source_project: i64,
    issue_id: i64,
    project_id: i64,
    local_key: String,
}

/// Called with only the yet-unmapped native Jira issue IDs, inside the
/// wizard's project/organization transaction. Never compare Jira display keys.
pub async fn candidates(
    actor: Actor,
    connection: i64,
    site: &str,
    source_project: i64,
    target_project: i64,
    issues: &BTreeSet<String>,
) -> laravel::Result<Vec<Relink>> {
    let Actor { user, org } = actor;
    SyncPolicy::authorize(user, org).await?;
    abort_unless(
        source_project > 0
            && sync_jira::normalize_site(site).is_ok_and(|value| value == site)
            && issues
                .iter()
                .all(|s| s.parse::<i64>().is_ok_and(|n| n > 0 && n.to_string() == *s)),
        422,
    )?;
    let pin = super::super::apps::effective(actor, "jira", target_project).await?;
    super::super::apps::current(actor, connection, "jira").await?;
    super::super::apps::check_target(connection, pin, target_project).await?;
    let fingerprint = hex::encode(Sha256::digest(site.as_bytes()));
    db::query!(
        "SELECT c.id FROM sync_connections c JOIN projects p ON p.organization_id=c.organization_id
         WHERE c.id={connection} AND c.organization_id={org} AND c.provider='jira' AND c.can_read
           AND c.instance_fingerprint={fingerprint} AND c.created_by={user} AND NOT c.can_write
           AND p.id={target_project} AND p.archived_at IS NULL
         FOR SHARE OF c,p"
    )
    .scalar::<i64>()
    .await?
    .or_abort(404)?;
    let user = User::find_or_fail(user as u64).await?;
    let project = Project::find_or_fail(target_project as u64).await?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    user.authorize(ProjectPolicy::browse, &project).await?;
    if issues.is_empty() {
        return Ok(Vec::new());
    }
    require_unambiguous_history(org, target_project).await?;
    let ids = serde_json::to_string(issues).map_err(|_| laravel::abort(422))?;
    // Search across this organization, not just the chosen target. An issue
    // moved across projects, or imported twice, cannot be silently recreated.
    let rows = db::query!(
        "SELECT e.job_id,e.source_id::text AS source_id,e.source_project,e.issue_id,e.project_id,e.local_key
         FROM jira_import_evidence e JOIN import_jobs j ON e.job_id=j.id
         WHERE j.organization_id={org} AND e.instance_fingerprint={fingerprint}
           AND e.source_id IN (SELECT value::bigint FROM jsonb_array_elements_text({ids}::text::jsonb))
         ORDER BY e.source_id::text,e.issue_id FOR SHARE OF e"
    )
    .select_as::<Receipt>()
    .await?;
    let mut seen = BTreeSet::new();
    let mut relinks = Vec::new();
    for row in rows {
        abort_unless(
            row.project_id == target_project
                && row.source_project == source_project
                && seen.insert(row.source_id.clone()),
            409,
        )?;
        let issue_id = row.issue_id;
        let source = &row.source_id;
        let key = &row.local_key;
        db::query!(
            "SELECT i.id FROM issues i
             WHERE i.id={issue_id} AND i.organization_id={org} AND i.project_id={target_project}
               AND i.key={key} AND i.deleted_at IS NULL AND i.archived_at IS NULL
               AND NOT EXISTS (SELECT 1 FROM sync_issue_origins
                  WHERE issue_id=i.id OR (connection_id={connection} AND source_id={source}))
               AND NOT EXISTS (SELECT 1 FROM sync_catalog_entries
                  WHERE issue_id=i.id OR (connection_id={connection} AND source_kind='issue' AND source_id={source}))
               AND NOT EXISTS (SELECT 1 FROM external_entity_mappings
                  WHERE (compasify_entity_type='issue' AND compasify_entity_id=i.id)
                     OR (connection_id={connection} AND source_entity_type='issue' AND source_id={source}))
             FOR UPDATE OF i"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        let issue = Issue::find_or_fail(issue_id as u64).await?;
        user.authorize(IssuePolicy::view, &issue).await?;
        user.authorize(IssuePolicy::update, &issue).await?;
        relinks.push(Relink {
            job_id: row.job_id,
            source_id: row.source_id,
            issue_id,
        });
    }
    Ok(relinks)
}
