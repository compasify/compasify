//! Persists archive provenance receipts to `jira_import_evidence`.
//! Parsing and site normalization live in `sync_jira::archive`.
use laravel::{db, prelude::*};
use sha2::{Digest, Sha256};
use sync_jira::archive::ArchiveProvenance;

use crate::models::Issue;

pub(super) async fn record(
    job_id: u64,
    old_key: &str,
    source: Option<ArchiveProvenance>,
    issue: &Issue,
) -> laravel::Result<()> {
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
