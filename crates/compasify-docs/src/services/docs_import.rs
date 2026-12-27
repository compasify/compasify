use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use compasify_richtext::drawio::{self, Diagram};
use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::Event;
use quick_xml::{Reader, XmlVersion};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{
    Page, PageAccess, PageImportBatch, PagePolicy, PageScope, PageSpace, PageSpaceKind, PageSpacePolicy,
    PageVersionReason, Project, ProjectPage, User,
};
use crate::services::file_storage::{self, UploadPolicy};
use crate::services::tiptap::{self, ImportLinkContext, MarkdownImportResult, UnresolvedDocLink, UnresolvedLinkKind};
use crate::services::{docs, docs_notifications, docs_permissions, docs_spaces};
use crate::support::lexorank;

pub const MAX_XML_DEPTH: usize = 64;
pub const MAX_XML_NODES: usize = 100_000;
pub const MAX_HTML_DEPTH: usize = 64;
pub const MAX_ZIP_ENTRIES: usize = 1_000;
pub const MAX_UNCOMPRESSED_BYTES: usize = 100 * 1024 * 1024;
pub const MAX_SINGLE_FILE_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_ZIP_COMPRESSION_RATIO: u64 = 100;
pub const SYNC_PAGE_THRESHOLD: usize = 10;
pub const STAGED_PREVIEW_TTL_SECS: i64 = 24 * 60 * 60;
const REMOTE_IMAGE_TIMEOUT_SECS: u64 = 15;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictStrategy {
    Skip,
    Overwrite,
    #[default]
    CreateCopy,
}

impl ConflictStrategy {
    pub fn parse(raw: Option<&str>) -> laravel::Result<Self> {
        match raw.map(str::trim).filter(|s| !s.is_empty()) {
            None | Some("create_copy") => Ok(Self::CreateCopy),
            Some("skip") => Ok(Self::Skip),
            Some("overwrite") => Ok(Self::Overwrite),
            Some(_) => invalid!(conflict_strategy => "Conflict strategy must be skip, overwrite, or create_copy."),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Skip => "skip",
            Self::Overwrite => "overwrite",
            Self::CreateCopy => "create_copy",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportWarning {
    pub code: String,
    pub path: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportTreeNode {
    pub temp_id: String,
    pub parent_temp_id: Option<String>,
    pub title: String,
    pub source_path: String,
    pub conflict: String,
    pub existing_page_id: Option<u64>,
    pub warnings: Vec<ImportWarning>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportPreviewResult {
    pub batch_id: u64,
    pub total_pages: usize,
    pub assets_count: usize,
    pub tree: Vec<ImportTreeNode>,
    pub warnings: Vec<ImportWarning>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportedPageRef {
    pub id: u64,
    pub title: String,
    pub parent_id: Option<u64>,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportSummary {
    pub batch_id: u64,
    pub status: String,
    pub created: i32,
    pub updated: i32,
    pub skipped: i32,
    pub assets_stored: i32,
    pub pages: Vec<ImportedPageRef>,
    pub warnings: Vec<ImportWarning>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportBatchAcceptedResponse {
    pub batch_id: u64,
    pub status: String,
    pub total_pages: usize,
    pub channel: String,
}

#[derive(Clone, Debug)]
pub enum ImportExecutionOutcome {
    Sync(ImportSummary),
    Async(ImportBatchAcceptedResponse),
}

#[derive(Clone, Debug)]
struct PendingAsset {
    placeholder_token: String,
    filename: String,
    bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
struct ParsedImportPage {
    temp_id: String,
    parent_temp_id: Option<String>,
    source_path: String,
    title: String,
    icon_emoji: Option<String>,
    properties: Value,
    doc: Value,
    unresolved_links: Vec<UnresolvedDocLink>,
    pending_assets: Vec<PendingAsset>,
    warnings: Vec<ImportWarning>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SourceFormat {
    Markdown,
    Html,
    Docx,
    Drawio,
    Zip,
}

impl SourceFormat {
    fn from_filename(filename: &str) -> laravel::Result<Self> {
        let lower = filename.trim().to_ascii_lowercase();
        if drawio::is_diagram_filename(&lower) {
            return Ok(Self::Drawio);
        }
        let ext = lower.rsplit('.').next().unwrap_or("");
        match ext {
            "md" | "markdown" => Ok(Self::Markdown),
            "html" | "htm" => Ok(Self::Html),
            "docx" => Ok(Self::Docx),
            "zip" => Ok(Self::Zip),
            _ => {
                invalid!(file => "Unsupported import file format. Upload .md, .markdown, .html, .htm, .docx, .drawio, or .zip.")
            }
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Html => "html",
            Self::Docx => "docx",
            Self::Drawio => "drawio",
            Self::Zip => "zip",
        }
    }
}

#[derive(Clone, Debug)]
struct ExistingSibling {
    page: Page,
    normalized_title: String,
}

#[derive(Clone, Debug)]
enum PlannedAction {
    Create { final_title: String },
    Overwrite { existing_page: Page },
    Skip { existing_page: Page },
}

#[derive(Clone, Debug)]
struct PlannedPage {
    parsed: ParsedImportPage,
    action: PlannedAction,
}

pub struct ImportRequestContext<'a> {
    pub actor: &'a User,
    pub organization_id: u64,
    pub project: Option<&'a Project>,
    pub space_id: Option<u64>,
    pub space_key: Option<String>,
    pub parent_id: Option<u64>,
    pub conflict_strategy: ConflictStrategy,
    pub mirror_remote_images: bool,
}

#[allow(clippy::too_many_arguments)]
pub async fn stage_preview(
    actor: &User,
    organization_id: u64,
    project: Option<&Project>,
    space_id: Option<u64>,
    space_key: Option<&str>,
    parent_id: Option<u64>,
    mirror_remote_images: bool,
    filename: &str,
    bytes: &[u8],
) -> laravel::Result<ImportPreviewResult> {
    let space = resolve_target_space(actor, organization_id, project, space_id, space_key, parent_id).await?;
    authorize_target_space(actor, organization_id, project, &space, parent_id).await?;
    let _ = purge_expired_previews().await;

    let format = SourceFormat::from_filename(filename)?;
    let link_ctx = build_import_link_context(organization_id).await?;
    let (parsed_pages, global_warnings) = parse_import_payload(format, filename, bytes, &link_ctx)?;
    if parsed_pages.is_empty() {
        invalid!(file => "No importable documents were found in the uploaded file.");
    }

    let scope = if project.is_some() {
        PageScope::Project
    } else {
        PageScope::Workspace
    };
    let project_id = project.map(|p| p.id);
    let plan = build_conflict_plan(
        actor,
        organization_id,
        scope,
        project_id,
        &space,
        parent_id,
        ConflictStrategy::CreateCopy,
        parsed_pages,
    )
    .await?;

    let mut preview_tree = Vec::with_capacity(plan.len());
    let mut assets_count: usize = 0;
    let mut all_warnings = global_warnings;

    for planned in &plan {
        assets_count += planned.parsed.pending_assets.len();
        all_warnings.extend(planned.parsed.warnings.clone());
        let (conflict, existing_page_id) = match find_matching_sibling_id(
            actor,
            organization_id,
            scope,
            project_id,
            &space,
            parent_id,
            &planned.parsed,
            &plan,
        )
        .await?
        {
            Some(id) => ("exists".to_owned(), Some(id)),
            None => ("none".to_owned(), None),
        };
        preview_tree.push(ImportTreeNode {
            temp_id: planned.parsed.temp_id.clone(),
            parent_temp_id: planned.parsed.parent_temp_id.clone(),
            title: planned.parsed.title.clone(),
            source_path: planned.parsed.source_path.clone(),
            conflict,
            existing_page_id,
            warnings: planned.parsed.warnings.clone(),
        });
    }

    let total_pages = preview_tree.len();
    let settings = file_storage::resolve_settings().await?;
    let (disk_name, active_disk) = file_storage::active_disk(&settings)?;

    let preview_json = json!({
        "filename": filename,
        "space_id": space.id,
        "space_key": space.key,
        "tree": preview_tree,
    });
    let warnings_json = serde_json::to_value(&all_warnings).unwrap_or_else(|_| json!([]));

    let mut batch = create!(PageImportBatch {
        organization_id,
        project_id,
        parent_page_id: parent_id,
        started_by: actor.id,
        scope: scope.as_str(),
        source_format: format.as_str(),
        conflict_strategy: ConflictStrategy::CreateCopy.as_str(),
        mirror_remote_images,
        status: "preview",
        total_pages: total_pages as i32,
        processed_pages: 0,
        created_count: 0,
        updated_count: 0,
        skipped_count: 0,
        assets_count: assets_count as i32,
        staged_storage_disk: Some(disk_name.as_str()),
        staged_storage_path: None::<&str>,
        preview_json,
        summary_json: json!({}),
        warnings_json,
        error_message: None::<&str>,
        started_at: None,
        finished_at: None,
    })
    .await?;

    let safe_name = sanitize_filename_token(filename);
    let staged_path = format!("doc-imports/staged/{}/{safe_name}", batch.id);
    active_disk.put(&staged_path, bytes.to_vec()).await?;

    update!(batch {
        staged_storage_disk: Some(disk_name.as_str()),
        staged_storage_path: Some(staged_path.as_str()),
    })
    .await?;

    Ok(ImportPreviewResult {
        batch_id: batch.id,
        total_pages,
        assets_count,
        tree: preview_tree,
        warnings: all_warnings,
    })
}

#[allow(clippy::too_many_arguments)]
pub async fn execute_staged_batch(
    actor: &User,
    organization_id: u64,
    project: Option<&Project>,
    batch_id: u64,
    space_id_override: Option<u64>,
    space_key_override: Option<&str>,
    parent_id_override: Option<u64>,
    conflict_strategy: ConflictStrategy,
    mirror_remote_images: bool,
) -> laravel::Result<ImportExecutionOutcome> {
    let mut batch = PageImportBatch::first_where(
        PageImportBatch::id.eq(batch_id) & PageImportBatch::organization_id.eq(organization_id),
    )
    .await?
    .or_abort(404)?;

    if batch.started_by != actor.id {
        return Err(laravel::abort(403));
    }
    if batch.status != "preview" {
        invalid!(batch_id => "This import batch has already been executed or is no longer in preview.");
    }
    if batch.project_id != project.map(|p| p.id) {
        return Err(laravel::abort(404));
    }

    let target_parent_id = parent_id_override.or(batch.parent_page_id);
    let staged_space_id = if space_id_override.is_none() && space_key_override.map(str::trim).is_none_or(str::is_empty)
    {
        batch.preview_json.get("space_id").and_then(Value::as_u64)
    } else {
        space_id_override
    };
    let space = resolve_target_space(
        actor,
        organization_id,
        project,
        staged_space_id,
        space_key_override,
        target_parent_id,
    )
    .await?;
    authorize_target_space(actor, organization_id, project, &space, target_parent_id).await?;

    let Some(staged_disk) = batch.staged_storage_disk.clone() else {
        invalid!(batch_id => "Staged import archive is missing.");
    };
    let Some(staged_path) = batch.staged_storage_path.clone() else {
        invalid!(batch_id => "Staged import archive is missing.");
    };

    let disk = file_storage::disk_for_stored(&staged_disk).await?;
    if !disk.exists(&staged_path).await? {
        invalid!(batch_id => "Staged import archive has expired or been removed.");
    }
    let bytes = disk.get(&staged_path).await?;
    let filename = batch
        .preview_json
        .get("filename")
        .and_then(Value::as_str)
        .unwrap_or_else(|| match batch.source_format.as_str() {
            "html" => "import.html",
            "docx" => "import.docx",
            "zip" => "import.zip",
            _ => "import.md",
        })
        .to_owned();

    let format = SourceFormat::from_filename(&filename)?;
    let link_ctx = build_import_link_context(organization_id).await?;
    let (parsed_pages, global_warnings) = parse_import_payload(format, &filename, &bytes, &link_ctx)?;
    if parsed_pages.is_empty() {
        invalid!(file => "No importable documents were found in the staged file.");
    }

    let scope = if project.is_some() {
        PageScope::Project
    } else {
        PageScope::Workspace
    };
    let project_id = project.map(|p| p.id);
    let mut plan = build_conflict_plan(
        actor,
        organization_id,
        scope,
        project_id,
        &space,
        target_parent_id,
        conflict_strategy,
        parsed_pages,
    )
    .await?;

    preflight_authorize_plan(actor, &plan).await?;

    let total_pages = plan.len();
    if total_pages > SYNC_PAGE_THRESHOLD {
        let mut preview_json = batch.preview_json.clone();
        if let Some(obj) = preview_json.as_object_mut() {
            obj.insert("space_id".to_owned(), json!(space.id));
            obj.insert("space_key".to_owned(), json!(space.key));
        }
        update!(batch {
            parent_page_id: target_parent_id,
            conflict_strategy: conflict_strategy.as_str(),
            mirror_remote_images,
            status: "pending",
            total_pages: total_pages as i32,
            preview_json,
        })
        .await?;

        crate::jobs::ImportDocsJob {
            batch_id: batch.id,
            actor_id: actor.id,
        }
        .dispatch()
        .await?;

        return Ok(ImportExecutionOutcome::Async(ImportBatchAcceptedResponse {
            batch_id: batch.id,
            status: "pending".to_owned(),
            total_pages,
            channel: format!("doc-imports.{}", batch.id),
        }));
    }

    update!(batch {
        parent_page_id: target_parent_id,
        conflict_strategy: conflict_strategy.as_str(),
        mirror_remote_images,
        status: "running",
        total_pages: total_pages as i32,
        started_at: Some(laravel::now()),
    })
    .await?;

    let exec_res = execute_import_plan(
        actor,
        &mut batch,
        organization_id,
        project,
        &space,
        target_parent_id,
        mirror_remote_images,
        &mut plan,
        global_warnings,
        false,
    )
    .await;

    cleanup_staged_file(&staged_disk, &staged_path).await;

    match exec_res {
        Ok(summary) => Ok(ImportExecutionOutcome::Sync(summary)),
        Err(err) => {
            let err_msg = err.to_string();
            let _ = update!(batch {
                status: "failed",
                error_message: Some(err_msg.as_str()),
                finished_at: Some(laravel::now()),
            })
            .await;
            Err(err)
        }
    }
}

pub async fn execute_direct_import(
    ctx: ImportRequestContext<'_>,
    filename: &str,
    bytes: &[u8],
) -> laravel::Result<ImportExecutionOutcome> {
    let space = resolve_target_space(
        ctx.actor,
        ctx.organization_id,
        ctx.project,
        ctx.space_id,
        ctx.space_key.as_deref(),
        ctx.parent_id,
    )
    .await?;
    authorize_target_space(ctx.actor, ctx.organization_id, ctx.project, &space, ctx.parent_id).await?;
    let _ = purge_expired_previews().await;

    let format = SourceFormat::from_filename(filename)?;
    let link_ctx = build_import_link_context(ctx.organization_id).await?;
    let (parsed_pages, global_warnings) = parse_import_payload(format, filename, bytes, &link_ctx)?;
    if parsed_pages.is_empty() {
        invalid!(file => "No importable documents were found in the uploaded file.");
    }

    let scope = if ctx.project.is_some() {
        PageScope::Project
    } else {
        PageScope::Workspace
    };
    let project_id = ctx.project.map(|p| p.id);
    let mut plan = build_conflict_plan(
        ctx.actor,
        ctx.organization_id,
        scope,
        project_id,
        &space,
        ctx.parent_id,
        ctx.conflict_strategy,
        parsed_pages,
    )
    .await?;

    preflight_authorize_plan(ctx.actor, &plan).await?;

    let total_pages = plan.len();
    if total_pages > SYNC_PAGE_THRESHOLD {
        let settings = file_storage::resolve_settings().await?;
        let (disk_name, active_disk) = file_storage::active_disk(&settings)?;

        let mut batch = create!(PageImportBatch {
            organization_id: ctx.organization_id,
            project_id,
            parent_page_id: ctx.parent_id,
            started_by: ctx.actor.id,
            scope: scope.as_str(),
            source_format: format.as_str(),
            conflict_strategy: ctx.conflict_strategy.as_str(),
            mirror_remote_images: ctx.mirror_remote_images,
            status: "pending",
            total_pages: total_pages as i32,
            processed_pages: 0,
            created_count: 0,
            updated_count: 0,
            skipped_count: 0,
            assets_count: 0,
            staged_storage_disk: Some(disk_name.as_str()),
            staged_storage_path: None::<&str>,
            preview_json: json!({ "filename": filename, "space_id": space.id, "space_key": space.key }),
            summary_json: json!({}),
            warnings_json: serde_json::to_value(&global_warnings).unwrap_or_else(|_| json!([])),
            error_message: None::<&str>,
            started_at: None,
            finished_at: None,
        })
        .await?;

        let safe_name = sanitize_filename_token(filename);
        let staged_path = format!("doc-imports/staged/{}/{safe_name}", batch.id);
        active_disk.put(&staged_path, bytes.to_vec()).await?;
        update!(batch {
            staged_storage_path: Some(staged_path.as_str()),
        })
        .await?;

        crate::jobs::ImportDocsJob {
            batch_id: batch.id,
            actor_id: ctx.actor.id,
        }
        .dispatch()
        .await?;

        return Ok(ImportExecutionOutcome::Async(ImportBatchAcceptedResponse {
            batch_id: batch.id,
            status: "pending".to_owned(),
            total_pages,
            channel: format!("doc-imports.{}", batch.id),
        }));
    }

    let mut batch = create!(PageImportBatch {
        organization_id: ctx.organization_id,
        project_id,
        parent_page_id: ctx.parent_id,
        started_by: ctx.actor.id,
        scope: scope.as_str(),
        source_format: format.as_str(),
        conflict_strategy: ctx.conflict_strategy.as_str(),
        mirror_remote_images: ctx.mirror_remote_images,
        status: "running",
        total_pages: total_pages as i32,
        processed_pages: 0,
        created_count: 0,
        updated_count: 0,
        skipped_count: 0,
        assets_count: 0,
        staged_storage_disk: None::<&str>,
        staged_storage_path: None::<&str>,
        preview_json: json!({ "filename": filename, "space_id": space.id, "space_key": space.key }),
        summary_json: json!({}),
        warnings_json: json!([]),
        error_message: None::<&str>,
        started_at: Some(laravel::now()),
        finished_at: None,
    })
    .await?;

    match execute_import_plan(
        ctx.actor,
        &mut batch,
        ctx.organization_id,
        ctx.project,
        &space,
        ctx.parent_id,
        ctx.mirror_remote_images,
        &mut plan,
        global_warnings,
        false,
    )
    .await
    {
        Ok(summary) => Ok(ImportExecutionOutcome::Sync(summary)),
        Err(err) => {
            let err_msg = err.to_string();
            let _ = update!(batch {
                status: "failed",
                error_message: Some(err_msg.as_str()),
                finished_at: Some(laravel::now()),
            })
            .await;
            Err(err)
        }
    }
}

pub async fn run_staged_batch_job(batch_id: u64, actor_id: u64) -> laravel::Result<ImportSummary> {
    let mut batch = PageImportBatch::find_or_fail(batch_id).await?;
    let actor = User::find_or_fail(actor_id).await?;
    let project = match batch.project_id {
        Some(pid) => Some(Project::find_or_fail(pid).await?),
        None => None,
    };

    update!(batch {
        status: "running",
        started_at: Some(laravel::now()),
    })
    .await?;

    let staged_disk = batch.staged_storage_disk.clone();
    let staged_path = batch.staged_storage_path.clone();

    let result = async {
        let Some(disk_name) = staged_disk.as_deref() else {
            return Err(laravel::Error::msg("Missing staged storage disk for import batch."));
        };
        let Some(path) = staged_path.as_deref() else {
            return Err(laravel::Error::msg("Missing staged storage path for import batch."));
        };
        let disk = file_storage::disk_for_stored(disk_name).await?;
        let bytes = disk.get(path).await?;
        let filename = batch
            .preview_json
            .get("filename")
            .and_then(Value::as_str)
            .unwrap_or("import.zip")
            .to_owned();

        let format = SourceFormat::from_filename(&filename)?;
        let strategy = ConflictStrategy::parse(Some(batch.conflict_strategy.as_str()))?;
        let staged_space_id = batch.preview_json.get("space_id").and_then(Value::as_u64);
        let space = resolve_target_space(
            &actor,
            batch.organization_id,
            project.as_ref(),
            staged_space_id,
            None,
            batch.parent_page_id,
        )
        .await?;
        authorize_target_space(
            &actor,
            batch.organization_id,
            project.as_ref(),
            &space,
            batch.parent_page_id,
        )
        .await?;

        let link_ctx = build_import_link_context(batch.organization_id).await?;
        let (parsed_pages, global_warnings) = parse_import_payload(format, &filename, &bytes, &link_ctx)?;
        let scope = if project.is_some() {
            PageScope::Project
        } else {
            PageScope::Workspace
        };
        let mut plan = build_conflict_plan(
            &actor,
            batch.organization_id,
            scope,
            batch.project_id,
            &space,
            batch.parent_page_id,
            strategy,
            parsed_pages,
        )
        .await?;

        preflight_authorize_plan(&actor, &plan).await?;

        let organization_id = batch.organization_id;
        let parent_page_id = batch.parent_page_id;
        let mirror_remote_images = batch.mirror_remote_images;

        execute_import_plan(
            &actor,
            &mut batch,
            organization_id,
            project.as_ref(),
            &space,
            parent_page_id,
            mirror_remote_images,
            &mut plan,
            global_warnings,
            true,
        )
        .await
    }
    .await;

    if let (Some(disk_name), Some(path)) = (staged_disk.as_deref(), staged_path.as_deref()) {
        cleanup_staged_file(disk_name, path).await;
    }

    match result {
        Ok(summary) => Ok(summary),
        Err(err) => {
            let err_msg = err.to_string();
            let _ = update!(batch {
                status: "failed",
                error_message: Some(err_msg.as_str()),
                finished_at: Some(laravel::now()),
            })
            .await;
            let _ = broadcast::private(format!("doc-imports.{}", batch.id))
                .send(
                    "doc_import.progress",
                    json!({
                        "batch_id": batch.id,
                        "status": "failed",
                        "processed_pages": batch.processed_pages,
                        "total_pages": batch.total_pages,
                        "created_count": batch.created_count,
                        "updated_count": batch.updated_count,
                        "skipped_count": batch.skipped_count,
                        "warnings": batch.warnings_json,
                        "error_message": err_msg,
                    }),
                )
                .await;
            Err(err)
        }
    }
}

async fn cleanup_staged_file(disk_name: &str, path: &str) {
    let _ = file_storage::delete_stored(disk_name, path).await;
}

pub async fn purge_expired_previews() -> laravel::Result<usize> {
    let cutoff_ts = Timestamp::from_second(Timestamp::now().as_second() - STAGED_PREVIEW_TTL_SECS)
        .unwrap_or_else(|_| Timestamp::now());
    let expired = PageImportBatch::query()
        .filter(PageImportBatch::status.eq("preview") & PageImportBatch::created_at.lt(cutoff_ts))
        .limit(50)
        .get()
        .await?;

    let mut deleted = 0;
    for batch in expired {
        if let (Some(disk), Some(path)) = (
            batch.staged_storage_disk.as_deref(),
            batch.staged_storage_path.as_deref(),
        ) {
            cleanup_staged_file(disk, path).await;
        }
        let _ = batch.delete().await;
        deleted += 1;
    }
    Ok(deleted)
}

async fn resolve_target_space(
    actor: &User,
    organization_id: u64,
    project: Option<&Project>,
    space_id: Option<u64>,
    space_key: Option<&str>,
    parent_id: Option<u64>,
) -> laravel::Result<PageSpace> {
    if let Some(project) = project {
        if project.organization_id != organization_id {
            return Err(laravel::abort(404));
        }
        let space = docs_spaces::ensure_project_space(project, actor.id).await?;
        if let Some(req_sid) = space_id
            && req_sid != space.id
        {
            invalid!(space_id => "Selected space does not match this project.");
        }
        if let Some(req_key) = space_key.map(str::trim).filter(|k| !k.is_empty())
            && !req_key.eq_ignore_ascii_case(&space.key)
            && req_key != space.id.to_string()
        {
            invalid!(space_key => "Selected space does not match this project.");
        }
        return Ok(space);
    }

    if let Some(req_sid) = space_id {
        let token = req_sid.to_string();
        let Some(space) = docs_spaces::resolve_space(organization_id, &token).await? else {
            invalid!(space_id => "The selected space does not exist.");
        };
        if space.kind == PageSpaceKind::Project || space.project_id.is_some() {
            invalid!(space_id => "Project spaces must be imported through the project docs route.");
        }
        if space.is_archived() {
            invalid!(space_id => "Archived spaces cannot accept imported pages.");
        }
        return Ok(space);
    }

    if let Some(req_key) = space_key.map(str::trim).filter(|k| !k.is_empty()) {
        let Some(space) = docs_spaces::resolve_space(organization_id, req_key).await? else {
            invalid!(space_key => "The selected space does not exist.");
        };
        if space.kind == PageSpaceKind::Project || space.project_id.is_some() {
            invalid!(space_key => "Project spaces must be imported through the project docs route.");
        }
        if space.is_archived() {
            invalid!(space_key => "Archived spaces cannot accept imported pages.");
        }
        return Ok(space);
    }

    if let Some(pid) = parent_id
        && let Some(parent) = Page::find(pid).await?
        && parent.organization_id == organization_id
        && !parent.is_deleted()
        && parent.scope == PageScope::Workspace
        && let Some(parent_sid) = parent.space_id
        && let Some(space) = docs_spaces::resolve_space(organization_id, &parent_sid.to_string()).await?
        && !space.is_archived()
        && space.kind != PageSpaceKind::Project
        && space.project_id.is_none()
    {
        return Ok(space);
    }

    docs_spaces::ensure_default_workspace_space(organization_id, actor.id).await
}

async fn authorize_target_space(
    actor: &User,
    organization_id: u64,
    project: Option<&Project>,
    space: &PageSpace,
    parent_id: Option<u64>,
) -> laravel::Result<()> {
    if let Some(project) = project
        && project.organization_id != organization_id
    {
        return Err(laravel::abort(404));
    }

    actor.authorize(PageSpacePolicy::view, space).await?;

    if !docs_permissions::can_create_in_space(actor, space, parent_id).await? {
        return Err(laravel::abort(403));
    }

    if let Some(pid) = parent_id {
        let Some(parent) = Page::find(pid).await? else {
            invalid!(parent_id => "The selected parent page does not exist.");
        };
        if parent.organization_id != organization_id
            || parent.is_deleted()
            || PagePolicy::view(actor, &parent).await? != Access::allow()
        {
            invalid!(parent_id => "The selected parent page does not exist.");
        }
        let expected_scope = if project.is_some() {
            PageScope::Project
        } else {
            PageScope::Workspace
        };
        if parent.scope != expected_scope || parent.project_id().await? != project.map(|p| p.id) {
            invalid!(parent_id => "The parent page must live in the same project or workspace.");
        }
        let matches_space = parent.space_id == Some(space.id)
            || (parent.space_id.is_none() && (space.is_default || space.project_id.is_some()));
        if !matches_space {
            invalid!(parent_id => "The parent page must live in the selected space.");
        }
    }
    Ok(())
}

async fn build_import_link_context(organization_id: u64) -> laravel::Result<ImportLinkContext> {
    let known_issue_keys = crate::host::current().list_org_issue_keys(organization_id).await?;
    Ok(ImportLinkContext { known_issue_keys })
}

async fn load_siblings(
    actor: &User,
    organization_id: u64,
    scope: PageScope,
    project_id: Option<u64>,
    space: &PageSpace,
    parent_id: Option<u64>,
    visible_only: bool,
) -> laravel::Result<Vec<ExistingSibling>> {
    let mut query = Page::query().filter(
        Page::organization_id.eq(organization_id)
            & Page::scope.eq(scope)
            & Page::deleted_at.is_null()
            & Page::moved_to_page_id.is_null(),
    );
    query = if space.is_default || space.project_id.is_some() {
        query.filter(Page::space_id.eq(space.id) | Page::space_id.is_null())
    } else {
        query.filter(Page::space_id.eq(space.id))
    };
    query = match parent_id {
        Some(pid) => query.filter(Page::parent_id.eq(pid)),
        None => query.filter(Page::parent_id.is_null()),
    };
    let mut pages = query.get().await?;

    if let Some(target_pid) = project_id {
        let ids: Vec<u64> = pages.iter().map(|p| p.id).collect();
        if !ids.is_empty() {
            let matching: HashSet<u64> = ProjectPage::query()
                .filter(ProjectPage::project_id.eq(target_pid) & ProjectPage::page_id.is_in(&ids))
                .pluck(ProjectPage::page_id)
                .await?
                .into_iter()
                .collect();
            pages.retain(|p| matching.contains(&p.id));
        }
    }

    if visible_only {
        let mut visible = Vec::with_capacity(pages.len());
        for page in pages {
            if PagePolicy::view(actor, &page).await? == Access::allow() {
                visible.push(page);
            }
        }
        pages = visible;
    }

    Ok(pages
        .into_iter()
        .map(|p| {
            let norm = p.title.trim().to_ascii_lowercase();
            ExistingSibling {
                page: p,
                normalized_title: norm,
            }
        })
        .collect())
}

#[allow(clippy::too_many_arguments)]
async fn find_matching_sibling_id(
    actor: &User,
    organization_id: u64,
    scope: PageScope,
    project_id: Option<u64>,
    space: &PageSpace,
    root_parent_id: Option<u64>,
    parsed: &ParsedImportPage,
    plan: &[PlannedPage],
) -> laravel::Result<Option<u64>> {
    let mut db_parent = root_parent_id;
    if let Some(ref p_temp) = parsed.parent_temp_id {
        if let Some(parent_planned) = plan.iter().find(|p| p.parsed.temp_id == *p_temp) {
            db_parent = match &parent_planned.action {
                PlannedAction::Overwrite { existing_page } | PlannedAction::Skip { existing_page } => {
                    Some(existing_page.id)
                }
                PlannedAction::Create { .. } => return Ok(None),
            };
        }
    }
    let siblings = load_siblings(actor, organization_id, scope, project_id, space, db_parent, true).await?;
    let target_title = parsed.title.trim().to_ascii_lowercase();
    Ok(siblings
        .into_iter()
        .find(|s| s.normalized_title == target_title)
        .map(|s| s.page.id))
}

#[allow(clippy::too_many_arguments)]
async fn build_conflict_plan(
    actor: &User,
    organization_id: u64,
    scope: PageScope,
    project_id: Option<u64>,
    space: &PageSpace,
    root_parent_id: Option<u64>,
    strategy: ConflictStrategy,
    parsed_pages: Vec<ParsedImportPage>,
) -> laravel::Result<Vec<PlannedPage>> {
    let visible_only = !matches!(strategy, ConflictStrategy::Overwrite);
    let mut sibling_cache: HashMap<Option<u64>, Vec<ExistingSibling>> = HashMap::new();
    let mut used_titles_by_parent: HashMap<String, HashSet<String>> = HashMap::new();
    let mut temp_to_existing_parent: HashMap<String, Option<u64>> = HashMap::new();
    let mut out = Vec::with_capacity(parsed_pages.len());

    for parsed in parsed_pages {
        let parent_key = parsed
            .parent_temp_id
            .clone()
            .unwrap_or_else(|| format!("db:{}", root_parent_id.unwrap_or(0)));
        let db_parent_id: Option<Option<u64>> = match &parsed.parent_temp_id {
            None => Some(root_parent_id),
            Some(p_temp) => temp_to_existing_parent.get(p_temp).copied(),
        };

        let matched = if let Some(actual_parent_id) = db_parent_id {
            if !sibling_cache.contains_key(&actual_parent_id) {
                let loaded = load_siblings(
                    actor,
                    organization_id,
                    scope,
                    project_id,
                    space,
                    actual_parent_id,
                    visible_only,
                )
                .await?;
                sibling_cache.insert(actual_parent_id, loaded);
            }
            let siblings = sibling_cache.get(&actual_parent_id).expect("cached");
            let norm_title = parsed.title.trim().to_ascii_lowercase();
            siblings
                .iter()
                .find(|s| s.normalized_title == norm_title)
                .map(|s| s.page.clone())
        } else {
            None
        };

        let used_set = used_titles_by_parent.entry(parent_key).or_default();
        if let Some(actual_parent_id) = db_parent_id
            && let Some(siblings) = sibling_cache.get(&actual_parent_id)
        {
            for s in siblings {
                used_set.insert(s.normalized_title.clone());
            }
        }

        let action = match (strategy, matched) {
            (ConflictStrategy::Skip, Some(existing)) => {
                temp_to_existing_parent.insert(parsed.temp_id.clone(), Some(existing.id));
                PlannedAction::Skip {
                    existing_page: existing,
                }
            }
            (ConflictStrategy::Overwrite, Some(existing)) => {
                temp_to_existing_parent.insert(parsed.temp_id.clone(), Some(existing.id));
                PlannedAction::Overwrite {
                    existing_page: existing,
                }
            }
            (ConflictStrategy::CreateCopy, Some(_)) => {
                let final_title = deduplicate_title(&parsed.title, used_set);
                used_set.insert(final_title.trim().to_ascii_lowercase());
                PlannedAction::Create { final_title }
            }
            (_, None) => {
                let final_title = deduplicate_title(&parsed.title, used_set);
                used_set.insert(final_title.trim().to_ascii_lowercase());
                PlannedAction::Create { final_title }
            }
        };

        out.push(PlannedPage { parsed, action });
    }

    Ok(out)
}

fn deduplicate_title(base_title: &str, used_lower: &HashSet<String>) -> String {
    let base = docs::normalize_title(base_title);
    if !used_lower.contains(&base.to_ascii_lowercase()) {
        return base;
    }
    let mut suffix = 2usize;
    loop {
        let candidate = format!("{base} ({suffix})");
        if !used_lower.contains(&candidate.to_ascii_lowercase()) {
            return candidate;
        }
        suffix += 1;
    }
}

async fn preflight_authorize_plan(actor: &User, plan: &[PlannedPage]) -> laravel::Result<()> {
    for planned in plan {
        if let PlannedAction::Overwrite { existing_page } = &planned.action {
            let view_access = PagePolicy::view(actor, existing_page).await?;
            if view_access != Access::allow() {
                return Err(laravel::abort(404));
            }
            actor.authorize(PagePolicy::update, existing_page).await?;
            if existing_page
                .resolve_space()
                .await?
                .is_some_and(|s| crate::models::space_requires_change_requests(&s))
            {
                return Err(laravel::abort_with(
                    409,
                    format!(
                        "Cannot overwrite page '{}' directly because its space requires Change Requests.",
                        existing_page.title
                    ),
                ));
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn execute_import_plan(
    actor: &User,
    batch: &mut PageImportBatch,
    organization_id: u64,
    project: Option<&Project>,
    space: &PageSpace,
    root_parent_id: Option<u64>,
    mirror_remote_images: bool,
    plan: &mut [PlannedPage],
    global_warnings: Vec<ImportWarning>,
    emit_progress: bool,
) -> laravel::Result<ImportSummary> {
    let mut warnings = global_warnings;

    // Step 1: Mirror any remote images (SSRF-pinned + size-capped) BEFORE opening DB transaction.
    if mirror_remote_images {
        for planned in plan.iter_mut() {
            let remote_links: Vec<UnresolvedDocLink> = planned
                .parsed
                .unresolved_links
                .iter()
                .filter(|l| matches!(l.kind, UnresolvedLinkKind::RemoteImage { .. }))
                .cloned()
                .collect();

            for link in remote_links {
                if let UnresolvedLinkKind::RemoteImage { ref url, .. } = link.kind {
                    match fetch_remote_image_ssrf_safe(url).await? {
                        Ok((filename, bytes)) => {
                            planned.parsed.pending_assets.push(PendingAsset {
                                placeholder_token: link.placeholder_token.clone(),
                                filename,
                                bytes,
                            });
                        }
                        Err(warning) => {
                            warnings.push(warning);
                        }
                    }
                }
            }
        }
    }

    // Track every newly stored object so we can clean them up if DB transaction rolls back.
    let newly_stored_objects: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let stored_tracker = Arc::clone(&newly_stored_objects);
    let scope = if project.is_some() {
        PageScope::Project
    } else {
        PageScope::Workspace
    };
    let project_id = project.map(|p| p.id);
    let total_pages = plan.len();
    let batch_id = batch.id;

    let tx_outcome: laravel::Result<(i32, i32, i32, i32, Vec<ImportedPageRef>, Vec<ImportWarning>)> =
        db::transaction(async |_| {
            let mut created_count: i32 = 0;
            let mut updated_count: i32 = 0;
            let mut skipped_count: i32 = 0;
            let mut assets_stored: i32 = 0;
            let mut tx_warnings = Vec::new();

            let mut temp_to_page: HashMap<String, Page> = HashMap::new();
            let mut path_to_page: HashMap<String, Page> = HashMap::new();
            let mut title_to_page: HashMap<String, Page> = HashMap::new();
            let mut last_rank_by_parent: HashMap<Option<u64>, String> = HashMap::new();
            let mut imported_refs: Vec<ImportedPageRef> = Vec::new();
            let mut processed_indices: Vec<(usize, Page, bool)> = Vec::new();

            // Preload visible org pages for fallback wiki-link resolution
            let existing_visible = load_visible_org_pages(actor, organization_id, project_id, space).await?;
            for ep in &existing_visible {
                title_to_page
                    .entry(ep.title.trim().to_ascii_lowercase())
                    .or_insert_with(|| ep.clone());
            }

            // Pass 1: Create / update / skip pages in topological order
            for (idx, planned) in plan.iter().enumerate() {
                let actual_parent_id = match &planned.parsed.parent_temp_id {
                    Some(pt) => temp_to_page.get(pt).map(|p| p.id).or(root_parent_id),
                    None => root_parent_id,
                };

                let (page, is_writable) = match &planned.action {
                    PlannedAction::Skip { existing_page } => {
                        skipped_count += 1;
                        (existing_page.clone(), false)
                    }
                    PlannedAction::Overwrite { existing_page } => {
                        updated_count += 1;
                        (existing_page.clone(), true)
                    }
                    PlannedAction::Create { final_title } => {
                        let sort_order = if let Some(prev_rank) = last_rank_by_parent.get(&actual_parent_id) {
                            lexorank::after(prev_rank)
                        } else {
                            docs::next_sibling_rank_in_space(organization_id, space.id, actual_parent_id).await?
                        };
                        last_rank_by_parent.insert(actual_parent_id, sort_order.clone());

                        let norm_title = docs::normalize_title(final_title);
                        let slug = docs::slugify(&norm_title);
                        let placeholder_doc = tiptap::empty_doc();
                        let html = tiptap::to_clean_html("", &placeholder_doc, true, &HashMap::new());
                        let page = create!(Page {
                            organization_id,
                            space_id: Some(space.id),
                            owned_by_id: actor.id,
                            parent_id: actual_parent_id,
                            sort_order: &sort_order,
                            title: &norm_title,
                            slug: &slug,
                            icon_emoji: planned.parsed.icon_emoji.as_deref(),
                            cover_color: None::<&str>,
                            access: PageAccess::Public,
                            is_global: scope == PageScope::Workspace,
                            scope,
                            properties: planned.parsed.properties.clone(),
                            content_json: placeholder_doc,
                            content_html: &html,
                            content_stripped: Some(""),
                            external_source: None::<&str>,
                            external_id: None::<&str>,
                            created_by_id: actor.id,
                            updated_by_id: Some(actor.id),
                        })
                        .await?;

                        if let Some(pid) = project_id {
                            create!(ProjectPage {
                                organization_id,
                                project_id: pid,
                                page_id: page.id,
                            })
                            .await?;
                        }
                        docs::snapshot(&page, actor.id, PageVersionReason::Auto).await?;
                        created_count += 1;
                        (page, true)
                    }
                };

                temp_to_page.insert(planned.parsed.temp_id.clone(), page.clone());
                path_to_page.insert(planned.parsed.source_path.to_ascii_lowercase(), page.clone());
                title_to_page.insert(page.title.trim().to_ascii_lowercase(), page.clone());
                title_to_page.insert(planned.parsed.title.trim().to_ascii_lowercase(), page.clone());

                imported_refs.push(ImportedPageRef {
                    id: page.id,
                    title: page.title.clone(),
                    parent_id: page.parent_id,
                    url: page.url_for(project_id),
                });

                if is_writable {
                    processed_indices.push((idx, page, matches!(planned.action, PlannedAction::Overwrite { .. })));
                }
            }

            // Pass 2: Store assets, rewrite placeholders, sanitize, update content & sync PageLogs
            let mut stored_count_so_far = 0usize;
            for (idx, page, is_overwrite) in processed_indices {
                let planned = &plan[idx];
                tx_warnings.extend(planned.parsed.warnings.clone());

                let mut placeholder_url_map: HashMap<String, String> = HashMap::new();
                let mut rejected_placeholders: HashSet<String> = HashSet::new();

                for pending in &planned.parsed.pending_assets {
                    match docs::try_store_asset_bytes(&page, actor.id, &pending.filename, &pending.bytes).await? {
                        Ok(asset) => {
                            if let Ok(mut guard) = stored_tracker.lock() {
                                guard.push((asset.storage_disk.clone(), asset.storage_path.clone()));
                            }
                            placeholder_url_map.insert(pending.placeholder_token.clone(), asset.url());
                            assets_stored += 1;
                        }
                        Err(rejection) => {
                            rejected_placeholders.insert(pending.placeholder_token.clone());
                            tx_warnings.push(ImportWarning {
                                code: "blocked_asset".to_owned(),
                                path: Some(pending.filename.clone()),
                                message: rejection.message,
                            });
                        }
                    }
                }

                let mut link_rewrites: HashMap<String, (u64, String, String)> = HashMap::new();
                let base_dir = planned
                    .parsed
                    .source_path
                    .rsplit_once('/')
                    .map(|(d, _)| d)
                    .unwrap_or("");

                for link in &planned.parsed.unresolved_links {
                    match &link.kind {
                        UnresolvedLinkKind::RelativeAsset { .. } => {
                            if !placeholder_url_map.contains_key(&link.placeholder_token) {
                                rejected_placeholders.insert(link.placeholder_token.clone());
                            }
                        }
                        UnresolvedLinkKind::RelativeDoc { path, label } => {
                            let resolved = resolve_relative_doc_target(
                                base_dir,
                                path,
                                &path_to_page,
                                &title_to_page,
                                project_id,
                            );
                            if let Some((target_id, target_title, target_url)) = resolved {
                                link_rewrites.insert(
                                    link.placeholder_token.clone(),
                                    (
                                        target_id,
                                        label.clone().unwrap_or(target_title),
                                        target_url,
                                    ),
                                );
                            } else {
                                rejected_placeholders.insert(link.placeholder_token.clone());
                            }
                        }
                        UnresolvedLinkKind::WikiPage { target, label } => {
                            let norm = target.trim().to_ascii_lowercase();
                            let resolved = title_to_page.get(&norm).or_else(|| {
                                path_to_page
                                    .iter()
                                    .find(|(p, _)| {
                                        p.ends_with(&format!("/{norm}.md"))
                                            || p.ends_with(&format!("/{norm}"))
                                            || **p == format!("{norm}.md")
                                    })
                                    .map(|(_, pg)| pg)
                            });
                            if let Some(target_page) = resolved {
                                link_rewrites.insert(
                                    link.placeholder_token.clone(),
                                    (
                                        target_page.id,
                                        label.clone().unwrap_or_else(|| target_page.title.clone()),
                                        target_page.url_for(project_id),
                                    ),
                                );
                            } else {
                                rejected_placeholders.insert(link.placeholder_token.clone());
                            }
                        }
                        UnresolvedLinkKind::RemoteImage { .. } | UnresolvedLinkKind::IssueKey { .. } => {}
                    }
                }

                let mut doc = planned.parsed.doc.clone();
                rewrite_doc_placeholders(
                    &mut doc,
                    &placeholder_url_map,
                    &link_rewrites,
                    &rejected_placeholders,
                );
                let clean_doc = tiptap::sanitize_doc_for_page(&doc);

                if is_overwrite {
                    let saved = docs_notifications::with_skipped_notifications(docs::save_content(
                        &page,
                        actor,
                        Some(planned.parsed.title.clone()),
                        &clean_doc,
                        page.content_version,
                    ))
                    .await?;
                    match saved {
                        Ok(mut updated_page) => {
                            if planned
                                .parsed
                                .properties
                                .as_object()
                                .is_some_and(|m| !m.is_empty())
                            {
                                let props = planned.parsed.properties.clone();
                                update!(updated_page { properties: props }).await?;
                            }
                        }
                        Err(crate::services::docs::ContentSaveError::Conflict(conflict)) => {
                            return Err(laravel::Error::msg(format!(
                                "Concurrent modification conflict on page {} (version {})",
                                page.id, conflict.current_version
                            )));
                        }
                        Err(crate::services::docs::ContentSaveError::ChangeRequestRequired { message, .. }) => {
                            return Err(laravel::abort_with(
                                409,
                                format!("Cannot overwrite page {} directly: {message}", page.id),
                            ));
                        }
                    }
                } else {
                    let html = tiptap::to_clean_html("", &clean_doc, true, &HashMap::new());
                    let stripped = tiptap::extract_text(&clean_doc);
                    let pid = page.id as i64;
                    let mut page_mut = page;
                    update!(page_mut {
                        content_json: clean_doc.clone(),
                        content_html: &html,
                        content_stripped: Some(stripped.as_str()),
                    })
                    .await?;
                    db::query!(
                        "UPDATE page_versions SET content_json = {clean_doc}, content_html = {html} WHERE page_id = {pid}"
                    )
                    .update()
                    .await?;
                    docs::sync_page_logs(&page_mut, &clean_doc, actor.id).await?;
                }

                stored_count_so_far += 1;
                if emit_progress {
                    let _ = broadcast::private(format!("doc-imports.{batch_id}"))
                        .send(
                            "doc_import.progress",
                            json!({
                                "batch_id": batch_id,
                                "status": "running",
                                "processed_pages": stored_count_so_far,
                                "total_pages": total_pages,
                                "created_count": created_count,
                                "updated_count": updated_count,
                                "skipped_count": skipped_count,
                                "warnings": tx_warnings,
                                "summary": null,
                            }),
                        )
                        .await;
                }
            }

            Ok((
                created_count,
                updated_count,
                skipped_count,
                assets_stored,
                imported_refs,
                tx_warnings,
            ))
        })
        .await;

    let (created_count, updated_count, skipped_count, assets_stored, pages, tx_warnings) = match tx_outcome {
        Ok(res) => res,
        Err(err) => {
            let to_delete = newly_stored_objects.lock().map(|g| g.clone()).unwrap_or_default();
            for (disk_name, storage_path) in to_delete {
                let _ = file_storage::delete_stored(&disk_name, &storage_path).await;
            }
            return Err(err);
        }
    };

    warnings.extend(tx_warnings);

    let summary = ImportSummary {
        batch_id: batch.id,
        status: "completed".to_owned(),
        created: created_count,
        updated: updated_count,
        skipped: skipped_count,
        assets_stored,
        pages,
        warnings: warnings.clone(),
    };

    let summary_json = serde_json::to_value(&summary).unwrap_or_else(|_| json!({}));
    let warnings_json = serde_json::to_value(&warnings).unwrap_or_else(|_| json!([]));

    update!(batch {
        status: "completed",
        processed_pages: total_pages as i32,
        created_count,
        updated_count,
        skipped_count,
        assets_count: assets_stored,
        summary_json: summary_json.clone(),
        warnings_json: warnings_json.clone(),
        finished_at: Some(laravel::now()),
    })
    .await?;

    if emit_progress {
        let _ = broadcast::private(format!("doc-imports.{}", batch.id))
            .send(
                "doc_import.progress",
                json!({
                    "batch_id": batch.id,
                    "status": "completed",
                    "processed_pages": total_pages,
                    "total_pages": total_pages,
                    "created_count": created_count,
                    "updated_count": updated_count,
                    "skipped_count": skipped_count,
                    "warnings": warnings_json,
                    "summary": summary_json,
                }),
            )
            .await;
    }

    Ok(summary)
}

async fn load_visible_org_pages(
    actor: &User,
    organization_id: u64,
    project_id: Option<u64>,
    space: &PageSpace,
) -> laravel::Result<Vec<Page>> {
    let scope = if project_id.is_some() {
        PageScope::Project
    } else {
        PageScope::Workspace
    };
    let query = Page::query().filter(
        Page::organization_id.eq(organization_id)
            & Page::scope.eq(scope)
            & Page::deleted_at.is_null()
            & Page::moved_to_page_id.is_null(),
    );
    let query = if space.is_default || space.project_id.is_some() {
        query.filter(Page::space_id.eq(space.id) | Page::space_id.is_null())
    } else {
        query.filter(Page::space_id.eq(space.id))
    };
    let mut pages = query.limit(500).get().await?;
    let mut visible = Vec::new();
    for p in pages.drain(..) {
        if let Some(pid) = project_id
            && p.project_id().await? != Some(pid)
        {
            continue;
        }
        if PagePolicy::view(actor, &p).await? == Access::allow() {
            visible.push(p);
        }
    }
    Ok(visible)
}

fn resolve_relative_doc_target(
    base_dir: &str,
    rel_path: &str,
    path_to_page: &HashMap<String, Page>,
    title_to_page: &HashMap<String, Page>,
    project_id: Option<u64>,
) -> Option<(u64, String, String)> {
    let clean_rel = rel_path.split(['?', '#']).next()?.trim();
    if let Some(joined) = join_relative_zip_path(base_dir, clean_rel) {
        let lower = joined.to_ascii_lowercase();
        if let Some(p) = path_to_page.get(&lower) {
            return Some((p.id, p.title.clone(), p.url_for(project_id)));
        }
        for suffix in ["readme.md", "index.md"] {
            let folder_idx = format!("{}/{}", lower.trim_end_matches('/'), suffix);
            if let Some(p) = path_to_page.get(&folder_idx) {
                return Some((p.id, p.title.clone(), p.url_for(project_id)));
            }
        }
    }
    let stem = clean_rel
        .rsplit('/')
        .next()
        .unwrap_or(clean_rel)
        .trim_end_matches(".markdown")
        .trim_end_matches(".md")
        .trim_end_matches(".html")
        .trim_end_matches(".htm")
        .trim_end_matches(".docx")
        .trim()
        .to_ascii_lowercase();
    title_to_page
        .get(&stem)
        .map(|p| (p.id, p.title.clone(), p.url_for(project_id)))
}

fn rewrite_doc_placeholders(
    node: &mut Value,
    asset_urls: &HashMap<String, String>,
    link_rewrites: &HashMap<String, (u64, String, String)>,
    rejected_tokens: &HashSet<String>,
) {
    let Some(obj) = node.as_object_mut() else {
        return;
    };
    let node_type = obj.get("type").and_then(Value::as_str).unwrap_or("").to_owned();

    if node_type == "image"
        && let Some(attrs) = obj.get_mut("attrs").and_then(Value::as_object_mut)
        && let Some(src) = attrs.get("src").and_then(Value::as_str).map(str::to_owned)
    {
        if let Some(new_url) = asset_urls.get(&src) {
            attrs.insert("src".to_owned(), Value::String(new_url.clone()));
        } else if rejected_tokens.contains(&src) {
            let alt_text = attrs
                .get("alt")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("")
                .to_owned();
            if alt_text.is_empty() {
                attrs.insert("src".to_owned(), Value::String(String::new()));
            } else {
                obj.clear();
                obj.insert("type".to_owned(), Value::String("text".to_owned()));
                obj.insert("text".to_owned(), Value::String(alt_text));
                return;
            }
        }
    }

    if let Some(Value::Array(children)) = obj.get_mut("content") {
        let mut new_children = Vec::with_capacity(children.len());
        for mut child in std::mem::take(children) {
            // Check if this text child has a compasify-import://wiki/... or compasify-import://doc/... link mark
            let mut replaced_with_embed: Option<Value> = None;
            let mut strip_marks = false;

            if child.get("type").and_then(Value::as_str) == Some("text")
                && let Some(marks) = child.get("marks").and_then(Value::as_array)
            {
                for mark in marks {
                    if mark.get("type").and_then(Value::as_str) == Some("link")
                        && let Some(href) = mark.pointer("/attrs/href").and_then(Value::as_str)
                    {
                        if let Some((target_id, target_title, _target_url)) = link_rewrites.get(href) {
                            if href.starts_with("compasify-import://wiki/") {
                                replaced_with_embed = Some(json!({
                                    "type": "pageEmbed",
                                    "attrs": { "page_id": target_id, "title": target_title }
                                }));
                                break;
                            }
                        } else if rejected_tokens.contains(href) {
                            strip_marks = true;
                        }
                    }
                }
            }

            if let Some(embed) = replaced_with_embed {
                new_children.push(embed);
                continue;
            }

            if let Some(marks) = child.get_mut("marks").and_then(Value::as_array_mut) {
                if strip_marks {
                    marks.retain(|m| {
                        !(m.get("type").and_then(Value::as_str) == Some("link")
                            && m.pointer("/attrs/href")
                                .and_then(Value::as_str)
                                .is_some_and(|h| rejected_tokens.contains(h)))
                    });
                } else {
                    for mark in marks.iter_mut() {
                        if mark.get("type").and_then(Value::as_str) == Some("link")
                            && let Some(href) = mark.pointer("/attrs/href").and_then(Value::as_str).map(str::to_owned)
                        {
                            if let Some((_, _, target_url)) = link_rewrites.get(&href) {
                                mark["attrs"]["href"] = Value::String(target_url.clone());
                            } else if let Some(asset_url) = asset_urls.get(&href) {
                                mark["attrs"]["href"] = Value::String(asset_url.clone());
                            }
                        }
                    }
                }
            }

            rewrite_doc_placeholders(&mut child, asset_urls, link_rewrites, rejected_tokens);
            new_children.push(child);
        }
        obj.insert("content".to_owned(), Value::Array(new_children));
    }
}

async fn fetch_remote_image_ssrf_safe(raw_url: &str) -> laravel::Result<Result<(String, Vec<u8>), ImportWarning>> {
    if !tiptap::is_safe_url(raw_url) {
        return Err(unprocessable("Remote image URL is not a safe HTTP(S) URL."));
    }
    let validated = SsrfPolicy::strict()
        .validate_http_url_with_dns(raw_url)
        .await
        .map_err(|err| unprocessable(format!("Remote image URL blocked by SSRF policy: {err}")))?;

    let client = SelfHostedHttpClient::build_client(
        &SelfHostedTlsConfig {
            custom_ca_pem: None,
            allow_insecure_tls: false,
            timeout_secs: REMOTE_IMAGE_TIMEOUT_SECS,
        },
        Some(&validated),
    )
    .map_err(|err| laravel::Error::msg(err.to_string()))?;

    let send_fut = client.get(&validated.url).send();
    let mut resp = match tokio::time::timeout(Duration::from_secs(REMOTE_IMAGE_TIMEOUT_SECS), send_fut).await {
        Ok(Ok(r)) => r,
        Ok(Err(err)) => {
            return Ok(Err(ImportWarning {
                code: "remote_image_fetch_failed".to_owned(),
                path: Some(raw_url.to_owned()),
                message: format!("Could not fetch remote image: {err}"),
            }));
        }
        Err(_) => {
            return Ok(Err(ImportWarning {
                code: "remote_image_timeout".to_owned(),
                path: Some(raw_url.to_owned()),
                message: "Remote image fetch timed out after 15 seconds.".to_owned(),
            }));
        }
    };

    if !resp.status().is_success() {
        return Ok(Err(ImportWarning {
            code: "remote_image_http_error".to_owned(),
            path: Some(raw_url.to_owned()),
            message: format!("Remote image returned HTTP {}", resp.status().as_u16()),
        }));
    }

    if let Some(cl) = resp.content_length()
        && cl > MAX_SINGLE_FILE_BYTES as u64
    {
        return Ok(Err(ImportWarning {
            code: "remote_image_too_large".to_owned(),
            path: Some(raw_url.to_owned()),
            message: "Remote image exceeds the 10 MB per-file size limit.".to_owned(),
        }));
    }

    let mut buf = Vec::new();
    loop {
        let next = match tokio::time::timeout(Duration::from_secs(REMOTE_IMAGE_TIMEOUT_SECS), resp.chunk()).await {
            Ok(Ok(Some(chunk))) => chunk,
            Ok(Ok(None)) => break,
            Ok(Err(err)) => {
                return Ok(Err(ImportWarning {
                    code: "remote_image_read_failed".to_owned(),
                    path: Some(raw_url.to_owned()),
                    message: format!("Failed streaming remote image: {err}"),
                }));
            }
            Err(_) => {
                return Ok(Err(ImportWarning {
                    code: "remote_image_timeout".to_owned(),
                    path: Some(raw_url.to_owned()),
                    message: "Remote image stream timed out.".to_owned(),
                }));
            }
        };
        if buf.len() + next.len() > MAX_SINGLE_FILE_BYTES {
            return Ok(Err(ImportWarning {
                code: "remote_image_too_large".to_owned(),
                path: Some(raw_url.to_owned()),
                message: "Remote image exceeds the 10 MB per-file size limit.".to_owned(),
            }));
        }
        buf.extend_from_slice(&next);
    }

    let raw_name = url::Url::parse(raw_url)
        .ok()
        .and_then(|u| u.path_segments().and_then(|mut s| s.next_back()).map(str::to_owned))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "remote-image.png".to_owned());

    Ok(Ok((sanitize_filename_token(&raw_name), buf)))
}

// ---------------------------------------------------------------------------
// Parsing: Markdown, HTML, DOCX, ZIP Directory Tree
// ---------------------------------------------------------------------------

fn parse_import_payload(
    format: SourceFormat,
    filename: &str,
    bytes: &[u8],
    link_ctx: &ImportLinkContext,
) -> laravel::Result<(Vec<ParsedImportPage>, Vec<ImportWarning>)> {
    match format {
        SourceFormat::Markdown => {
            if bytes.len() > MAX_SINGLE_FILE_BYTES {
                return Err(unprocessable("Markdown file exceeds the 10 MB limit."));
            }
            let text = decode_safe_utf8_text(bytes, filename)?;
            let mut res = tiptap::markdown_to_doc(&text, link_ctx);
            let assets = ImportFiles::default().attach("", &mut res.doc, &res.unresolved_links);
            let title = derive_page_title(&res, filename);
            let properties = res.frontmatter.to_properties_value();
            Ok((
                vec![ParsedImportPage {
                    temp_id: "page-0".to_owned(),
                    parent_temp_id: None,
                    source_path: filename.to_owned(),
                    title,
                    icon_emoji: res.frontmatter.icon.clone(),
                    properties,
                    doc: res.doc,
                    unresolved_links: res.unresolved_links,
                    pending_assets: Vec::new(),
                    warnings: assets.warnings,
                }],
                Vec::new(),
            ))
        }
        SourceFormat::Drawio => {
            if bytes.len() > MAX_SINGLE_FILE_BYTES {
                return Err(unprocessable("draw.io file exceeds the 10 MB limit."));
            }
            let xml = drawio::read_file(filename, bytes).map_err(|err| unprocessable(err.message()))?;
            let title = drawio::title_from_filename(filename);
            Ok((
                vec![ParsedImportPage {
                    temp_id: "page-0".to_owned(),
                    parent_temp_id: None,
                    source_path: filename.to_owned(),
                    title: docs::normalize_title(&title),
                    icon_emoji: None,
                    properties: json!({}),
                    doc: json!({ "type": "doc", "content": [drawio::block(&title, &xml), { "type": "paragraph" }] }),
                    unresolved_links: Vec::new(),
                    pending_assets: Vec::new(),
                    warnings: Vec::new(),
                }],
                Vec::new(),
            ))
        }
        SourceFormat::Html => {
            if bytes.len() > MAX_SINGLE_FILE_BYTES {
                return Err(unprocessable("HTML file exceeds the 10 MB limit."));
            }
            let html = decode_safe_utf8_text(bytes, filename)?;
            let mut res = tiptap::html_to_doc(&html, link_ctx);
            let assets = ImportFiles::default().attach("", &mut res.doc, &res.unresolved_links);
            let title = derive_page_title(&res, filename);
            Ok((
                vec![ParsedImportPage {
                    temp_id: "page-0".to_owned(),
                    parent_temp_id: None,
                    source_path: filename.to_owned(),
                    title,
                    icon_emoji: None,
                    properties: json!({}),
                    doc: res.doc,
                    unresolved_links: res.unresolved_links,
                    pending_assets: Vec::new(),
                    warnings: assets.warnings,
                }],
                Vec::new(),
            ))
        }
        SourceFormat::Docx => {
            if bytes.len() > MAX_SINGLE_FILE_BYTES {
                return Err(unprocessable("DOCX file exceeds the 10 MB limit."));
            }
            let page = parse_docx_bytes(bytes, filename, "page-0", None, filename)?;
            Ok((vec![page], Vec::new()))
        }
        SourceFormat::Zip => parse_zip_directory_tree(bytes, link_ctx),
    }
}

fn decode_safe_utf8_text(bytes: &[u8], filename: &str) -> laravel::Result<String> {
    if bytes.contains(&0)
        || bytes.starts_with(b"MZ")
        || bytes.starts_with(b"\x7fELF")
        || bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04])
    {
        return Err(unprocessable(format!(
            "File '{filename}' contains binary data instead of UTF-8 text."
        )));
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| unprocessable(format!("File '{filename}' must be valid UTF-8.")))?;
    Ok(text.strip_prefix('\u{FEFF}').unwrap_or(text).to_owned())
}

fn derive_page_title(res: &MarkdownImportResult, path: &str) -> String {
    res.frontmatter
        .title
        .as_deref()
        .or(res.inferred_title.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(docs::normalize_title)
        .unwrap_or_else(|| title_from_filename(path))
}

fn title_from_filename(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    let stem = base
        .strip_suffix(".markdown")
        .or_else(|| base.strip_suffix(".md"))
        .or_else(|| base.strip_suffix(".html"))
        .or_else(|| base.strip_suffix(".htm"))
        .or_else(|| base.strip_suffix(".docx"))
        .unwrap_or(base)
        .replace(['-', '_'], " ");
    docs::normalize_title(&stem)
}

fn sanitize_filename_token(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() { "file".to_owned() } else { clean }
}

fn unprocessable(msg: impl Into<String>) -> laravel::Error {
    laravel::Error::new(StatusCode::UNPROCESSABLE_ENTITY, std::io::Error::other(msg.into()))
}

fn validate_safe_zip_entry_path(raw: &str) -> laravel::Result<String> {
    if raw.is_empty() || raw.contains('\0') || raw.chars().any(char::is_control) {
        return Err(unprocessable(
            "ZIP archive contains invalid control characters in entry path.",
        ));
    }
    if raw.starts_with('/') || raw.starts_with('\\') || raw.contains('\\') {
        return Err(unprocessable(
            "ZIP archive contains an unsafe absolute or backslash path.",
        ));
    }
    let parts: Vec<&str> = raw.split('/').filter(|s| !s.is_empty()).collect();
    if parts.is_empty() {
        return Err(unprocessable("ZIP archive contains an empty entry path."));
    }
    if let Some(first) = parts.first()
        && first.len() == 2
        && first.as_bytes()[0].is_ascii_alphabetic()
        && first.as_bytes()[1] == b':'
    {
        return Err(unprocessable("ZIP archive contains a forbidden drive-prefixed path."));
    }
    if parts.iter().any(|p| *p == ".." || *p == ".") {
        return Err(unprocessable("ZIP archive contains forbidden path traversal segments."));
    }
    Ok(parts.join("/"))
}

fn is_ignored_zip_entry(path: &str) -> bool {
    path == "__MACOSX"
        || path.starts_with("__MACOSX/")
        || path.split('/').any(|seg| seg == ".DS_Store" || seg == "Thumbs.db")
}

fn read_bounded_zip(zip_bytes: &[u8], strip_wrapper: bool) -> laravel::Result<Vec<(String, Vec<u8>)>> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes))
        .map_err(|_| unprocessable("Invalid or corrupted ZIP archive."))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(unprocessable(format!(
            "ZIP archive exceeds the maximum limit of {MAX_ZIP_ENTRIES} entries."
        )));
    }

    let mut total_uncompressed: usize = 0;
    let mut entries = Vec::new();

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|_| unprocessable("Failed to read entry from ZIP archive."))?;

        if let Some(mode) = file.unix_mode()
            && (mode & 0o170000) == 0o120000
        {
            return Err(unprocessable("ZIP archive contains forbidden symlinks."));
        }

        let raw_name = file.name().to_owned();
        if file.is_dir() || raw_name.ends_with('/') {
            let trimmed = raw_name.trim_end_matches('/');
            if !trimmed.is_empty() {
                let _ = validate_safe_zip_entry_path(trimmed)?;
            }
            continue;
        }

        let clean_path = validate_safe_zip_entry_path(&raw_name)?;
        if is_ignored_zip_entry(&clean_path) {
            continue;
        }

        let declared_size = file.size();
        if declared_size > MAX_SINGLE_FILE_BYTES as u64 {
            return Err(unprocessable("ZIP entry exceeds the 10 MB per-file size limit."));
        }
        let compressed_size = file.compressed_size();
        if file.compression() != zip::CompressionMethod::Stored
            && ((compressed_size == 0 && declared_size > 0)
                || declared_size > compressed_size.saturating_mul(MAX_ZIP_COMPRESSION_RATIO))
        {
            return Err(unprocessable("ZIP entry exceeds safe compression ratio."));
        }

        let mut buf = Vec::with_capacity((declared_size as usize).min(64 * 1024));
        let mut chunk = [0_u8; 8192];
        loop {
            let n = file
                .read(&mut chunk)
                .map_err(|_| unprocessable("Failed to decompress ZIP entry."))?;
            if n == 0 {
                break;
            }
            if buf.len() + n > MAX_SINGLE_FILE_BYTES {
                return Err(unprocessable("ZIP entry exceeds the 10 MB per-file size limit."));
            }
            total_uncompressed = total_uncompressed
                .checked_add(n)
                .ok_or_else(|| unprocessable("ZIP archive exceeds total uncompressed size limit."))?;
            if total_uncompressed > MAX_UNCOMPRESSED_BYTES {
                return Err(unprocessable(
                    "ZIP archive exceeds the 100 MB total uncompressed limit.",
                ));
            }
            buf.extend_from_slice(&chunk[..n]);
        }

        if file.compression() != zip::CompressionMethod::Stored
            && ((compressed_size == 0 && !buf.is_empty())
                || (buf.len() as u64) > compressed_size.saturating_mul(MAX_ZIP_COMPRESSION_RATIO))
        {
            return Err(unprocessable("ZIP entry exceeds safe compression ratio."));
        }

        entries.push((clean_path, buf));
    }

    if strip_wrapper && !entries.is_empty() && entries.iter().all(|(p, _)| p.contains('/')) {
        let first_seg = entries[0].0.split('/').next().unwrap_or("");
        if !first_seg.is_empty()
            && entries
                .iter()
                .all(|(p, _)| p.starts_with(first_seg) && p.as_bytes().get(first_seg.len()) == Some(&b'/'))
        {
            let prefix_len = first_seg.len() + 1;
            entries = entries
                .into_iter()
                .map(|(p, b)| (p[prefix_len..].to_owned(), b))
                .collect();
        }
    }

    Ok(entries)
}

fn join_relative_zip_path(base_dir: &str, rel_path: &str) -> Option<String> {
    let clean_rel = rel_path.split(['?', '#']).next()?.trim().replace('\\', "/");
    if clean_rel.is_empty() || clean_rel.starts_with('/') {
        return None;
    }
    let mut stack: Vec<&str> = if base_dir.is_empty() {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for seg in clean_rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop()?;
            }
            s => stack.push(s),
        }
    }
    Some(stack.join("/"))
}

fn is_supported_doc_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md")
        || lower.ends_with(".markdown")
        || lower.ends_with(".html")
        || lower.ends_with(".htm")
        || lower.ends_with(".docx")
}

fn parse_zip_directory_tree(
    zip_bytes: &[u8],
    link_ctx: &ImportLinkContext,
) -> laravel::Result<(Vec<ParsedImportPage>, Vec<ImportWarning>)> {
    let entries = read_bounded_zip(zip_bytes, true)?;
    let mut files = ImportFiles::new(&entries);

    let mut doc_paths: Vec<String> = entries
        .iter()
        .map(|(p, _)| p.clone())
        .filter(|p| is_supported_doc_path(p))
        .collect();
    doc_paths.sort();

    if doc_paths.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    // Collect all directories ("" for root, "a", "a/b", ...) that contain documents.
    let mut dirs: HashSet<String> = HashSet::new();
    for path in &doc_paths {
        let mut curr = path.as_str();
        while let Some((parent, _)) = curr.rsplit_once('/') {
            dirs.insert(parent.to_owned());
            curr = parent;
        }
    }

    let mut sorted_dirs: Vec<String> = dirs.into_iter().collect();
    sorted_dirs.sort_by(|a, b| {
        let da = a.matches('/').count();
        let db = b.matches('/').count();
        da.cmp(&db).then_with(|| a.cmp(b))
    });

    let mut pages: Vec<ParsedImportPage> = Vec::new();
    let mut dir_to_temp_id: HashMap<String, String> = HashMap::new();
    let mut folder_index_files: HashSet<String> = HashSet::new();
    let mut next_idx: usize = 0;

    // 1. Create folder pages first (top-down by depth)
    for dir in &sorted_dirs {
        let temp_id = format!("page-{next_idx}");
        next_idx += 1;

        let parent_temp_id = dir.rsplit_once('/').and_then(|(p, _)| dir_to_temp_id.get(p).cloned());

        let readme_candidate = find_folder_index_file(dir, &doc_paths);
        let page = if let Some(idx_path) = readme_candidate {
            folder_index_files.insert(idx_path.clone());
            let mut parsed = parse_single_zip_doc(&idx_path, &temp_id, parent_temp_id, link_ctx, &mut files)?;
            if parsed.title.eq_ignore_ascii_case("readme") || parsed.title.eq_ignore_ascii_case("index") {
                parsed.title = title_from_folder(dir);
            }
            parsed
        } else {
            ParsedImportPage {
                temp_id: temp_id.clone(),
                parent_temp_id,
                source_path: format!("{dir}/"),
                title: title_from_folder(dir),
                icon_emoji: None,
                properties: json!({}),
                doc: tiptap::empty_doc(),
                unresolved_links: Vec::new(),
                pending_assets: Vec::new(),
                warnings: Vec::new(),
            }
        };

        dir_to_temp_id.insert(dir.clone(), temp_id);
        pages.push(page);
    }

    // 2. Create leaf document pages (in sorted path order)
    for doc_path in &doc_paths {
        if folder_index_files.contains(doc_path) {
            continue;
        }
        let temp_id = format!("page-{next_idx}");
        next_idx += 1;
        let parent_temp_id = doc_path
            .rsplit_once('/')
            .and_then(|(dir, _)| dir_to_temp_id.get(dir).cloned());
        let parsed = parse_single_zip_doc(doc_path, &temp_id, parent_temp_id, link_ctx, &mut files)?;
        pages.push(parsed);
    }

    // Other files that no document refers to are ignored; a left-out diagram is worth telling the user about.
    let global_warnings = files.unused_diagram_warnings();
    Ok((pages, global_warnings))
}

fn find_folder_index_file(dir: &str, doc_paths: &[String]) -> Option<String> {
    let prefix = format!("{dir}/");
    let mut readme_match: Option<String> = None;
    let mut index_match: Option<String> = None;
    for path in doc_paths {
        if let Some(rest) = path.strip_prefix(&prefix)
            && !rest.contains('/')
        {
            if rest.eq_ignore_ascii_case("readme.md") || rest.eq_ignore_ascii_case("readme.markdown") {
                readme_match = Some(path.clone());
            } else if rest.eq_ignore_ascii_case("index.md") || rest.eq_ignore_ascii_case("index.markdown") {
                index_match = Some(path.clone());
            }
        }
    }
    readme_match.or(index_match)
}

fn title_from_folder(dir: &str) -> String {
    let name = dir.rsplit('/').next().unwrap_or(dir).replace(['-', '_'], " ");
    docs::normalize_title(&name)
}

/// Files uploaded together with the documents, looked up by the relative paths the documents use.
#[derive(Default)]
struct ImportFiles<'a> {
    by_path: HashMap<&'a str, &'a [u8]>,
    by_lower_path: HashMap<String, &'a str>,
    used: HashSet<&'a str>,
}

#[derive(Default)]
struct AttachedAssets {
    pending: Vec<PendingAsset>,
    warnings: Vec<ImportWarning>,
}

impl<'a> ImportFiles<'a> {
    fn new(entries: &'a [(String, Vec<u8>)]) -> Self {
        Self {
            by_path: entries.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect(),
            by_lower_path: entries
                .iter()
                .map(|(p, _)| (p.to_ascii_lowercase(), p.as_str()))
                .collect(),
            used: HashSet::new(),
        }
    }

    fn find(&self, base_dir: &str, rel: &str) -> Option<&'a str> {
        let decoded = decode_percent(rel);
        [rel, decoded.as_str()].into_iter().find_map(|candidate| {
            let path = join_relative_zip_path(base_dir, candidate)?;
            if let Some((key, _)) = self.by_path.get_key_value(path.as_str()) {
                return Some(*key);
            }
            let lower = path.to_ascii_lowercase();
            // Files picked one by one lose their folders, so a file at the top level also matches by name.
            let name = lower.rsplit('/').next().unwrap_or(&lower);
            self.by_lower_path
                .get(&lower)
                .or_else(|| self.by_lower_path.get(name))
                .copied()
        })
    }

    /// Collects the files a document refers to and turns draw.io images into diagram blocks.
    fn attach(&mut self, base_dir: &str, doc: &mut Value, links: &[UnresolvedDocLink]) -> AttachedAssets {
        let mut out = AttachedAssets::default();
        let mut diagrams = HashMap::new();
        for link in links {
            let UnresolvedLinkKind::RelativeAsset {
                path: rel,
                alt,
                is_image,
            } = &link.kind
            else {
                continue;
            };
            let Some(key) = self.find(base_dir, rel) else {
                let rel_path = rel.split(['?', '#']).next().unwrap_or(rel);
                if *is_image || drawio::is_diagram_filename(rel_path) {
                    out.warnings.push(ImportWarning {
                        code: "missing_asset".to_owned(),
                        path: Some(rel.clone()),
                        message: "This file is used by the document but was not included in the import.".to_owned(),
                    });
                }
                continue;
            };
            self.used.insert(key);
            let bytes = self.by_path[key];
            let filename = key.rsplit('/').next().unwrap_or("asset");

            if *is_image && drawio::is_diagram_filename(filename) {
                match drawio::read_file(filename, bytes) {
                    Ok(xml) => {
                        let title = alt.clone().unwrap_or_else(|| drawio::title_from_filename(filename));
                        diagrams.insert(link.placeholder_token.clone(), Diagram { title, xml });
                    }
                    Err(err) => out.warnings.push(ImportWarning {
                        code: "unreadable_diagram".to_owned(),
                        path: Some(key.to_owned()),
                        message: err.message(),
                    }),
                }
                continue;
            }

            match file_storage::inspect_magic_bytes(bytes, filename, UploadPolicy::PageAsset) {
                Ok(_) => out.pending.push(PendingAsset {
                    placeholder_token: link.placeholder_token.clone(),
                    filename: filename.to_owned(),
                    bytes: bytes.to_vec(),
                }),
                Err(reason) => out.warnings.push(ImportWarning {
                    code: "blocked_asset".to_owned(),
                    path: Some(key.to_owned()),
                    message: reason,
                }),
            }
        }
        drawio::embed_images(doc, &diagrams);
        out
    }

    fn unused_diagram_warnings(&self) -> Vec<ImportWarning> {
        let mut unused: Vec<&str> = self
            .by_path
            .keys()
            .copied()
            .filter(|path| drawio::is_diagram_filename(path) && !self.used.contains(path))
            .collect();
        unused.sort_unstable();
        unused
            .into_iter()
            .map(|path| ImportWarning {
                code: "unused_diagram".to_owned(),
                path: Some(path.to_owned()),
                message: "No document refers to this diagram, so it was not imported.".to_owned(),
            })
            .collect()
    }
}

fn decode_percent(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let code = (bytes[i] == b'%')
            .then(|| raw.get(i + 1..i + 3))
            .flatten()
            .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

fn parse_single_zip_doc(
    path: &str,
    temp_id: &str,
    parent_temp_id: Option<String>,
    link_ctx: &ImportLinkContext,
    files: &mut ImportFiles<'_>,
) -> laravel::Result<ParsedImportPage> {
    let bytes = files.by_path[path];
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".docx") {
        return parse_docx_bytes(bytes, path, temp_id, parent_temp_id, path);
    }

    let text = decode_safe_utf8_text(bytes, path)?;
    let (mut res, is_markdown) = if lower.ends_with(".html") || lower.ends_with(".htm") {
        (tiptap::html_to_doc(&text, link_ctx), false)
    } else {
        (tiptap::markdown_to_doc(&text, link_ctx), true)
    };
    let properties = if is_markdown {
        res.frontmatter.to_properties_value()
    } else {
        json!({})
    };
    let title = derive_page_title(&res, path);
    let base_dir = path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");

    let assets = files.attach(base_dir, &mut res.doc, &res.unresolved_links);

    Ok(ParsedImportPage {
        temp_id: temp_id.to_owned(),
        parent_temp_id,
        source_path: path.to_owned(),
        title,
        icon_emoji: res.frontmatter.icon,
        properties,
        doc: res.doc,
        unresolved_links: res.unresolved_links,
        pending_assets: assets.pending,
        warnings: assets.warnings,
    })
}

// ---------------------------------------------------------------------------
// DOCX Parser (zip + quick-xml with MAX_XML_DEPTH = 64, MAX_XML_NODES = 100_000)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct DocxRel {
    target: String,
    is_external: bool,
}

fn parse_docx_bytes(
    bytes: &[u8],
    source_path: &str,
    temp_id: &str,
    parent_temp_id: Option<String>,
    filename: &str,
) -> laravel::Result<ParsedImportPage> {
    if !bytes.starts_with(&[0x50, 0x4B, 0x03, 0x04]) && !bytes.starts_with(&[0x50, 0x4B, 0x05, 0x06]) {
        return Err(unprocessable("Uploaded .docx file has invalid ZIP/DOCX signature."));
    }
    let entries = read_bounded_zip(bytes, false)?;
    let entry_map: HashMap<String, Vec<u8>> = entries.into_iter().collect();

    if !entry_map.contains_key("[Content_Types].xml") || !entry_map.contains_key("word/document.xml") {
        return Err(unprocessable(
            "Invalid .docx archive: missing [Content_Types].xml or word/document.xml.",
        ));
    }

    let rels = if let Some(rels_bytes) = entry_map.get("word/_rels/document.xml.rels") {
        let rels_xml = std::str::from_utf8(rels_bytes)
            .map_err(|_| unprocessable("Invalid UTF-8 in word/_rels/document.xml.rels."))?;
        parse_docx_rels(rels_xml)?
    } else {
        HashMap::new()
    };

    let numbered_ids = if let Some(num_bytes) = entry_map.get("word/numbering.xml") {
        std::str::from_utf8(num_bytes)
            .ok()
            .and_then(|xml| parse_docx_numbering(xml).ok())
            .unwrap_or_default()
    } else {
        HashMap::new()
    };

    let doc_bytes = entry_map
        .get("word/document.xml")
        .ok_or_else(|| unprocessable("Missing word/document.xml."))?;
    let doc_xml = std::str::from_utf8(doc_bytes).map_err(|_| unprocessable("Invalid UTF-8 in word/document.xml."))?;

    let (blocks, inferred_title, asset_rids) = parse_docx_document_xml(doc_xml, &rels, &numbered_ids)?;

    let mut pending_assets = Vec::new();
    let mut unresolved_links = Vec::new();
    let mut warnings = Vec::new();

    for (token, rid) in asset_rids {
        if let Some(rel) = rels.get(&rid)
            && !rel.is_external
        {
            let media_path = if rel.target.starts_with("word/") {
                rel.target.clone()
            } else {
                format!("word/{}", rel.target.trim_start_matches('/'))
            };
            if let Some(media_bytes) = entry_map.get(&media_path) {
                let fname = media_path.rsplit('/').next().unwrap_or("image.png").to_owned();
                match file_storage::inspect_magic_bytes(media_bytes, &fname, UploadPolicy::PageAsset) {
                    Ok(_) => {
                        unresolved_links.push(UnresolvedDocLink {
                            placeholder_token: token.clone(),
                            kind: UnresolvedLinkKind::RelativeAsset {
                                path: media_path,
                                alt: Some(fname.clone()),
                                is_image: true,
                            },
                        });
                        pending_assets.push(PendingAsset {
                            placeholder_token: token,
                            filename: fname,
                            bytes: media_bytes.clone(),
                        });
                    }
                    Err(reason) => {
                        warnings.push(ImportWarning {
                            code: "blocked_asset".to_owned(),
                            path: Some(media_path),
                            message: reason,
                        });
                    }
                }
            }
        }
    }

    // Keep `compasify-import://asset/...` placeholders intact here so Pass 2 can rewrite them
    // to `/docs/{id}/assets/{aid}` before running `tiptap::sanitize_doc_for_page`.
    let doc = json!({
        "type": "doc",
        "content": if blocks.is_empty() { vec![json!({ "type": "paragraph" })] } else { blocks }
    });
    let title = inferred_title
        .filter(|t| !t.trim().is_empty())
        .map(|t| docs::normalize_title(&t))
        .unwrap_or_else(|| title_from_filename(filename));

    Ok(ParsedImportPage {
        temp_id: temp_id.to_owned(),
        parent_temp_id,
        source_path: source_path.to_owned(),
        title,
        icon_emoji: None,
        properties: json!({}),
        doc,
        unresolved_links,
        pending_assets,
        warnings,
    })
}

fn parse_docx_rels(xml: &str) -> laravel::Result<HashMap<String, DocxRel>> {
    let mut reader = Reader::from_str(xml);
    let mut depth: usize = 0;
    let mut nodes: usize = 0;
    let mut map = HashMap::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                nodes += 1;
                if depth > MAX_XML_DEPTH || nodes > MAX_XML_NODES {
                    return Err(unprocessable("DOCX relationships XML exceeds depth or node limits."));
                }
                if e.local_name().as_ref() == "Relationship" {
                    collect_docx_rel(&e, &mut map);
                }
            }
            Ok(Event::Empty(e)) => {
                nodes += 1;
                if nodes > MAX_XML_NODES {
                    return Err(unprocessable("DOCX relationships XML exceeds node limits."));
                }
                if e.local_name().as_ref() == "Relationship" {
                    collect_docx_rel(&e, &mut map);
                }
            }
            Ok(Event::End(_)) => {
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(unprocessable("Malformed DOCX relationships XML.")),
            _ => {}
        }
    }
    Ok(map)
}

fn collect_docx_rel(e: &quick_xml::events::BytesStart<'_>, map: &mut HashMap<String, DocxRel>) {
    let mut id = None;
    let mut target = None;
    let mut is_external = false;
    for attr in e.attributes().flatten() {
        let key = attr.key.as_ref();
        let val = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map(|v| v.into_owned())
            .unwrap_or_default();
        match key {
            "Id" => id = Some(val),
            "Target" => target = Some(val),
            "TargetMode" => is_external = val.eq_ignore_ascii_case("External"),
            _ => {}
        }
    }
    if let (Some(id), Some(target)) = (id, target) {
        map.insert(id, DocxRel { target, is_external });
    }
}

fn parse_docx_numbering(xml: &str) -> laravel::Result<HashMap<String, bool>> {
    let mut reader = Reader::from_str(xml);
    let mut depth: usize = 0;
    let mut nodes: usize = 0;
    let mut abs_ordered: HashMap<String, bool> = HashMap::new();
    let mut num_to_abs: HashMap<String, String> = HashMap::new();
    let mut curr_abs_id: Option<String> = None;
    let mut curr_num_id: Option<String> = None;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                nodes += 1;
                if depth > MAX_XML_DEPTH || nodes > MAX_XML_NODES {
                    return Err(unprocessable("DOCX numbering XML exceeds limits."));
                }
                match e.local_name().as_ref() {
                    "abstractNum" => {
                        curr_abs_id = attr_val(&e, "abstractNumId");
                    }
                    "num" => {
                        curr_num_id = attr_val(&e, "numId");
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                nodes += 1;
                if nodes > MAX_XML_NODES {
                    return Err(unprocessable("DOCX numbering XML exceeds limits."));
                }
                match e.local_name().as_ref() {
                    "numFmt" => {
                        if let Some(ref abs_id) = curr_abs_id
                            && let Some(val) = attr_val(&e, "val")
                        {
                            let is_ord = val != "bullet";
                            abs_ordered.entry(abs_id.clone()).or_insert(is_ord);
                        }
                    }
                    "abstractNumId" => {
                        if let Some(ref num_id) = curr_num_id
                            && let Some(val) = attr_val(&e, "val")
                        {
                            num_to_abs.insert(num_id.clone(), val);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                match e.local_name().as_ref() {
                    "abstractNum" => curr_abs_id = None,
                    "num" => curr_num_id = None,
                    _ => {}
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }

    let mut out = HashMap::new();
    for (num_id, abs_id) in num_to_abs {
        out.insert(num_id, abs_ordered.get(&abs_id).copied().unwrap_or(false));
    }
    Ok(out)
}

fn attr_val(e: &quick_xml::events::BytesStart<'_>, local_key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == local_key)
        .and_then(|a| a.normalized_value(XmlVersion::Implicit1_0).ok())
        .map(|v| v.into_owned())
}

fn parse_docx_document_xml(
    xml: &str,
    rels: &HashMap<String, DocxRel>,
    numbered_ids: &HashMap<String, bool>,
) -> laravel::Result<(Vec<Value>, Option<String>, Vec<(String, String)>)> {
    #[derive(Clone, Default)]
    struct RunStyle {
        bold: bool,
        italic: bool,
        strike: bool,
        underline: bool,
        code: bool,
    }

    #[derive(Clone)]
    struct ParaState {
        heading_level: Option<u8>,
        num_id: Option<String>,
        inlines: Vec<Value>,
    }

    struct TableState {
        rows: Vec<Value>,
        curr_row_cells: Option<Vec<Value>>,
        curr_cell_blocks: Option<Vec<Value>>,
        curr_cell_colspan: u64,
        is_header_row: bool,
    }

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut depth: usize = 0;
    let mut nodes: usize = 0;

    let mut top_blocks: Vec<Value> = Vec::new();
    let mut inferred_title: Option<String> = None;
    let mut asset_rids: Vec<(String, String)> = Vec::new();

    // Pending list grouping at top level
    let mut active_list: Option<(bool, Vec<Value>)> = None;
    let mut table_stack: Vec<TableState> = Vec::new();
    let mut curr_para: Option<ParaState> = None;
    let mut in_p_pr = false;
    let mut in_num_pr = false;
    let mut in_r = false;
    let mut in_r_pr = false;
    let mut in_t = false;
    let mut run_style = RunStyle::default();
    let mut run_text = String::new();
    let mut hyperlink_href: Option<String> = None;

    let flush_active_list = |list: &mut Option<(bool, Vec<Value>)>, out: &mut Vec<Value>| {
        if let Some((ordered, items)) = list.take()
            && !items.is_empty()
        {
            if ordered {
                out.push(json!({ "type": "orderedList", "attrs": { "start": 1 }, "content": items }));
            } else {
                out.push(json!({ "type": "bulletList", "content": items }));
            }
        }
    };

    let flush_run = |text: &mut String, style: &RunStyle, href: Option<&str>, para: &mut Option<ParaState>| {
        if text.is_empty() {
            return;
        }
        let t = std::mem::take(text);
        if let Some(p) = para.as_mut() {
            let mut marks = Vec::new();
            if style.bold {
                marks.push(json!({ "type": "bold" }));
            }
            if style.italic {
                marks.push(json!({ "type": "italic" }));
            }
            if style.strike {
                marks.push(json!({ "type": "strike" }));
            }
            if style.underline {
                marks.push(json!({ "type": "underline" }));
            }
            if style.code {
                marks.push(json!({ "type": "code" }));
            }
            if let Some(h) = href {
                marks.push(json!({ "type": "link", "attrs": { "href": h } }));
            }
            if marks.is_empty() {
                p.inlines.push(json!({ "type": "text", "text": t }));
            } else {
                p.inlines.push(json!({ "type": "text", "text": t, "marks": marks }));
            }
        }
    };

    let push_finished_para = |p: ParaState,
                              inferred_title: &mut Option<String>,
                              active_list: &mut Option<(bool, Vec<Value>)>,
                              table_stack: &mut Vec<TableState>,
                              top_blocks: &mut Vec<Value>| {
        let block = if let Some(lvl) = p.heading_level {
            let mut node = json!({ "type": "heading", "attrs": { "level": lvl } });
            if !p.inlines.is_empty() {
                node["content"] = Value::Array(p.inlines);
            }
            if lvl == 1 && inferred_title.is_none() {
                let plain = tiptap::extract_text(&node);
                if !plain.trim().is_empty() {
                    *inferred_title = Some(plain.trim().to_owned());
                }
            }
            node
        } else if p.inlines.is_empty() {
            json!({ "type": "paragraph" })
        } else {
            json!({ "type": "paragraph", "content": p.inlines })
        };

        if let Some(tbl) = table_stack.last_mut()
            && let Some(cell_blocks) = tbl.curr_cell_blocks.as_mut()
        {
            cell_blocks.push(block);
            return;
        }

        if let Some(num_id) = p.num_id {
            let ordered = numbered_ids.get(&num_id).copied().unwrap_or(false);
            let list_item = json!({ "type": "listItem", "content": [block] });
            match active_list {
                Some((curr_ord, items)) if *curr_ord == ordered => {
                    items.push(list_item);
                }
                _ => {
                    flush_active_list(active_list, top_blocks);
                    *active_list = Some((ordered, vec![list_item]));
                }
            }
        } else {
            flush_active_list(active_list, top_blocks);
            top_blocks.push(block);
        }
    };

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                nodes += 1;
                if depth > MAX_XML_DEPTH || nodes > MAX_XML_NODES {
                    return Err(unprocessable(
                        "DOCX word/document.xml exceeds XML depth or node limits.",
                    ));
                }
                match e.local_name().as_ref() {
                    "tbl" => {
                        flush_active_list(&mut active_list, &mut top_blocks);
                        table_stack.push(TableState {
                            rows: Vec::new(),
                            curr_row_cells: None,
                            curr_cell_blocks: None,
                            curr_cell_colspan: 1,
                            is_header_row: false,
                        });
                    }
                    "tr" => {
                        if let Some(tbl) = table_stack.last_mut() {
                            tbl.curr_row_cells = Some(Vec::new());
                            tbl.is_header_row = tbl.rows.is_empty();
                        }
                    }
                    "tc" => {
                        if let Some(tbl) = table_stack.last_mut() {
                            tbl.curr_cell_blocks = Some(Vec::new());
                            tbl.curr_cell_colspan = 1;
                        }
                    }
                    "p" => {
                        curr_para = Some(ParaState {
                            heading_level: None,
                            num_id: None,
                            inlines: Vec::new(),
                        });
                    }
                    "pPr" if curr_para.is_some() && !in_r => {
                        in_p_pr = true;
                    }
                    "numPr" if in_p_pr => {
                        in_num_pr = true;
                    }
                    "hyperlink" if curr_para.is_some() => {
                        if let Some(rid) = attr_val(&e, "id")
                            && let Some(rel) = rels.get(&rid)
                            && rel.is_external
                            && tiptap::is_safe_url(&rel.target)
                        {
                            hyperlink_href = Some(rel.target.clone());
                        }
                    }
                    "r" if curr_para.is_some() => {
                        in_r = true;
                        run_style = RunStyle::default();
                        run_text.clear();
                    }
                    "rPr" if in_r => {
                        in_r_pr = true;
                    }
                    "t" | "instrText" if in_r => {
                        in_t = true;
                    }
                    "blip" => {
                        if let Some(rid) = attr_val(&e, "embed").or_else(|| attr_val(&e, "link")) {
                            flush_run(&mut run_text, &run_style, hyperlink_href.as_deref(), &mut curr_para);
                            if let Some(p) = curr_para.as_mut() {
                                let token = format!("compasify-import://asset/{}", asset_rids.len());
                                asset_rids.push((token.clone(), rid));
                                p.inlines.push(json!({ "type": "image", "attrs": { "src": token } }));
                            }
                        }
                    }
                    "imagedata" => {
                        if let Some(rid) = attr_val(&e, "id") {
                            flush_run(&mut run_text, &run_style, hyperlink_href.as_deref(), &mut curr_para);
                            if let Some(p) = curr_para.as_mut() {
                                let token = format!("compasify-import://asset/{}", asset_rids.len());
                                asset_rids.push((token.clone(), rid));
                                p.inlines.push(json!({ "type": "image", "attrs": { "src": token } }));
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                nodes += 1;
                if nodes > MAX_XML_NODES {
                    return Err(unprocessable("DOCX word/document.xml exceeds XML node limits."));
                }
                let local = e.local_name();
                match local.as_ref() {
                    "pStyle" if in_p_pr => {
                        if let Some(val) = attr_val(&e, "val")
                            && let Some(p) = curr_para.as_mut()
                        {
                            let lower = val.to_ascii_lowercase();
                            if lower == "title" {
                                p.heading_level = Some(1);
                            } else if let Some(lvl_str) = lower.strip_prefix("heading")
                                && let Ok(lvl) = lvl_str.trim().parse::<u8>()
                            {
                                p.heading_level = Some(lvl.clamp(1, 6));
                            }
                        }
                    }
                    "numId" if in_num_pr => {
                        if let Some(val) = attr_val(&e, "val")
                            && val != "0"
                            && let Some(p) = curr_para.as_mut()
                        {
                            p.num_id = Some(val);
                        }
                    }
                    "tblHeader" => {
                        if let Some(tbl) = table_stack.last_mut() {
                            tbl.is_header_row = true;
                        }
                    }
                    "gridSpan" => {
                        if let Some(tbl) = table_stack.last_mut()
                            && let Some(val) = attr_val(&e, "val").and_then(|s| s.parse::<u64>().ok())
                        {
                            tbl.curr_cell_colspan = val.clamp(1, 32);
                        }
                    }
                    "b" | "bCs" if in_r_pr => {
                        if attr_val(&e, "val").as_deref() != Some("0") {
                            run_style.bold = true;
                        }
                    }
                    "i" | "iCs" if in_r_pr => {
                        if attr_val(&e, "val").as_deref() != Some("0") {
                            run_style.italic = true;
                        }
                    }
                    "strike" | "dstrike" if in_r_pr => {
                        if attr_val(&e, "val").as_deref() != Some("0") {
                            run_style.strike = true;
                        }
                    }
                    "u" if in_r_pr => {
                        if attr_val(&e, "val").as_deref() != Some("none") {
                            run_style.underline = true;
                        }
                    }
                    "rStyle" if in_r_pr => {
                        if let Some(val) = attr_val(&e, "val")
                            && val.to_ascii_lowercase().contains("code")
                        {
                            run_style.code = true;
                        }
                    }
                    "rFonts" if in_r_pr => {
                        if let Some(font) = attr_val(&e, "ascii").or_else(|| attr_val(&e, "hAnsi")) {
                            let lf = font.to_ascii_lowercase();
                            if lf.contains("mono") || lf.contains("courier") || lf.contains("consolas") {
                                run_style.code = true;
                            }
                        }
                    }
                    "br" if in_r => {
                        flush_run(&mut run_text, &run_style, hyperlink_href.as_deref(), &mut curr_para);
                        if let Some(p) = curr_para.as_mut() {
                            p.inlines.push(json!({ "type": "hardBreak" }));
                        }
                    }
                    "tab" if in_r => {
                        run_text.push_str("    ");
                    }
                    "blip" => {
                        if let Some(rid) = attr_val(&e, "embed").or_else(|| attr_val(&e, "link")) {
                            flush_run(&mut run_text, &run_style, hyperlink_href.as_deref(), &mut curr_para);
                            if let Some(p) = curr_para.as_mut() {
                                let token = format!("compasify-import://asset/{}", asset_rids.len());
                                asset_rids.push((token.clone(), rid));
                                p.inlines.push(json!({ "type": "image", "attrs": { "src": token } }));
                            }
                        }
                    }
                    "imagedata" => {
                        if let Some(rid) = attr_val(&e, "id") {
                            flush_run(&mut run_text, &run_style, hyperlink_href.as_deref(), &mut curr_para);
                            if let Some(p) = curr_para.as_mut() {
                                let token = format!("compasify-import://asset/{}", asset_rids.len());
                                asset_rids.push((token.clone(), rid));
                                p.inlines.push(json!({ "type": "image", "attrs": { "src": token } }));
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                if in_t && in_r {
                    run_text.push_str(e.xml_content(XmlVersion::Implicit1_0).as_ref());
                }
            }
            Ok(Event::GeneralRef(e)) => {
                if in_t && in_r {
                    if let Ok(Some(ch)) = e.resolve_char_ref() {
                        run_text.push(ch);
                    } else if let Some(rep) = resolve_predefined_entity(e.as_ref()) {
                        run_text.push_str(rep);
                    } else {
                        run_text.push('&');
                        run_text.push_str(e.as_ref());
                        run_text.push(';');
                    }
                }
            }
            Ok(Event::End(e)) => {
                match e.local_name().as_ref() {
                    "t" | "instrText" => in_t = false,
                    "rPr" => in_r_pr = false,
                    "r" => {
                        flush_run(&mut run_text, &run_style, hyperlink_href.as_deref(), &mut curr_para);
                        in_r = false;
                    }
                    "hyperlink" => hyperlink_href = None,
                    "numPr" => in_num_pr = false,
                    "pPr" => in_p_pr = false,
                    "p" => {
                        if let Some(p) = curr_para.take() {
                            push_finished_para(
                                p,
                                &mut inferred_title,
                                &mut active_list,
                                &mut table_stack,
                                &mut top_blocks,
                            );
                        }
                    }
                    "tc" => {
                        if let Some(tbl) = table_stack.last_mut()
                            && let Some(mut blocks) = tbl.curr_cell_blocks.take()
                        {
                            if blocks.is_empty() {
                                blocks.push(json!({ "type": "paragraph" }));
                            }
                            let cell_type = if tbl.is_header_row { "tableHeader" } else { "tableCell" };
                            let mut cell = json!({ "type": cell_type, "content": blocks });
                            if tbl.curr_cell_colspan > 1 {
                                cell["attrs"] = json!({ "colspan": tbl.curr_cell_colspan });
                            }
                            if let Some(row_cells) = tbl.curr_row_cells.as_mut() {
                                row_cells.push(cell);
                            }
                        }
                    }
                    "tr" => {
                        if let Some(tbl) = table_stack.last_mut()
                            && let Some(cells) = tbl.curr_row_cells.take()
                            && !cells.is_empty()
                        {
                            tbl.rows.push(json!({ "type": "tableRow", "content": cells }));
                        }
                    }
                    "tbl" => {
                        if let Some(tbl) = table_stack.pop()
                            && !tbl.rows.is_empty()
                        {
                            let table_node = json!({ "type": "table", "content": tbl.rows });
                            if let Some(parent_tbl) = table_stack.last_mut()
                                && let Some(cell_blocks) = parent_tbl.curr_cell_blocks.as_mut()
                            {
                                cell_blocks.push(table_node);
                            } else {
                                top_blocks.push(table_node);
                            }
                        }
                    }
                    _ => {}
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(unprocessable("Malformed DOCX word/document.xml.")),
            _ => {}
        }
    }

    flush_active_list(&mut active_list, &mut top_blocks);
    Ok((top_blocks, inferred_title, asset_rids))
}
