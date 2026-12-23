use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

use integration_confluence::{
    ConfluenceAttachmentRef, ConfluenceClient, ConfluenceFileRef, ConfluencePageDetail, ConfluenceReadRestrictions,
    ConfluenceUser, ConversionResources, ConvertedConfluenceDoc, ResolvedFile, ResolvedMention, attachment_placeholder,
    confluence_storage_to_doc, confluence_storage_to_doc_with,
};
use integration_sdk::{PluginContext, SdkError};
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage::Disk;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::confluence_people::{PageReaders, PeopleDirectory};
use super::confluence_report::{ImportOptions, ImportReport};
use crate::jobs::ImportConfluenceSpace;
use crate::models::{ConfluenceImportBatch, ConfluenceInstance, ImportedDocDraft, Project, ProjectPolicy, User};
use crate::services::enterprise_integrations::ConfluenceService;
use crate::services::file_storage::{self, UploadPolicy};

/// Guards against a listing that never ends; no space we know of comes close.
pub const MAX_IMPORT_PAGES: usize = 20_000;
const PAGES_PER_REQUEST: usize = 25;
/// One queue run works this long, then hands over to a fresh one so it stays under the job timeout.
const RUN_BUDGET: Duration = Duration::from_secs(240);
/// Time one page may spend downloading files before the rest are reported as not imported.
const PAGE_FILE_BUDGET: Duration = Duration::from_secs(300);
const CONFLUENCE_TIMEOUT_SECS: u64 = 60;
const MAX_ATTEMPTS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Finished,
    /// Work remains, but this run used up its time.
    Paused,
}

#[derive(db::FromRow)]
struct IdRow {
    #[allow(dead_code, reason = "only the presence of a row matters")]
    id: i64,
}

/// File staged next to a draft, or listed only to say it could not be brought over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedFile {
    pub filename: String,
    pub staged: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DraftComment {
    pub id: String,
    pub parent_id: Option<String>,
    pub author_id: Option<u64>,
    pub author_name: Option<String>,
    pub created_at: Option<String>,
    pub body: Value,
    pub quoted_text: Option<String>,
    pub is_resolved: bool,
}

/// Everything about a Confluence page besides its text, kept until the draft becomes a Docs page.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DraftMetadata {
    pub fingerprint: String,
    pub author_id: Option<u64>,
    pub author_name: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub labels: Vec<String>,
    pub comments: Vec<DraftComment>,
    pub reader_user_ids: Vec<u64>,
    pub reader_group_ids: Vec<u64>,
}

/// Creates the batch and queues its first run.
pub async fn start_space_import(
    user: &User,
    project: &Project,
    inst: &ConfluenceInstance,
    space_key: &str,
    options: ImportOptions,
) -> laravel::Result<ConfluenceImportBatch> {
    let settings = file_storage::resolve_settings().await?;
    let (disk_name, _) = file_storage::active_disk(&settings)?;
    let batch = create!(ConfluenceImportBatch {
        organization_id: project.organization_id,
        project_id: project.id,
        confluence_instance_id: Some(inst.id),
        space_key,
        started_by: user.id,
        status: "queued",
        pages_imported: 0,
        storage_disk: &disk_name,
        options_json: serde_json::to_value(&options)?,
        report_json: serde_json::to_value(ImportReport::default())?,
    })
    .await?;
    dispatch(batch.id).await?;
    ConfluenceImportBatch::find_or_fail(batch.id).await
}

/// Confirms the space can be read before anything is queued, so a typo fails right away.
pub async fn check_space(inst: &ConfluenceInstance, space_key: &str) -> laravel::Result<()> {
    let ctx = ConfluenceService::build_context(inst)?;
    ConfluenceClient::new()
        .list_space_pages(&ctx, space_key, 1, 0)
        .await
        .map(drop)
        .map_err(|err| laravel::Error::msg(err.to_string()))
}

/// Queues the next run of a batch.
pub async fn dispatch(batch_id: u64) -> laravel::Result<()> {
    ImportConfluenceSpace { batch_id }.dispatch().await?;
    Ok(())
}

/// Adds the pages of an already imported batch to Docs in the background.
pub async fn start_promotion(
    actor: &User,
    batch: &ConfluenceImportBatch,
    mut options: ImportOptions,
) -> laravel::Result<ConfluenceImportBatch> {
    options.auto_promote = true;
    options.is_fetched = true;
    options.promoted_by = Some(actor.id);
    let mut report = ImportReport::from_value(&batch.report_json);
    report.reset_promotion();
    let options = serde_json::to_value(&options)?;
    let report = serde_json::to_value(&report)?;
    let id = batch.id as i64;
    let claimed = db::transaction(async |_| {
        let claimed = db::query!(
            "UPDATE confluence_import_batches
             SET status = 'promoting', options_json = {options}, report_json = {report}, pages_promoted = 0,
                 error_message = NULL, lease_until = NULL, finished_at = NULL, updated_at = NOW()
             WHERE id = {id} AND status IN ('completed', 'failed')
             RETURNING id"
        )
        .update_returning_as::<IdRow>()
        .await?;
        if claimed.is_some() {
            db::query!("UPDATE imported_doc_drafts SET promotion_status = 'pending' WHERE batch_id = {id}")
                .update()
                .await?;
        }
        Ok(claimed.is_some())
    })
    .await?;
    if claimed {
        dispatch(batch.id).await?;
    }
    ConfluenceImportBatch::find_or_fail(batch.id).await
}

/// Every page has been read, so only adding them to Docs can be left.
pub fn is_fetched(batch: &ConfluenceImportBatch) -> bool {
    serde_json::from_value::<ImportOptions>(batch.options_json.clone()).is_ok_and(|options| options.is_fetched)
}

/// Continues a batch that failed or whose worker disappeared. Returns `false` while it is still running.
pub async fn resume(batch_id: u64) -> laravel::Result<bool> {
    let id = batch_id as i64;
    let resumed = db::query!(
        "UPDATE confluence_import_batches
         SET status = CASE WHEN COALESCE((options_json->>'is_fetched')::boolean, FALSE)
                           THEN 'promoting' ELSE 'queued' END,
             error_message = NULL, lease_until = NULL, finished_at = NULL, updated_at = NOW()
         WHERE id = {id}
           AND (status = 'failed'
                OR (status IN ('queued', 'running', 'promoting') AND updated_at < NOW() - INTERVAL '2 minutes'
                    AND (lease_until IS NULL OR lease_until < NOW())))
         RETURNING id"
    )
    .update_returning_as::<IdRow>()
    .await?;
    if resumed.is_none() {
        return Ok(false);
    }
    dispatch(batch_id).await?;
    Ok(true)
}

/// Runs a batch until it finishes or the time for one queue run is used up. Progress is saved after
/// every page, so a failed or interrupted batch continues where it stopped.
pub async fn run(batch_id: u64) -> laravel::Result<()> {
    let id = batch_id as i64;
    let claimed = db::query!(
        "UPDATE confluence_import_batches
         SET status = CASE WHEN status = 'queued' THEN 'running' ELSE status END,
             lease_until = NOW() + INTERVAL '20 minutes', started_at = COALESCE(started_at, NOW()), updated_at = NOW()
         WHERE id = {id} AND status IN ('queued', 'running', 'promoting')
           AND (lease_until IS NULL OR lease_until < NOW())
         RETURNING id"
    )
    .update_returning_as::<IdRow>()
    .await?;
    if claimed.is_none() {
        return Ok(());
    }

    let outcome = match Box::pin(run_steps(batch_id)).await {
        Ok(Step::Finished) => return Ok(()),
        Ok(Step::Paused) => {
            db::query!("UPDATE confluence_import_batches SET lease_until = NULL, updated_at = NOW() WHERE id = {id}")
                .update()
                .await?;
            dispatch(batch_id).await
        }
        Err(err) => Err(err),
    };
    if let Err(err) = outcome {
        let message: String = err.to_string().chars().take(1000).collect();
        db::query!(
            "UPDATE confluence_import_batches
             SET status = 'failed', error_message = {message}, lease_until = NULL, finished_at = NOW(),
                 updated_at = NOW()
             WHERE id = {id}"
        )
        .update()
        .await?;
        return Err(err);
    }
    Ok(())
}

async fn run_steps(batch_id: u64) -> laravel::Result<Step> {
    let started = Instant::now();
    let mut batch = ConfluenceImportBatch::find_or_fail(batch_id).await?;
    let project = Project::find_or_fail(batch.project_id).await?;
    let mut options: ImportOptions = serde_json::from_value(batch.options_json.clone()).unwrap_or_default();
    let mut report = ImportReport::from_value(&batch.report_json);
    let actor = User::find_or_fail(options.promoted_by.unwrap_or(batch.started_by)).await?;

    if !options.is_fetched {
        if !actor.can(ProjectPolicy::administer, &project).await? {
            return Err(laravel::Error::msg(
                "The person who started this import can no longer manage the project.",
            ));
        }
        let step = fetch_pages(&actor, &project, &mut batch, &options, &mut report, started).await?;
        if step == Step::Paused {
            return Ok(Step::Paused);
        }
        options.is_fetched = true;
        update!(batch {
            options_json: serde_json::to_value(&options)?,
            report_json: serde_json::to_value(&report)?,
            status: if options.auto_promote { "promoting" } else { "completed" },
        })
        .await?;
    }

    if options.auto_promote {
        let deadline = started + RUN_BUDGET;
        let step =
            super::docs_confluence::promote_pending(&actor, &project, &mut batch, &options, &mut report, deadline)
                .await?;
        if step == Step::Paused {
            return Ok(Step::Paused);
        }
    }

    update!(batch {
        status: "completed",
        report_json: serde_json::to_value(&report)?,
        lease_until: None::<laravel::time::Timestamp>,
        finished_at: Some(laravel::now()),
    })
    .await?;
    Ok(Step::Finished)
}

pub(super) async fn renew_lease(batch_id: u64) -> laravel::Result<()> {
    let id = batch_id as i64;
    db::query!(
        "UPDATE confluence_import_batches
         SET lease_until = NOW() + INTERVAL '20 minutes', updated_at = NOW()
         WHERE id = {id}"
    )
    .update()
    .await?;
    Ok(())
}

/// Retries a read a few times: one dropped connection should not end an import of thousands of pages.
macro_rules! with_retries {
    ($request:expr) => {{
        let mut attempt = 1;
        loop {
            match $request.await {
                Err(SdkError::Transport(_)) if attempt < MAX_ATTEMPTS => {
                    tokio::time::sleep(Duration::from_millis(500 * attempt as u64)).await;
                    attempt += 1;
                }
                outcome => break outcome,
            }
        }
    }};
}

async fn fetch_pages(
    actor: &User,
    project: &Project,
    batch: &mut ConfluenceImportBatch,
    options: &ImportOptions,
    report: &mut ImportReport,
    started: Instant,
) -> laravel::Result<Step> {
    let instance_id = batch
        .confluence_instance_id
        .ok_or_else(|| laravel::Error::msg("The Confluence connection of this import no longer exists."))?;
    let inst = ConfluenceInstance::find_or_fail(instance_id).await?;
    let mut ctx = ConfluenceService::build_context(&inst)?;
    ctx.tls.timeout_secs = CONFLUENCE_TIMEOUT_SECS;
    let limit = options.limit.unwrap_or(MAX_IMPORT_PAGES).clamp(1, MAX_IMPORT_PAGES);
    let base_url = inst.base_url.trim().trim_end_matches('/').to_owned();
    let mut source = SpaceSource {
        client: ConfluenceClient::new(),
        ctx,
        base_url,
        space_key: batch.space_key.clone(),
        restrictions: HashMap::new(),
        users: HashMap::new(),
        people: PeopleDirectory::new(project.organization_id),
        stage: FileStage::open(batch).await?,
        vietnamese: options.vietnamese,
    };

    if batch.total_pages.is_none()
        && let Ok(Some(total)) = source.client.count_space_pages(&source.ctx, &batch.space_key).await
    {
        let total = i32::try_from(total.min(limit as u64)).unwrap_or(i32::MAX);
        update!(batch {
            total_pages: Some(total)
        })
        .await?;
    }

    loop {
        let start = usize::try_from(batch.next_start).unwrap_or(0);
        let slice = with_retries!(source.client.list_space_pages(
            &source.ctx,
            &source.space_key,
            PAGES_PER_REQUEST,
            start
        ))
        .map_err(|err| laravel::Error::msg(err.to_string()))?;

        let ids: Vec<String> = slice.pages.iter().map(|p| p.id.clone()).collect();
        let mut staged: HashSet<String> = if ids.is_empty() {
            HashSet::new()
        } else {
            ImportedDocDraft::query()
                .filter(ImportedDocDraft::batch_id.eq(batch.id) & ImportedDocDraft::external_page_id.is_in(&ids))
                .pluck(ImportedDocDraft::external_page_id)
                .await?
                .into_iter()
                .collect()
        };

        for page in slice.pages {
            if !staged.insert(page.id.clone()) {
                continue;
            }
            if batch.pages_imported as usize >= limit {
                report.is_limit_reached = true;
                return Ok(Step::Finished);
            }
            source.stage_page(actor, batch, page, report).await?;
            renew_lease(batch.id).await?;
            if started.elapsed() >= RUN_BUDGET {
                return Ok(Step::Paused);
            }
        }

        let Some(next) = slice.next_start else {
            return Ok(Step::Finished);
        };
        update!(batch {
            next_start: next as i64
        })
        .await?;
    }
}

/// Where the files of one batch wait until their pages are added to Docs.
pub struct FileStage {
    disk: Disk,
    project_id: u64,
    batch_id: u64,
    max_bytes: u64,
}

impl FileStage {
    pub async fn open(batch: &ConfluenceImportBatch) -> laravel::Result<Self> {
        Ok(Self {
            disk: file_storage::disk_for_stored(&batch.storage_disk).await?,
            project_id: batch.project_id,
            batch_id: batch.id,
            max_bytes: file_storage::resolve_settings().await?.max_upload_file_bytes,
        })
    }

    /// Stores one file after the same checks an upload gets. The inner error is the reason to report.
    pub async fn put(
        &self,
        page_id: &str,
        index: usize,
        filename: &str,
        bytes: &[u8],
        images_only: bool,
    ) -> laravel::Result<Result<StagedFile, String>> {
        if bytes.is_empty() {
            return Ok(Err("The file is empty.".to_owned()));
        }
        if self.max_bytes > 0 && bytes.len() as u64 > self.max_bytes {
            return Ok(Err(format!("The file is larger than {} bytes.", self.max_bytes)));
        }
        match file_storage::inspect_magic_bytes(bytes, filename, UploadPolicy::PageAsset) {
            Ok(checked) if images_only && !checked.mime_type.starts_with("image/") => {
                return Ok(Err("The file is not an image.".to_owned()));
            }
            Ok(_) => {}
            Err(reason) => return Ok(Err(reason.to_string())),
        }
        let staged = format!("{}-{index}-{}", safe_name(page_id, 64), safe_name(filename, 120));
        let path = format!("confluence-imports/{}/{}/{staged}", self.project_id, self.batch_id);
        self.disk.put(&path, bytes.to_vec()).await?;
        Ok(Ok(StagedFile {
            filename: filename.to_owned(),
            staged,
            sha256: hex::encode(Sha256::digest(bytes)),
        }))
    }

    pub fn url(&self, file: &StagedFile) -> String {
        staged_url(self.project_id, self.batch_id, &file.staged)
    }
}

pub fn staged_url(project_id: u64, batch_id: u64, staged: &str) -> String {
    format!("/projects/{project_id}/confluence/imports/{batch_id}/assets/{staged}")
}

/// Keeps the end of long names so the extension survives.
fn safe_name(raw: &str, max_len: usize) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean.replace("..", "__");
    if clean.is_empty() {
        return "asset.bin".to_owned();
    }
    clean[clean.len().saturating_sub(max_len)..].to_owned()
}

/// Identifies the state of a Confluence page, so an unchanged page is not written again.
pub fn fingerprint(title: &str, storage: &str, files: &[StagedFile]) -> String {
    let mut hasher = Sha256::new();
    for part in [title, storage] {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    for file in files {
        hasher.update(file.filename.as_bytes());
        hasher.update(file.sha256.as_bytes());
    }
    hex::encode(hasher.finalize())
}

/// One draft ready to be saved. The archive import and the live import both end here.
pub struct NewDraft<'a> {
    pub external_page_id: &'a str,
    pub parent_external_id: Option<&'a str>,
    pub title: &'a str,
    pub source_url: &'a str,
    pub content_json: Value,
    pub content_html: &'a str,
    pub content_markdown: &'a str,
    pub content_stripped: &'a str,
    pub files: &'a [StagedFile],
    pub metadata: &'a DraftMetadata,
    pub is_restricted: bool,
}

/// Saves the draft together with the batch counters, so progress never runs ahead of the drafts.
pub async fn save_draft(
    actor: &User,
    batch: &mut ConfluenceImportBatch,
    report: &ImportReport,
    draft: NewDraft<'_>,
) -> laravel::Result<ImportedDocDraft> {
    let title: String = draft.title.chars().take(500).collect();
    let source_url: String = draft.source_url.chars().take(1000).collect();
    let attachments = serde_json::to_value(draft.files)?;
    let metadata = serde_json::to_value(draft.metadata)?;
    let report = serde_json::to_value(report)?;
    let id = batch.id as i64;
    let saved = db::transaction(async |_| {
        let saved = create!(ImportedDocDraft {
            organization_id: batch.organization_id,
            project_id: batch.project_id,
            batch_id: batch.id,
            external_page_id: draft.external_page_id,
            parent_external_id: draft.parent_external_id,
            title: &title,
            source_url: &source_url,
            content_json: draft.content_json.clone(),
            content_html: draft.content_html,
            content_markdown: draft.content_markdown,
            content_stripped: draft.content_stripped,
            attachments_json: attachments.clone(),
            metadata_json: metadata.clone(),
            is_restricted: draft.is_restricted,
            created_by: actor.id,
        })
        .await?;
        db::query!(
            "UPDATE confluence_import_batches
             SET pages_imported = pages_imported + 1, report_json = {report}, updated_at = NOW()
             WHERE id = {id}"
        )
        .update()
        .await?;
        Ok(saved)
    })
    .await?;
    batch.pages_imported += 1;
    Ok(saved)
}

struct SpaceSource {
    client: ConfluenceClient,
    ctx: PluginContext,
    base_url: String,
    space_key: String,
    /// Restrictions per page id; `None` when Confluence would not show them.
    restrictions: HashMap<String, Option<ConfluenceReadRestrictions>>,
    users: HashMap<String, Option<ConfluenceUser>>,
    people: PeopleDirectory,
    stage: FileStage,
    vietnamese: bool,
}

impl SpaceSource {
    async fn restrictions_of(&mut self, page_id: &str) -> Option<ConfluenceReadRestrictions> {
        if let Some(known) = self.restrictions.get(page_id) {
            return known.clone();
        }
        let found = match with_retries!(self.client.read_restrictions(&self.ctx, page_id)) {
            Ok(found) => Some(found),
            Err(err) => {
                tracing::warn!(page_id, error = %err, "Could not read Confluence page restrictions");
                None
            }
        };
        self.restrictions.insert(page_id.to_owned(), found.clone());
        found
    }

    async fn restriction_levels(
        &mut self,
        page_id: &str,
        ancestor_ids: &[String],
    ) -> Vec<Option<ConfluenceReadRestrictions>> {
        let mut levels = vec![self.restrictions_of(page_id).await];
        for ancestor in ancestor_ids {
            levels.push(self.restrictions_of(ancestor).await);
        }
        levels
    }

    /// Everyone who can open the space can open this page. Only then may its files appear elsewhere.
    async fn is_open_page(&mut self, page_id: &str, ancestor_ids: &[String]) -> bool {
        self.restriction_levels(page_id, ancestor_ids)
            .await
            .iter()
            .all(|level| level.as_ref().is_some_and(|l| !l.is_restricted()))
    }

    async fn stage_page(
        &mut self,
        actor: &User,
        batch: &mut ConfluenceImportBatch,
        page: ConfluencePageDetail,
        report: &mut ImportReport,
    ) -> laravel::Result<()> {
        // A retried page must not count twice, so its findings join the report only once it is saved.
        let mut updated = report.clone();
        let deadline = Instant::now() + PAGE_FILE_BUDGET;

        let levels = self.restriction_levels(&page.id, &page.ancestor_ids).await;
        let readers = self.people.readers(&levels).await?;
        report_readers(&mut updated, &page.title, &readers);

        let attachments = match with_retries!(self.client.list_attachments(&self.ctx, &page.id)) {
            Ok(list) => list,
            Err(err) => {
                updated.page_issue(&page.title, "attachments_incomplete", Some(err.to_string()));
                page.attachments.clone()
            }
        };

        let first_pass = confluence_storage_to_doc(&page.title, &page.storage_xhtml, &self.base_url);
        let mut resources = ConversionResources {
            vietnamese: self.vietnamese,
            attachment_names: attachments.iter().map(|a| a.title.clone()).collect(),
            ..Default::default()
        };
        let mut files: Vec<StagedFile> = Vec::new();
        let mut by_name: HashMap<String, ResolvedFile> = HashMap::new();
        for (index, attachment) in attachments.iter().enumerate() {
            let resolved = self
                .stage_attachment(&page, attachment, index, deadline, &mut files, &mut updated)
                .await?;
            by_name.insert(attachment.title.clone(), resolved);
        }

        for (name, resolved) in &by_name {
            resources
                .files
                .insert(attachment_placeholder(&self.base_url, name), resolved.clone());
        }
        for file in &first_pass.file_refs {
            if resources.files.contains_key(&file.placeholder) {
                continue;
            }
            let resolved = self
                .resolve_foreign_file(&page, file, deadline, attachments.len(), &mut files, &mut updated)
                .await?;
            resources.files.insert(file.placeholder.clone(), resolved);
        }
        for image in first_pass.image_refs.iter().filter(|i| !i.is_attachment) {
            if resources.files.contains_key(&image.src) {
                continue;
            }
            if let Some(resolved) = self
                .resolve_embedded_image(
                    &page,
                    &image.src,
                    &by_name,
                    deadline,
                    attachments.len(),
                    &mut files,
                    &mut updated,
                )
                .await?
            {
                resources.files.insert(image.src.clone(), resolved);
            }
        }

        self.resolve_mentions(&first_pass, &mut resources).await?;
        let converted = confluence_storage_to_doc_with(&page.title, &page.storage_xhtml, &self.base_url, &resources);
        updated.count_macros(&converted.unsupported_macros);
        if converted.is_oversized {
            updated.page_issue(&page.title, "oversized", None);
        }

        let comments = self.load_comments(&page, &mut resources, &mut updated).await?;
        let (author_id, author_name) = self.credit(page.author.as_ref(), &mut updated).await?;
        let metadata = DraftMetadata {
            fingerprint: fingerprint(&page.title, &page.storage_xhtml, &files),
            author_id,
            author_name,
            created_at: page.created_at_iso.clone(),
            updated_at: page.updated_at_iso.clone(),
            labels: page.labels.clone(),
            comments,
            reader_user_ids: readers.user_ids.clone(),
            reader_group_ids: readers.group_ids.clone(),
        };

        save_draft(
            actor,
            batch,
            &updated,
            NewDraft {
                external_page_id: &page.id,
                parent_external_id: page.parent_id.as_deref(),
                title: &page.title,
                source_url: &page.url,
                content_json: converted.tiptap_json,
                content_html: &converted.clean_html,
                content_markdown: &converted.markdown,
                content_stripped: &converted.plain_text,
                files: &files,
                metadata: &metadata,
                is_restricted: readers.is_restricted,
            },
        )
        .await?;
        *report = updated;
        Ok(())
    }

    async fn stage_attachment(
        &mut self,
        page: &ConfluencePageDetail,
        attachment: &ConfluenceAttachmentRef,
        index: usize,
        deadline: Instant,
        files: &mut Vec<StagedFile>,
        report: &mut ImportReport,
    ) -> laravel::Result<ResolvedFile> {
        self.stage_download(
            page,
            &attachment.title,
            &attachment.download_path,
            index,
            false,
            deadline,
            files,
            report,
        )
        .await
    }

    #[allow(clippy::too_many_arguments, reason = "one download with its bookkeeping")]
    async fn stage_download(
        &mut self,
        page: &ConfluencePageDetail,
        filename: &str,
        path: &str,
        index: usize,
        images_only: bool,
        deadline: Instant,
        files: &mut Vec<StagedFile>,
        report: &mut ImportReport,
    ) -> laravel::Result<ResolvedFile> {
        if Instant::now() >= deadline {
            report.file_issue(&page.title, filename, "timed_out", None);
            return Ok(ResolvedFile::Unavailable);
        }
        let bytes = match with_retries!(self.client.download_attachment(&self.ctx, path)) {
            Ok((_, bytes)) => bytes,
            Err(err) => {
                report.file_issue(&page.title, filename, "download_failed", Some(err.to_string()));
                return Ok(ResolvedFile::Unavailable);
            }
        };
        match self.stage.put(&page.id, index, filename, &bytes, images_only).await? {
            Ok(file) => {
                let url = self.stage.url(&file);
                files.push(file);
                report.files_imported += 1;
                Ok(ResolvedFile::Available(url))
            }
            Err(reason) => {
                report.file_issue(&page.title, filename, "rejected", Some(reason));
                Ok(ResolvedFile::Unavailable)
            }
        }
    }

    /// Fetches a file that belongs to another page. Files of restricted pages stay out: this page may
    /// have more readers than that one.
    async fn resolve_foreign_file(
        &mut self,
        page: &ConfluencePageDetail,
        file: &ConfluenceFileRef,
        deadline: Instant,
        first_index: usize,
        files: &mut Vec<StagedFile>,
        report: &mut ImportReport,
    ) -> laravel::Result<ResolvedFile> {
        let Some(owner_title) = file.page_title.as_deref() else {
            report.file_issue(&page.title, &file.filename, "missing", None);
            return Ok(ResolvedFile::Unavailable);
        };
        let space_key = file.space_key.clone().unwrap_or_else(|| self.space_key.clone());
        let owner = with_retries!(self.client.find_page_by_title(&self.ctx, &space_key, owner_title))
            .ok()
            .flatten();
        let Some(owner) = owner else {
            report.file_issue(&page.title, &file.filename, "missing", None);
            return Ok(ResolvedFile::Unavailable);
        };
        if !self.is_open_page(&owner.id, &owner.ancestor_ids).await {
            report.file_issue(&page.title, &file.filename, "restricted_source", None);
            return Ok(ResolvedFile::Unavailable);
        }
        let attachment = with_retries!(self.client.list_attachments(&self.ctx, &owner.id))
            .ok()
            .and_then(|list| list.into_iter().find(|a| a.title == file.filename));
        let Some(attachment) = attachment else {
            report.file_issue(&page.title, &file.filename, "missing", None);
            return Ok(ResolvedFile::Unavailable);
        };
        let index = first_index + files.len();
        self.stage_attachment(page, &attachment, index, deadline, files, report)
            .await
    }

    /// Images written as plain URLs. Ones on other sites keep their address and yield `None`.
    #[allow(clippy::too_many_arguments, reason = "one download with its bookkeeping")]
    async fn resolve_embedded_image(
        &mut self,
        page: &ConfluencePageDetail,
        src: &str,
        by_name: &HashMap<String, ResolvedFile>,
        deadline: Instant,
        first_index: usize,
        files: &mut Vec<StagedFile>,
        report: &mut ImportReport,
    ) -> laravel::Result<Option<ResolvedFile>> {
        let path = match src.strip_prefix(&self.base_url) {
            Some(rest) if rest.starts_with('/') => rest,
            _ if src.starts_with('/') && !src.starts_with("//") => src,
            _ => return Ok(None),
        };
        let mut name = path
            .split(['?', '#'])
            .next()
            .and_then(|p| p.rsplit('/').next())
            .filter(|s| !s.is_empty())
            .map(decode_component)
            .unwrap_or_else(|| "image".to_owned());
        if let Some((owner_id, filename)) = attachment_owner(path) {
            if owner_id == page.id {
                if let Some(known) = by_name.get(&filename) {
                    return Ok(Some(known.clone()));
                }
            } else {
                let owner = with_retries!(self.client.get_page_detail(&self.ctx, &owner_id));
                let is_open = match owner {
                    Ok(owner) => self.is_open_page(&owner_id, &owner.ancestor_ids).await,
                    Err(_) => false,
                };
                if !is_open {
                    report.file_issue(&page.title, &filename, "restricted_source", None);
                    return Ok(Some(ResolvedFile::Unavailable));
                }
            }
            name = filename;
        }
        let index = first_index + files.len();
        self.stage_download(page, &name, path, index, true, deadline, files, report)
            .await
            .map(Some)
    }

    async fn user(&mut self, reference: &str) -> Option<ConfluenceUser> {
        if let Some(known) = self.users.get(reference) {
            return known.clone();
        }
        let found = with_retries!(self.client.find_user(&self.ctx, reference)).ok();
        self.users.insert(reference.to_owned(), found.clone());
        found
    }

    async fn resolve_mentions(
        &mut self,
        doc: &ConvertedConfluenceDoc,
        resources: &mut ConversionResources,
    ) -> laravel::Result<()> {
        for reference in &doc.mention_refs {
            if resources.mentions.contains_key(reference) {
                continue;
            }
            let user = self.user(reference).await.unwrap_or_else(|| ConfluenceUser {
                username: Some(reference.clone()),
                ..Default::default()
            });
            let member = self.people.exact_member(&user).await?;
            resources.mentions.insert(
                reference.clone(),
                ResolvedMention {
                    user_id: member.as_ref().map(|m| m.id),
                    label: member.map_or_else(|| user.label(), |m| m.name),
                },
            );
        }
        Ok(())
    }

    async fn credit(
        &mut self,
        user: Option<&ConfluenceUser>,
        report: &mut ImportReport,
    ) -> laravel::Result<(Option<u64>, Option<String>)> {
        let Some(user) = user else {
            return Ok((None, None));
        };
        let member = self.people.likely_member(user).await?;
        if member.is_none() {
            report.unmatched_person(&user.label());
        }
        Ok((member.map(|m| m.id), Some(user.label())))
    }

    async fn load_comments(
        &mut self,
        page: &ConfluencePageDetail,
        resources: &mut ConversionResources,
        report: &mut ImportReport,
    ) -> laravel::Result<Vec<DraftComment>> {
        let comments = match with_retries!(self.client.list_comments(&self.ctx, &page.id)) {
            Ok(comments) => comments,
            Err(err) => {
                report.page_issue(&page.title, "comments_unavailable", Some(err.to_string()));
                return Ok(Vec::new());
            }
        };
        let mut out = Vec::with_capacity(comments.len());
        for comment in comments {
            let first_pass = confluence_storage_to_doc("", &comment.storage_xhtml, &self.base_url);
            self.resolve_mentions(&first_pass, resources).await?;
            for file in &first_pass.file_refs {
                resources
                    .files
                    .entry(file.placeholder.clone())
                    .or_insert(ResolvedFile::Unavailable);
            }
            let converted = confluence_storage_to_doc_with("", &comment.storage_xhtml, &self.base_url, resources);
            report.count_macros(&converted.unsupported_macros);
            let (author_id, author_name) = self.credit(comment.author.as_ref(), report).await?;
            out.push(DraftComment {
                id: comment.id,
                parent_id: comment.parent_id,
                author_id,
                author_name,
                created_at: comment.created_at_iso,
                body: converted.tiptap_json,
                quoted_text: comment.quoted_text,
                is_resolved: comment.is_resolved,
            });
        }
        Ok(out)
    }
}

fn report_readers(report: &mut ImportReport, title: &str, readers: &PageReaders) {
    if !readers.is_restricted {
        return;
    }
    report.restricted_pages += 1;
    if readers.is_unknown {
        report.page_issue(title, "access_unknown", None);
    } else if !readers.unmatched.is_empty() {
        report.page_issue(title, "access_partly_matched", Some(join(&readers.unmatched)));
    }
}

fn join(names: &BTreeSet<String>) -> String {
    let mut out = String::new();
    for name in names {
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(name);
        if out.chars().count() > 400 {
            out.push_str(", …");
            break;
        }
    }
    out
}

pub(super) fn decode_component(raw: &str) -> String {
    // `form_urlencoded` splits on `&` and `=`, which are ordinary characters inside one path segment.
    let guarded = raw.replace('&', "%26").replace('=', "%3D");
    url::form_urlencoded::parse(guarded.as_bytes())
        .next()
        .map(|(key, _)| key.into_owned())
        .unwrap_or_default()
}

/// The page id and file name in `/download/attachments/{id}/{name}` and its thumbnail twin.
fn attachment_owner(path: &str) -> Option<(String, String)> {
    let path = path.split(['?', '#']).next()?;
    let mut parts = path.trim_start_matches('/').split('/');
    let (Some("download"), Some("attachments" | "thumbnails" | "embedded-page"), Some(id), Some(name)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    Some((id.to_owned(), decode_component(name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_owner_of_an_attachment_path() {
        assert_eq!(
            attachment_owner("/download/thumbnails/42/Quarter%20plan+v2.png?version=1"),
            Some(("42".to_owned(), "Quarter plan v2.png".to_owned()))
        );
        assert_eq!(attachment_owner("/images/logo.png"), None);
    }

    #[test]
    fn staged_names_are_safe_and_keep_the_extension() {
        assert_eq!(safe_name("Báo cáo ../x.pdf", 120), "B_o_c_o____x.pdf");
        assert!(safe_name(&format!("{}.docx", "a".repeat(400)), 120).ends_with(".docx"));
    }

    #[test]
    fn fingerprint_changes_with_text_and_files() {
        let file = StagedFile {
            filename: "a.pdf".to_owned(),
            staged: "1-0-a.pdf".to_owned(),
            sha256: "aa".to_owned(),
        };
        let base = fingerprint("T", "<p>x</p>", std::slice::from_ref(&file));
        assert_ne!(base, fingerprint("T", "<p>y</p>", std::slice::from_ref(&file)));
        assert_ne!(base, fingerprint("T", "<p>x</p>", &[]));
    }
}
