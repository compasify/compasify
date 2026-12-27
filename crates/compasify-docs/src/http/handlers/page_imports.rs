use laravel::http::{Created, Response, UploadedFile};
use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::http::guards;
use crate::models::{PageImportBatch, PageImportBatchPolicy, PageSpace, Project, User};
use crate::services::docs_import::{self, ConflictStrategy, ImportExecutionOutcome, ImportRequestContext};
use crate::services::docs_spaces;
use compasify_core::services::org_context::ensure_user_has_organization;

const MAX_UPLOAD_ARCHIVE_BYTES: usize = 105 * 1024 * 1024;

fn wants_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}

fn parse_opt_u64(val: Option<&Value>, field: &str) -> laravel::Result<Option<u64>> {
    match val {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => match n.as_u64() {
            Some(v) => Ok(Some(v)),
            None => match field {
                "batch_id" => invalid!(batch_id => "batch_id must be a positive integer."),
                "space_id" => invalid!(space_id => "space_id must be a positive integer."),
                _ => invalid!(parent_id => "parent_id must be a positive integer."),
            },
        },
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else if let Ok(v) = trimmed.parse::<u64>() {
                Ok(Some(v))
            } else {
                match field {
                    "batch_id" => invalid!(batch_id => "batch_id must be a positive integer."),
                    "space_id" => invalid!(space_id => "space_id must be a positive integer."),
                    _ => invalid!(parent_id => "parent_id must be a positive integer."),
                }
            }
        }
        _ => match field {
            "batch_id" => invalid!(batch_id => "batch_id must be a positive integer."),
            "space_id" => invalid!(space_id => "space_id must be a positive integer."),
            _ => invalid!(parent_id => "parent_id must be a positive integer."),
        },
    }
}

fn parse_opt_bool(val: Option<&Value>) -> laravel::Result<bool> {
    match val {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "" => Ok(false),
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" => Ok(false),
            _ => invalid!(mirror_remote_images => "mirror_remote_images must be a boolean."),
        },
        _ => invalid!(mirror_remote_images => "mirror_remote_images must be a boolean."),
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct PreviewDocsImportInput {
    #[validate(required, file)]
    pub file: UploadedFile,
    pub space_id: Option<Value>,
    #[serde(alias = "project_key")]
    pub space_key: Option<String>,
    pub parent_id: Option<Value>,
    pub mirror_remote_images: Option<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDocsImportInput {
    pub batch_id: Option<Value>,
    pub file: Option<UploadedFile>,
    pub space_id: Option<Value>,
    #[serde(alias = "project_key")]
    pub space_key: Option<String>,
    pub parent_id: Option<Value>,
    pub conflict_strategy: Option<String>,
    pub mirror_remote_images: Option<Value>,
}

pub async fn preview_workspace(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<PreviewDocsImportInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, _request) = input.into_parts();
    handle_preview(&user, org.id, None, form).await
}

pub async fn preview_project(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<PreviewDocsImportInput>,
) -> laravel::Result<Response> {
    let (form, _request) = input.into_parts();
    handle_preview(&user, project.organization_id, Some(&project), form).await
}

pub async fn store_workspace(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreDocsImportInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();
    handle_store(&user, org.id, None, form, &request).await
}

pub async fn store_project(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreDocsImportInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    handle_store(&user, project.organization_id, Some(&project), form, &request).await
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    page_import_batch: PageImportBatch,
) -> laravel::Result<Response> {
    user.authorize(PageImportBatchPolicy::view, &page_import_batch).await?;
    Ok(Json(batch_status_dto(&page_import_batch)).into_response())
}

pub async fn api_preview_workspace(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Response> {
    if guards::token_allowed_project_ids(&request).is_some() {
        return Err(laravel::abort_with(
            403,
            "Project-scoped API tokens cannot access workspace-level docs.",
        ));
    }
    let form: PreviewDocsImportInput = request.validate().await?;
    let org = ensure_user_has_organization(&mut user).await?;
    handle_preview(&user, org.id, None, form).await
}

pub async fn api_preview_project(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<PreviewDocsImportInput>,
) -> laravel::Result<Response> {
    let (form, _request) = input.into_parts();
    handle_preview(&user, project.organization_id, Some(&project), form).await
}

pub async fn api_store_workspace(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Response> {
    if guards::token_allowed_project_ids(&request).is_some() {
        return Err(laravel::abort_with(
            403,
            "Project-scoped API tokens cannot import into workspace-level docs.",
        ));
    }
    let form: StoreDocsImportInput = request.validate().await?;
    let org = ensure_user_has_organization(&mut user).await?;
    handle_store_json(&user, org.id, None, form).await
}

pub async fn api_store_project(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreDocsImportInput>,
) -> laravel::Result<Response> {
    let (form, _request) = input.into_parts();
    handle_store_json(&user, project.organization_id, Some(&project), form).await
}

pub async fn api_show(
    Authenticated(user): Authenticated<User>,
    page_import_batch: PageImportBatch,
) -> laravel::Result<Response> {
    show(Authenticated(user), page_import_batch).await
}

/// The project whose docs take the pages: the one in the address, else the one that was picked.
async fn receiving_project(
    organization_id: u64,
    project: Option<&Project>,
    space_id: Option<u64>,
    space_key: Option<&str>,
    batch_id: Option<u64>,
) -> laravel::Result<Option<Project>> {
    if let Some(project) = project {
        return Ok(Some(project.clone()));
    }
    let space = match (space_id, space_key.map(str::trim).filter(|key| !key.is_empty())) {
        (Some(id), _) => PageSpace::find(id).await?,
        (None, Some(key)) => docs_spaces::resolve_space(organization_id, key).await?,
        (None, None) => None,
    };
    let picked = match (space, batch_id) {
        (Some(space), _) => space.project_id,
        (None, Some(id)) => PageImportBatch::find(id).await?.and_then(|batch| batch.project_id),
        (None, None) => None,
    };
    Ok(match picked {
        Some(id) => Project::find(id)
            .await?
            .filter(|project| project.organization_id == organization_id),
        None => None,
    })
}

async fn handle_preview(
    user: &User,
    organization_id: u64,
    project: Option<&Project>,
    form: PreviewDocsImportInput,
) -> laravel::Result<Response> {
    if form.file.size() as usize > MAX_UPLOAD_ARCHIVE_BYTES {
        invalid!(file => "Import file exceeds the 105 MB upload limit.");
    }
    let filename = form.file.client_name().to_owned();
    let bytes = form.file.bytes().await?;
    if bytes.len() > MAX_UPLOAD_ARCHIVE_BYTES {
        invalid!(file => "Import file exceeds the 105 MB upload limit.");
    }

    let space_id = parse_opt_u64(form.space_id.as_ref(), "space_id")?;
    let parent_id = parse_opt_u64(form.parent_id.as_ref(), "parent_id")?;
    let mirror_remote_images = parse_opt_bool(form.mirror_remote_images.as_ref())?;

    let space_key = form.space_key.as_deref();
    let receiving = receiving_project(organization_id, project, space_id, space_key, None).await?;
    let (space_id, space_key) = if project.is_none() && receiving.is_some() {
        (None, None)
    } else {
        (space_id, space_key)
    };

    let preview = docs_import::stage_preview(
        user,
        organization_id,
        receiving.as_ref(),
        space_id,
        space_key,
        parent_id,
        mirror_remote_images,
        &filename,
        &bytes,
    )
    .await?;

    Ok(Json(preview).into_response())
}

async fn execute_from_input(
    user: &User,
    organization_id: u64,
    project: Option<&Project>,
    form: StoreDocsImportInput,
) -> laravel::Result<ImportExecutionOutcome> {
    let strategy = ConflictStrategy::parse(form.conflict_strategy.as_deref())?;
    let batch_id = parse_opt_u64(form.batch_id.as_ref(), "batch_id")?;
    let space_id = parse_opt_u64(form.space_id.as_ref(), "space_id")?;
    let parent_id = parse_opt_u64(form.parent_id.as_ref(), "parent_id")?;
    let mirror_remote_images = parse_opt_bool(form.mirror_remote_images.as_ref())?;

    let receiving = receiving_project(organization_id, project, space_id, form.space_key.as_deref(), batch_id).await?;
    let (space_id, space_key) = if project.is_none() && receiving.is_some() {
        (None, None)
    } else {
        (space_id, form.space_key)
    };

    if let Some(batch_id) = batch_id {
        return docs_import::execute_staged_batch(
            user,
            organization_id,
            receiving.as_ref(),
            batch_id,
            space_id,
            space_key.as_deref(),
            parent_id,
            strategy,
            mirror_remote_images,
        )
        .await;
    }

    let Some(uploaded) = form.file else {
        invalid!(file => "Provide an import file or a staged preview batch_id.");
    };
    if uploaded.size() as usize > MAX_UPLOAD_ARCHIVE_BYTES {
        invalid!(file => "Import file exceeds the 105 MB upload limit.");
    }
    let filename = uploaded.client_name().to_owned();
    let bytes = uploaded.bytes().await?;
    if bytes.len() > MAX_UPLOAD_ARCHIVE_BYTES {
        invalid!(file => "Import file exceeds the 105 MB upload limit.");
    }

    docs_import::execute_direct_import(
        ImportRequestContext {
            actor: user,
            organization_id,
            project: receiving.as_ref(),
            space_id,
            space_key,
            parent_id,
            conflict_strategy: strategy,
            mirror_remote_images,
        },
        &filename,
        &bytes,
    )
    .await
}

async fn handle_store_json(
    user: &User,
    organization_id: u64,
    project: Option<&Project>,
    form: StoreDocsImportInput,
) -> laravel::Result<Response> {
    match execute_from_input(user, organization_id, project, form).await? {
        ImportExecutionOutcome::Sync(summary) => Ok(Created(summary).into_response()),
        ImportExecutionOutcome::Async(accepted) => Ok((StatusCode::ACCEPTED, Json(accepted)).into_response()),
    }
}

async fn handle_store(
    user: &User,
    organization_id: u64,
    project: Option<&Project>,
    form: StoreDocsImportInput,
    request: &Request,
) -> laravel::Result<Response> {
    let requested_space_key = form
        .space_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let outcome = execute_from_input(user, organization_id, project, form).await?;
    if wants_json(request) {
        return Ok(match outcome {
            ImportExecutionOutcome::Sync(summary) => Created(summary).into_response(),
            ImportExecutionOutcome::Async(accepted) => (StatusCode::ACCEPTED, Json(accepted)).into_response(),
        });
    }

    let fallback_url = match (project, requested_space_key) {
        (Some(p), _) => format!("/projects/{}/docs", p.id),
        (None, Some(key)) => format!("/docs/projects/{key}"),
        (None, None) => "/docs".to_owned(),
    };
    match outcome {
        ImportExecutionOutcome::Sync(summary) => {
            let dest = summary.pages.first().map(|p| p.url.clone()).unwrap_or(fallback_url);
            inertia::flash(
                "toast",
                format!(
                    "Imported {} page(s) ({} created, {} updated, {} skipped).",
                    summary.pages.len(),
                    summary.created,
                    summary.updated,
                    summary.skipped
                ),
            )?;
            Ok(Redirect::to(dest).into_response())
        }
        ImportExecutionOutcome::Async(accepted) => {
            inertia::flash(
                "toast",
                format!(
                    "Import started for {} pages (batch #{}).",
                    accepted.total_pages, accepted.batch_id
                ),
            )?;
            Ok(Redirect::to(fallback_url).into_response())
        }
    }
}

fn batch_status_dto(batch: &PageImportBatch) -> Value {
    json!({
        "batch_id": batch.id,
        "organization_id": batch.organization_id,
        "project_id": batch.project_id,
        "parent_page_id": batch.parent_page_id,
        "scope": batch.scope,
        "source_format": batch.source_format,
        "conflict_strategy": batch.conflict_strategy,
        "mirror_remote_images": batch.mirror_remote_images,
        "status": batch.status,
        "total_pages": batch.total_pages,
        "processed_pages": batch.processed_pages,
        "created_count": batch.created_count,
        "updated_count": batch.updated_count,
        "skipped_count": batch.skipped_count,
        "assets_count": batch.assets_count,
        "channel": format!("doc-imports.{}", batch.id),
        "warnings": batch.warnings_json,
        "summary": batch.summary_json,
        "error_message": batch.error_message,
        "started_at": batch.started_at,
        "finished_at": batch.finished_at,
        "created_at": batch.created_at,
        "updated_at": batch.updated_at,
    })
}
