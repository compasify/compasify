//! A file can supply evidence for an admin to review, never authority to link.
//! No user-supplied mapping option, issue key or URL becomes an external ID.
//! No raw URL, token or private receipt is added to the job's public summary.
use laravel::{db, prelude::*};
use serde::{Deserialize, de::IgnoredAny};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::models::Issue;

pub(super) struct Source {
    site: String,
    project: i64,
    issue: i64,
}

fn id(input: &str) -> Option<i64> {
    let value = input.parse::<i64>().ok()?;
    (value > 0 && input == value.to_string()).then_some(value)
}

fn json_id(input: &Value) -> Option<i64> {
    input.as_i64().filter(|n| *n > 0).or_else(|| id(input.as_str()?))
}

fn site(url: &str, kind: &str, id: i64) -> Option<String> {
    // Match the entire REST resource, not an arbitrary occurrence of the ID.
    // Normalize only after separating the exact suffix; never request the URL.
    let (base, path) = url.rsplit_once("/rest/api/")?;
    let (api, resource) = path.split_once('/')?;
    if !matches!(api, "2" | "3")
        || resource != format!("{kind}/{id}")
        || base.ends_with('/')
        || base.contains("/rest/api/")
    {
        return None;
    }
    sync_jira::normalize_site(base).ok()
}

// Value keeps only the last duplicate object field. Check the identity-bearing
// structure independently, ignoring issue contents; on ambiguity only the
// receipts lose their identity, not the legacy import itself.
pub(super) fn unique_fields(raw: &[u8]) -> bool {
    #[derive(Deserialize)]
    struct Shape {
        #[serde(rename = "id")]
        _id: Option<IgnoredAny>,
        #[serde(rename = "self")]
        _url: Option<IgnoredAny>,
        #[serde(rename = "key")]
        _key: Option<IgnoredAny>,
        #[serde(rename = "fields")]
        _fields: Option<Box<Shape>>,
        #[serde(rename = "project")]
        _project: Option<Box<Shape>>,
        #[serde(rename = "issues")]
        _issues: Option<Vec<Shape>>,
        #[serde(rename = "projects")]
        _projects: Option<Vec<Shape>>,
    }
    match raw.iter().find(|b| !b.is_ascii_whitespace()).copied() {
        Some(b'[') => serde_json::from_slice::<Vec<Shape>>(raw).is_ok(),
        _ => serde_json::from_slice::<Shape>(raw).is_ok(),
    }
}

pub(super) fn json(row: &Value, parent: Option<&Value>) -> Option<Source> {
    if row.get("key")?.as_str()?.trim().is_empty() {
        return None;
    }
    let issue = json_id(row.get("id")?)?;
    let origin = site(row.get("self")?.as_str()?, "issue", issue)?;
    let mut project = None;
    for p in [row.pointer("/fields/project"), row.get("project"), parent]
        .into_iter()
        .flatten()
    {
        if let Some(value) = p.get("id") {
            let current = json_id(value)?;
            if project.is_some_and(|previous| previous != current) {
                return None;
            }
            project = Some(current);
        }
        if let Some(url) = p.get("self")
            && site(url.as_str()?, "project", project?)? != origin
        {
            return None;
        }
    }
    Some(Source {
        site: origin,
        project: project?,
        issue,
    })
}

pub(super) fn csv(headers: &[String], row: &csv::StringRecord) -> Option<Source> {
    let one = |names: &[&str]| {
        let mut indices = headers.iter().enumerate().filter(|(_, h)| names.contains(&h.as_str()));
        let value = row.get(indices.next()?.0)?.trim();
        (indices.next().is_none() && !value.is_empty()).then_some(value)
    };
    one(&["issue key", "issue_key", "key"])?;
    let issue = id(one(&["issue id", "issue_id"])?)?;
    Some(Source {
        site: site(one(&["self", "issue self", "issue_self"])?, "issue", issue)?,
        project: id(one(&["project id", "project_id"])?)?,
        issue,
    })
}

pub(super) async fn record(job_id: u64, old_key: &str, source: Option<Source>, issue: &Issue) -> laravel::Result<()> {
    let job = job_id as i64;
    let local = issue.id as i64;
    let project = issue.project_id as i64;
    let key = &issue.key;
    let hash = hex::encode(Sha256::digest(old_key.as_bytes()));
    let fingerprint = source.as_ref().map(|s| hex::encode(Sha256::digest(s.site.as_bytes())));
    let source_project = source.as_ref().map(|s| s.project);
    let source_id = source.map(|s| s.issue);
    db::query!(
        "INSERT INTO jira_import_evidence
            (job_id,issue_id,project_id,local_key,source_key_hash,instance_fingerprint,source_project,source_id)
         SELECT j.id,i.id,i.project_id,i.key,{hash},{fingerprint},{source_project},{source_id}
         FROM import_jobs j JOIN issues i ON i.organization_id=j.organization_id
         WHERE j.id={job} AND i.id={local} AND i.project_id={project} AND i.key={key}
         RETURNING issue_id"
    )
    .scalar::<i64>()
    .await?
    .or_abort(409)?;
    Ok(())
}
