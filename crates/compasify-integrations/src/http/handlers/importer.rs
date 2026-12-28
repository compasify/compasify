use laravel::http::{Created, UploadedFile};
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::actions::sync::apps::jira_archive_revision;
use crate::jobs::ImportJiraArchive;
use crate::models::{ImportJob, ImportJobPolicy, ImportJobStatus, ImportSourceType, OrganizationPolicy, User};
use crate::services::audit_logger::AuditLogger;
use crate::services::file_storage;

pub(crate) const MAX_IMPORT_PAYLOAD_BYTES: usize = 32 * 1024 * 1024;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreImportInput {
    pub source_type: ImportSourceType,
    pub file: Option<UploadedFile>,
    pub payload: Option<String>,
    pub mapping_config: Option<Value>,
    pub mapping_config_json: Option<String>,
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreImportInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let revision = jira_archive_revision(org.id).await?.or_abort(403)?;
    let (form, request) = input.into_parts();

    let dir = format!("imports/org_{}", org.id);
    let ext = match form.source_type {
        ImportSourceType::JiraJson => "json",
        ImportSourceType::JiraCsv => "csv",
    };

    // A worker on another machine reads this file, so it goes to the shared disk.
    let (disk_name, disk) = file_storage::current_disk().await?;
    let file_path = if let Some(file) = form.file {
        if file.size() as usize > MAX_IMPORT_PAYLOAD_BYTES {
            invalid!(file => "Import archive exceeds the 32 MB size limit.");
        }
        disk.put_file(&dir, &file).await?
    } else if let Some(raw_payload) = form.payload.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if raw_payload.len() > MAX_IMPORT_PAYLOAD_BYTES {
            invalid!(payload => "Import payload exceeds the 32 MB size limit.");
        }
        let fname = format!("{}/import_{}.{ext}", dir, laravel::now().timestamp().as_nanosecond());
        disk.put(&fname, raw_payload.as_bytes()).await?;
        fname
    } else {
        invalid!(file => "Please upload a Jira JSON or CSV file.");
    };
    let file_path = file_storage::file_reference(&disk_name, &file_path);

    let mapping_config = form
        .mapping_config
        .or_else(|| {
            form.mapping_config_json
                .as_deref()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
        })
        .unwrap_or_else(|| json!({}));

    let job = create!(ImportJob {
        organization_id: org.id,
        started_by: user.id,
        source_type: form.source_type,
        status: ImportJobStatus::Pending,
        progress_percent: 0,
        file_path: &file_path,
        mapping_config,
        summary: json!({}),
        error_log: json!([]),
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        org.id,
        user.id,
        "importer",
        "import_job.started",
        Some("ImportJob"),
        Some(job.id),
        format!("Started {:?} migration import #{}", job.source_type, job.id),
        json!({ "file_path": file_path }),
    )
    .await;

    ImportJiraArchive {
        import_job_id: job.id,
        revision: Some(revision),
    }
    .dispatch()
    .await?;

    let refreshed = ImportJob::find(job.id).await?.unwrap_or(job);
    if refreshed.status == ImportJobStatus::Failed {
        if request.wants_json() && request.header("x-inertia").is_none() {
            let msg = refreshed
                .error_log
                .as_array()
                .and_then(|arr| arr.last())
                .and_then(Value::as_str)
                .unwrap_or("Import failed due to malformed or invalid archive data.")
                .to_owned();
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({
                    "message": msg,
                    "job": refreshed,
                })),
            )
                .into_response());
        }
        inertia::flash("error", format!("Import job #{} failed.", refreshed.id))?;
        return Ok(Redirect::back().into_response());
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(refreshed).into_response());
    }

    inertia::flash("toast", format!("Import job #{} started.", refreshed.id))?;
    Ok(Redirect::back().into_response())
}

pub async fn show(Authenticated(user): Authenticated<User>, import_job: ImportJob) -> laravel::Result<Json<ImportJob>> {
    user.authorize(ImportJobPolicy::view, &import_job).await?;
    Ok(Json(import_job))
}
