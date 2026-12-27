use std::collections::HashMap;
use std::time::Instant;

use compasify_docs::http::handlers::pages::wants_json;
use compasify_docs::services::docs::{
    ContentSaveError, NewSpacePage, create_page_in_space, descendant_ids, ensure_valid_parent_in_space,
    normalize_title, on_page_content_or_title_changed, save_content, snapshot, sync_page_logs, try_store_asset_bytes,
};
use compasify_docs::services::{docs_collab, docs_permissions, docs_spaces};
use compasify_richtext::tiptap;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::storage::Disk;
use laravel::time::Timestamp;
use laravel::validation::{ValidRequest, invalid};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::confluence_import::{self, DraftComment, DraftMetadata, StagedFile, Step, decode_component, staged_url};
use super::confluence_report::{ImportOptions, ImportReport, UpdateMode};
use crate::models::{
    ConfluenceImportBatch, ConfluenceInstance, ConfluencePageSource, ImportedDocDraft, Page, PageAccess, PageAsset,
    PageComment, PageContentType, PagePolicy, PageShare, PageShareRole, PageShareSubjectType, PageSpace,
    PageSpacePolicy, PageVersionReason, Project, ProjectPolicy, User,
};
use crate::services::file_storage;

const DRAFTS_PER_QUERY: u64 = 50;
const MAX_LISTED_CHILDREN: u64 = 200;
/// Above every limit files pass before they are staged.
const MAX_STAGED_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PromoteDraftInput {
    pub force_new: Option<bool>,
    pub update_mode: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PromoteBatchInput {
    pub update_mode: Option<String>,
    pub target_space_id: Option<u64>,
    pub target_parent_page_id: Option<u64>,
}

/// Where imported pages go: the project's own Docs space, or a workspace space picked instead.
pub struct ImportTarget {
    project: Option<Project>,
    space: PageSpace,
    parent_id: Option<u64>,
}

/// Checks that `actor` may add pages to the chosen space and below the chosen parent.
pub async fn resolve_import_target(
    actor: &User,
    project: &Project,
    space_id: Option<u64>,
    parent_id: Option<u64>,
) -> laravel::Result<ImportTarget> {
    let project_space = docs_spaces::ensure_project_space(project, actor.id).await?;
    let target = match space_id.filter(|id| *id != project_space.id) {
        None => {
            authorize_promotion(actor, project).await?;
            ImportTarget {
                project: Some(project.clone()),
                space: project_space,
                parent_id,
            }
        }
        Some(id) => {
            let space =
                PageSpace::first_where(PageSpace::id.eq(id) & PageSpace::organization_id.eq(project.organization_id))
                    .await?;
            let Some(space) = space else {
                invalid!(target_space_id => "The selected space does not exist.");
            };
            if space.project_id.is_some()
                || space.is_archived()
                || !actor.can(PageSpacePolicy::view, &space).await?
                || !docs_permissions::can_create_in_space(actor, &space, parent_id).await?
            {
                invalid!(target_space_id => "You cannot add pages to the selected space.");
            }
            ImportTarget {
                project: None,
                space,
                parent_id,
            }
        }
    };
    if let Some(parent_id) = parent_id {
        let parent = Page::find(parent_id).await?;
        let is_usable = match &parent {
            Some(parent) => {
                parent.organization_id == project.organization_id
                    && !parent.is_deleted()
                    && actor.can(PagePolicy::view, parent).await?
                    && parent.project_id().await? == target.project.as_ref().map(|p| p.id)
            }
            None => false,
        };
        if !is_usable {
            invalid!(target_parent_page_id => "The selected parent page does not exist.");
        }
        ensure_valid_parent_in_space(project.organization_id, parent_id, target.space.id, None).await?;
    }
    Ok(target)
}

struct Promoter<'a> {
    actor: &'a User,
    target: ImportTarget,
    batch: &'a ConfluenceImportBatch,
    /// Address of the Confluence the batch came from; an uploaded archive has none.
    base_url: Option<String>,
    disk: Disk,
    is_vietnamese: bool,
}

impl<'a> Promoter<'a> {
    async fn new(
        actor: &'a User,
        project: &Project,
        batch: &'a ConfluenceImportBatch,
        options: &ImportOptions,
    ) -> laravel::Result<Promoter<'a>> {
        let base_url = match batch.confluence_instance_id {
            Some(id) => ConfluenceInstance::find(id)
                .await?
                .map(|inst| inst.base_url.trim().trim_end_matches('/').to_owned()),
            None => None,
        };
        let disk_name = if batch.storage_disk.trim().is_empty() {
            "local"
        } else {
            batch.storage_disk.as_str()
        };
        Ok(Promoter {
            actor,
            target: resolve_import_target(actor, project, options.target_space_id, options.target_parent_page_id)
                .await?,
            batch,
            base_url,
            disk: file_storage::disk_for_stored(disk_name).await?,
            is_vietnamese: options.vietnamese || actor.locale.starts_with("vi"),
        })
    }

    /// Finds the page an earlier import created in the same project or space.
    async fn find_by_external_id(&self, external_id: &str) -> laravel::Result<Option<Page>> {
        let org = self.batch.organization_id as i64;
        let project_id = self.target.project.as_ref().map(|p| p.id as i64);
        let space_id = self.target.space.id as i64;
        let instance_id = self.batch.confluence_instance_id.map(|id| id as i64);
        let row = db::query!(
            "SELECT p.id FROM pages p
             LEFT JOIN project_pages pp ON pp.page_id = p.id
             LEFT JOIN confluence_page_sources s ON s.page_id = p.id
             WHERE p.organization_id = {org} AND p.external_source = 'confluence' AND p.external_id = {external_id}
               AND p.deleted_at IS NULL
               AND (({project_id}::bigint IS NOT NULL AND pp.project_id = {project_id}::bigint)
                    OR ({project_id}::bigint IS NULL AND pp.project_id IS NULL AND p.space_id = {space_id}))
               AND (s.confluence_instance_id IS NULL OR {instance_id}::bigint IS NULL
                    OR s.confluence_instance_id = {instance_id}::bigint)
             ORDER BY p.id LIMIT 1"
        )
        .select_one_as::<IdRow>()
        .await?;
        match row {
            Some(row) => Page::find(row.id as u64).await,
            None => Ok(None),
        }
    }

    async fn find_by_title(&self, space_key: &str, title: &str) -> laravel::Result<Option<Page>> {
        let org = self.batch.organization_id as i64;
        let project_id = self.target.project.as_ref().map(|p| p.id as i64);
        let space_id = self.target.space.id as i64;
        let instance_id = self.batch.confluence_instance_id.map(|id| id as i64);
        let space_key = if space_key.is_empty() || space_key == "_" {
            self.batch.space_key.as_str()
        } else {
            space_key
        };
        let row = db::query!(
            "SELECT p.id FROM confluence_page_sources s
             JOIN pages p ON p.id = s.page_id AND p.deleted_at IS NULL
             LEFT JOIN project_pages pp ON pp.page_id = p.id
             WHERE s.organization_id = {org} AND lower(s.space_key) = lower({space_key})
               AND lower(s.title) = lower({title})
               AND (({project_id}::bigint IS NOT NULL AND pp.project_id = {project_id}::bigint)
                    OR ({project_id}::bigint IS NULL AND pp.project_id IS NULL AND p.space_id = {space_id}))
               AND (s.confluence_instance_id IS NULL OR {instance_id}::bigint IS NULL
                    OR s.confluence_instance_id = {instance_id}::bigint)
             ORDER BY p.id LIMIT 1"
        )
        .select_one_as::<IdRow>()
        .await?;
        match row {
            Some(row) => Page::find(row.id as u64).await,
            None => Ok(None),
        }
    }

    /// Gives the draft its page. New pages start empty and are filled by [`Self::finish`], once every
    /// page they may link to exists. Restricted pages are private from the first moment.
    async fn place(&self, draft: &mut ImportedDocDraft, force_new: bool) -> laravel::Result<(Page, bool)> {
        if !force_new {
            let known = match draft.page_id {
                Some(id) => Page::find(id).await?.filter(|p| !p.is_deleted()),
                None => None,
            };
            let existing = match known {
                Some(page) => Some(page),
                None => self.find_by_external_id(&draft.external_page_id).await?,
            };
            if let Some(page) = existing {
                update!(draft {
                    page_id: Some(page.id),
                    promotion_status: "matched",
                })
                .await?;
                return Ok((page, false));
            }
        }

        let metadata = draft_metadata(draft);
        let page = db::transaction(async |_| {
            let page = create_page_in_space(
                self.actor,
                NewSpacePage {
                    organization_id: self.batch.organization_id,
                    space: &self.target.space,
                    project: self.target.project.as_ref(),
                    parent_id: self.target.parent_id,
                    title: draft.title.clone(),
                    icon_emoji: None,
                    cover_color: None,
                    access: if draft.is_restricted {
                        PageAccess::Private
                    } else {
                        PageAccess::Public
                    },
                    content_type: PageContentType::Page,
                    content_json: None,
                    external: Some(("confluence", draft.external_page_id.clone())),
                },
            )
            .await?;
            if draft.is_restricted {
                self.share_with_readers(&page, &metadata).await?;
            }
            create!(ConfluencePageSource {
                organization_id: page.organization_id,
                page_id: page.id,
                confluence_instance_id: self.batch.confluence_instance_id,
                space_key: &self.batch.space_key,
                external_page_id: &draft.external_page_id,
                title: &draft.title,
                imported_content_version: page.content_version,
                assets_json: json!([]),
                comments_json: json!({}),
            })
            .await?;
            let draft_id = draft.id as i64;
            let page_id = page.id as i64;
            db::query!(
                "UPDATE imported_doc_drafts SET page_id = {page_id}, promotion_status = 'created', updated_at = NOW()
                 WHERE id = {draft_id}"
            )
            .update()
            .await?;
            Ok(page)
        })
        .await?;
        draft.page_id = Some(page.id);
        draft.promotion_status = "created".to_owned();
        Ok((page, true))
    }

    async fn share_with_readers(&self, page: &Page, metadata: &DraftMetadata) -> laravel::Result<()> {
        let users = metadata
            .reader_user_ids
            .iter()
            .map(|id| (PageShareSubjectType::User, *id));
        let groups = metadata
            .reader_group_ids
            .iter()
            .map(|id| (PageShareSubjectType::Group, *id));
        for (subject_type, subject_id) in users.chain(groups) {
            if subject_type == PageShareSubjectType::User && subject_id == page.owned_by_id {
                continue;
            }
            let is_shared = PageShare::query()
                .filter(
                    PageShare::page_id.eq(page.id)
                        & PageShare::subject_type.eq(subject_type)
                        & PageShare::subject_id.eq(subject_id),
                )
                .exists()
                .await?;
            if !is_shared {
                create!(PageShare {
                    organization_id: page.organization_id,
                    page_id: page.id,
                    subject_type,
                    subject_id,
                    role: PageShareRole::Viewer,
                    created_by_id: self.actor.id,
                })
                .await?;
            }
        }
        Ok(())
    }

    /// Writes content, files, comments and history details into the page the draft was placed on.
    async fn finish(
        &self,
        draft: &mut ImportedDocDraft,
        mode: UpdateMode,
        report: &mut ImportReport,
    ) -> laravel::Result<()> {
        let is_new = draft.promotion_status == "created";
        let page = match draft.page_id {
            Some(id) => Page::find(id).await?.filter(|p| !p.is_deleted()),
            None => None,
        };
        let Some(mut page) = page else {
            update!(draft {
                promotion_status: "skipped"
            })
            .await?;
            return Ok(());
        };
        let mut source = self.source_for(&page, draft).await?;
        let metadata = draft_metadata(draft);
        self.nest_under_parent(&page, draft).await?;

        if !is_new && mode == UpdateMode::Skip {
            report.pages_already_imported += 1;
            update!(draft {
                promotion_status: "done"
            })
            .await?;
            return Ok(());
        }
        if !is_new && !self.actor.can(PagePolicy::update, &page).await? {
            report.pages_kept += 1;
            report.page_issue(&draft.title, "no_permission", None);
            update!(draft {
                promotion_status: "done"
            })
            .await?;
            return Ok(());
        }
        if draft.is_restricted && page.access == PageAccess::Public {
            // Close the page before new content arrives. Access is never opened up by an import.
            update!(page {
                access: PageAccess::Private
            })
            .await?;
            self.share_with_readers(&page, &metadata).await?;
        }

        let is_edited = page.content_version != source.imported_content_version
            || (!is_new && page.title != normalize_title(&source.title));
        if is_edited && mode != UpdateMode::Overwrite {
            report.pages_kept += 1;
            report.page_issue(&draft.title, "edited_here", None);
        } else if !is_new && !is_edited && source.fingerprint == metadata.fingerprint {
            report.pages_already_imported += 1;
        } else {
            let files = self.store_files(&page, draft, &mut source, report).await?;
            let doc = self.final_document(&draft.content_json, Some(draft), &files).await?;
            let saved = if is_new && !is_edited {
                self.fill_new_page(&mut page, &doc).await?;
                report.pages_created += 1;
                true
            } else {
                self.save_new_version(&mut page, draft, &doc, report).await?
            };
            if saved {
                update!(source {
                    title: &draft.title,
                    fingerprint: &metadata.fingerprint,
                    imported_content_version: page.content_version,
                })
                .await?;
            }
        }

        self.attach_labels(&page, &metadata.labels).await?;
        self.import_comments(&page, &metadata.comments, &mut source, report)
            .await?;
        if is_new {
            self.apply_history(&page, &metadata).await?;
        }
        update!(draft {
            promotion_status: "done"
        })
        .await?;
        Ok(())
    }

    /// Pages imported before sources were recorded get one now, counted as unedited at version 1.
    async fn source_for(&self, page: &Page, draft: &ImportedDocDraft) -> laravel::Result<ConfluencePageSource> {
        if let Some(source) = ConfluencePageSource::first_where(ConfluencePageSource::page_id.eq(page.id)).await? {
            return Ok(source);
        }
        create!(ConfluencePageSource {
            organization_id: page.organization_id,
            page_id: page.id,
            confluence_instance_id: self.batch.confluence_instance_id,
            space_key: &self.batch.space_key,
            external_page_id: &draft.external_page_id,
            title: &draft.title,
            imported_content_version: 1,
            assets_json: json!([]),
            comments_json: json!({}),
        })
        .await
    }

    /// Moves the page below its Confluence parent, unless someone already moved it elsewhere.
    async fn nest_under_parent(&self, page: &Page, draft: &ImportedDocDraft) -> laravel::Result<()> {
        if page.parent_id != self.target.parent_id {
            return Ok(());
        }
        let Some(parent_external) = draft.parent_external_id.as_deref() else {
            return Ok(());
        };
        let sibling_draft = ImportedDocDraft::first_where(
            ImportedDocDraft::batch_id.eq(draft.batch_id) & ImportedDocDraft::external_page_id.eq(parent_external),
        )
        .await?;
        let placed = match sibling_draft.and_then(|d| d.page_id) {
            Some(id) => Page::find(id).await?.filter(|p| !p.is_deleted()),
            None => None,
        };
        let parent = match placed {
            Some(parent) => Some(parent),
            None => self.find_by_external_id(parent_external).await?,
        };
        let Some(parent) = parent else {
            return Ok(());
        };
        if parent.id == page.id
            || page.parent_id == Some(parent.id)
            || parent.space_id != page.space_id
            || descendant_ids(page.id).await?.contains(&parent.id)
        {
            return Ok(());
        }
        let page_id = page.id as i64;
        let parent_id = parent.id as i64;
        db::query!("UPDATE pages SET parent_id = {parent_id} WHERE id = {page_id}")
            .update()
            .await?;
        Ok(())
    }

    /// Turns staged files into page assets and maps each staged URL to its asset. `None` marks a file
    /// the storage refused. Files unchanged since the last import keep their asset.
    async fn store_files(
        &self,
        page: &Page,
        draft: &ImportedDocDraft,
        source: &mut ConfluencePageSource,
        report: &mut ImportReport,
    ) -> laravel::Result<HashMap<String, Option<String>>> {
        let staged: Vec<StagedFile> = serde_json::from_value(draft.attachments_json.clone()).unwrap_or_default();
        let mut stored: Vec<StoredAsset> = serde_json::from_value(source.assets_json.clone()).unwrap_or_default();
        let mut urls = HashMap::new();
        for file in staged {
            let staged_link = staged_url(draft.project_id, draft.batch_id, &file.staged);
            let known = stored
                .iter()
                .find(|a| a.filename == file.filename && a.sha256 == file.sha256)
                .map(|a| a.asset_id);
            if let Some(asset_id) = known
                && let Some(asset) =
                    PageAsset::first_where(PageAsset::id.eq(asset_id) & PageAsset::page_id.eq(page.id)).await?
            {
                urls.insert(staged_link, Some(asset.url()));
                continue;
            }

            let path = format!(
                "confluence-imports/{}/{}/{}",
                draft.project_id, draft.batch_id, file.staged
            );
            if !self.disk.exists(&path).await? {
                report.file_issue(&draft.title, &file.filename, "missing", None);
                urls.insert(staged_link, None);
                continue;
            }
            let bytes = self.disk.get_with_limit(&path, MAX_STAGED_FILE_BYTES).await?;
            match try_store_asset_bytes(page, self.actor.id, &file.filename, &bytes).await? {
                Ok(asset) => {
                    urls.insert(staged_link, Some(asset.url()));
                    stored.retain(|a| a.filename != file.filename);
                    stored.push(StoredAsset {
                        filename: file.filename,
                        sha256: file.sha256,
                        asset_id: asset.id,
                    });
                    update!(source {
                        assets_json: serde_json::to_value(&stored)?
                    })
                    .await?;
                }
                Err(rejection) => {
                    report.file_issue(&draft.title, &file.filename, "rejected", Some(rejection.message));
                    urls.insert(staged_link, None);
                }
            }
        }
        // Drafts imported before files were listed still point at staged images by URL alone.
        for (link, name) in staged_images(&draft.content_json, draft.project_id) {
            if urls.contains_key(&link) {
                continue;
            }
            let path = link
                .strip_prefix(&format!("/projects/{}/confluence/imports/", draft.project_id))
                .and_then(|rest| rest.split_once("/assets/"))
                .map(|(batch, file)| format!("confluence-imports/{}/{batch}/{file}", draft.project_id));
            let mut url = None;
            if let Some(path) = path
                && self.disk.exists(&path).await?
            {
                let bytes = self.disk.get_with_limit(&path, MAX_STAGED_FILE_BYTES).await?;
                if let Ok(asset) = try_store_asset_bytes(page, self.actor.id, &name, &bytes).await? {
                    url = Some(asset.url());
                }
            }
            if url.is_none() {
                report.file_issue(&draft.title, &name, "missing", None);
            }
            urls.insert(link, url);
        }
        Ok(urls)
    }

    /// Replaces staged files, links between Confluence pages and page references with their Docs form.
    async fn final_document(
        &self,
        content: &Value,
        draft: Option<&ImportedDocDraft>,
        files: &HashMap<String, Option<String>>,
    ) -> laravel::Result<Value> {
        let mut doc = content.clone();

        let mut hrefs = Vec::new();
        collect_hrefs(&doc, &mut hrefs);
        let mut links = HashMap::new();
        for href in hrefs {
            let Some(target) = parse_confluence_link(&href, self.base_url.as_deref()) else {
                continue;
            };
            let page = match &target {
                ConfluenceLink::Page(id) => self.find_by_external_id(id).await?,
                ConfluenceLink::Title { space_key, title } => self.find_by_title(space_key, title).await?,
            };
            if let Some(page) = page {
                links.insert(href, page.url_for(self.target.project.as_ref().map(|p| p.id)));
            }
        }

        let mut references = Vec::new();
        collect_references(&doc, &mut references);
        let mut replacements = HashMap::new();
        for reference in references {
            let key = reference.to_string();
            if replacements.contains_key(&key) {
                continue;
            }
            if let Some(node) = self.resolve_reference(&reference, draft).await? {
                replacements.insert(key, node);
            }
        }

        rewrite_document(
            &mut doc,
            &Rewrite {
                files,
                links: &links,
                references: &replacements,
                is_vietnamese: self.is_vietnamese,
            },
        );
        lift_block_images(&mut doc);
        Ok(tiptap::sanitize_doc_for_page(&doc))
    }

    async fn resolve_reference(
        &self,
        reference: &Value,
        draft: Option<&ImportedDocDraft>,
    ) -> laravel::Result<Option<Value>> {
        let field = |name: &str| reference.get(name).and_then(Value::as_str).unwrap_or_default();
        if field("kind") == "children" {
            let Some(draft) = draft else {
                return Ok(None);
            };
            // Titles of restricted children stay out of a page more people can read.
            let children = ImportedDocDraft::query()
                .filter(
                    ImportedDocDraft::batch_id.eq(draft.batch_id)
                        & ImportedDocDraft::parent_external_id.eq(&draft.external_page_id)
                        & ImportedDocDraft::is_restricted.eq(false),
                )
                .order_by(ImportedDocDraft::id.asc())
                .limit(MAX_LISTED_CHILDREN)
                .get()
                .await?;
            let items: Vec<Value> = children
                .iter()
                .filter_map(|child| Some((child.page_id?, &child.title)))
                .map(|(page_id, title)| {
                    json!({ "type": "listItem", "content": [paragraph(vec![page_embed(page_id, title)])] })
                })
                .collect();
            return Ok((!items.is_empty()).then(|| json!({ "type": "bulletList", "content": items })));
        }

        let Some(page) = self.find_by_title(field("space_key"), field("title")).await? else {
            return Ok(None);
        };
        Ok(Some(if field("kind") == "excerpt" {
            json!({
                "type": "excerptInclude",
                "attrs": { "page_id": page.id, "excerpt_name": field("excerpt_name"), "show_panel": true }
            })
        } else {
            paragraph(vec![page_embed(page.id, &page.title)])
        }))
    }

    async fn fill_new_page(&self, page: &mut Page, doc: &Value) -> laravel::Result<()> {
        let html = tiptap::to_clean_html("", doc, true, &HashMap::new());
        let stripped = tiptap::extract_text(doc);
        let pid = page.id as i64;
        update!(page {
            content_json: doc.clone(),
            content_html: &html,
            content_stripped: Some(stripped.as_str()),
        })
        .await?;
        db::query!(
            "UPDATE page_versions SET content_json = {doc}, content_html = {html}, content_stripped = {stripped}
             WHERE page_id = {pid}"
        )
        .update()
        .await?;
        docs_collab::invalidate_crdt(page.id).await?;
        sync_page_logs(page, doc, self.actor.id).await?;
        on_page_content_or_title_changed(page, self.actor.id).await
    }

    async fn save_new_version(
        &self,
        page: &mut Page,
        draft: &ImportedDocDraft,
        doc: &Value,
        report: &mut ImportReport,
    ) -> laravel::Result<bool> {
        // Keep what is there now, whatever the automatic snapshot rules decide.
        snapshot(page, self.actor.id, PageVersionReason::Manual).await?;
        let expected = page.content_version;
        match save_content(page, self.actor, Some(draft.title.clone()), doc, expected).await? {
            Ok(saved) => {
                *page = saved;
                report.pages_updated += 1;
                Ok(true)
            }
            Err(error) => {
                let reason = match error {
                    ContentSaveError::Conflict(_) => "edited_here",
                    ContentSaveError::ChangeRequestRequired { .. } => "change_request_required",
                };
                report.pages_kept += 1;
                report.page_issue(&draft.title, reason, None);
                Ok(false)
            }
        }
    }

    async fn attach_labels(&self, page: &Page, labels: &[String]) -> laravel::Result<()> {
        let org = page.organization_id as i64;
        let page_id = page.id as i64;
        for label in labels {
            let name: String = label.trim().chars().take(80).collect();
            if name.is_empty() {
                continue;
            }
            db::query!(
                "INSERT INTO page_labels (organization_id, name, color, created_at, updated_at)
                 SELECT {org}, {name}, '#0C66E4', NOW(), NOW()
                 WHERE NOT EXISTS (
                     SELECT 1 FROM page_labels WHERE organization_id = {org} AND lower(name) = lower({name})
                 )
                 ON CONFLICT DO NOTHING"
            )
            .insert()
            .await?;
            db::query!(
                "INSERT INTO page_label_assignments (organization_id, page_id, page_label_id, created_at)
                 SELECT {org}, {page_id}, id, NOW() FROM page_labels
                 WHERE organization_id = {org} AND lower(name) = lower({name})
                 ORDER BY id LIMIT 1
                 ON CONFLICT (page_id, page_label_id) DO NOTHING"
            )
            .insert()
            .await?;
        }
        Ok(())
    }

    /// Adds comments that an earlier import has not brought over yet. Docs threads are one level
    /// deep, so replies to replies join the thread they started from.
    async fn import_comments(
        &self,
        page: &Page,
        comments: &[DraftComment],
        source: &mut ConfluencePageSource,
        report: &mut ImportReport,
    ) -> laravel::Result<()> {
        let imported: Map<String, Value> = source.comments_json.as_object().cloned().unwrap_or_default();
        let parents: HashMap<&str, Option<&str>> = comments
            .iter()
            .map(|c| (c.id.as_str(), c.parent_id.as_deref()))
            .collect();
        let mut ordered: Vec<(&DraftComment, &str)> = comments
            .iter()
            .filter(|c| !imported.contains_key(&c.id))
            .map(|c| (c, thread_root(&c.id, &parents)))
            .collect();
        if ordered.is_empty() {
            return Ok(());
        }
        ordered.sort_by_key(|(comment, root)| comment.id != *root);

        let mut bodies = Vec::with_capacity(ordered.len());
        for (comment, root) in ordered {
            let mut doc = self.final_document(&comment.body, None, &HashMap::new()).await?;
            if tiptap::extract_text(&doc).trim().is_empty() {
                continue;
            }
            if comment.author_id.is_none()
                && let Some(name) = comment.author_name.as_deref()
                && let Some(content) = doc.get_mut("content").and_then(Value::as_array_mut)
            {
                content.insert(
                    0,
                    paragraph(vec![json!({
                        "type": "text",
                        "text": format!("{name} (Confluence):"),
                        "marks": [{ "type": "bold" }]
                    })]),
                );
            }
            bodies.push((comment, root, doc));
        }

        let count = bodies.len();
        let comments_json = db::transaction(async |_| {
            let mut imported = imported.clone();
            for (comment, root, doc) in &bodies {
                let parent_comment_id = if comment.id == *root {
                    None
                } else {
                    imported.get(*root).and_then(Value::as_u64)
                };
                let created_at = parse_time(comment.created_at.as_deref());
                let quote: Option<String> = comment
                    .quoted_text
                    .as_deref()
                    .map(|q| q.trim().chars().take(500).collect());
                let text = tiptap::extract_text(doc);
                let created = create!(PageComment {
                    organization_id: page.organization_id,
                    page_id: page.id,
                    author_id: comment.author_id.unwrap_or(self.actor.id),
                    parent_comment_id,
                    anchor_quote: quote.as_deref(),
                    body_json: doc.clone(),
                    body_text: &text,
                    resolved_at: if comment.is_resolved && parent_comment_id.is_none() {
                        Some(created_at.unwrap_or_else(|| laravel::now().into()))
                    } else {
                        None
                    },
                })
                .await?;
                if let Some(created_at) = created_at {
                    let id = created.id as i64;
                    db::query!(
                        "UPDATE page_comments SET created_at = {created_at}, updated_at = {created_at} WHERE id = {id}"
                    )
                    .update()
                    .await?;
                }
                imported.insert(comment.id.clone(), json!(created.id));
            }
            let value = Value::Object(imported);
            let source_id = source.id as i64;
            db::query!(
                "UPDATE confluence_page_sources SET comments_json = {value}, updated_at = NOW() WHERE id = {source_id}"
            )
            .update()
            .await?;
            Ok(value)
        })
        .await?;
        source.comments_json = comments_json;
        report.comments_imported += count;
        Ok(())
    }

    /// Credits the original author and dates. Someone unknown here stays named in the page details.
    async fn apply_history(&self, page: &Page, metadata: &DraftMetadata) -> laravel::Result<()> {
        let page_id = page.id as i64;
        let author_id = metadata.author_id.map(|id| id as i64);
        let created_at = parse_time(metadata.created_at.as_deref());
        let updated_at = parse_time(metadata.updated_at.as_deref()).or(created_at);
        let mut properties = page.properties.as_object().cloned().unwrap_or_default();
        if author_id.is_none()
            && let Some(name) = metadata.author_name.as_deref().map(str::trim).filter(|n| !n.is_empty())
        {
            let label = if self.is_vietnamese {
                "Tác giả trên Confluence"
            } else {
                "Confluence author"
            };
            let name: String = name.chars().take(200).collect();
            properties.insert("custom".to_owned(), json!({ label: name }));
        }
        let properties = Value::Object(properties);
        db::query!(
            "UPDATE pages
             SET created_by_id = COALESCE({author_id}::bigint, created_by_id),
                 created_at = COALESCE({created_at}::timestamptz, created_at),
                 updated_at = COALESCE({updated_at}::timestamptz, updated_at),
                 properties = {properties}
             WHERE id = {page_id}"
        )
        .update()
        .await?;
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredAsset {
    filename: String,
    sha256: String,
    asset_id: u64,
}

fn draft_metadata(draft: &ImportedDocDraft) -> DraftMetadata {
    serde_json::from_value(draft.metadata_json.clone()).unwrap_or_default()
}

fn parse_time(raw: Option<&str>) -> Option<Timestamp> {
    raw.and_then(|s| s.trim().parse::<Timestamp>().ok())
}

fn thread_root<'c>(id: &'c str, parents: &HashMap<&'c str, Option<&'c str>>) -> &'c str {
    let mut current = id;
    // Bounded by the number of comments, so a loop in the data cannot hang the import.
    for _ in 0..parents.len() {
        match parents.get(current).copied().flatten() {
            Some(parent) if parents.contains_key(parent) => current = parent,
            _ => break,
        }
    }
    current
}

fn paragraph(content: Vec<Value>) -> Value {
    json!({ "type": "paragraph", "content": content })
}

fn page_embed(page_id: u64, title: &str) -> Value {
    json!({ "type": "pageEmbed", "attrs": { "page_id": page_id, "title": title } })
}

fn child_nodes(node: &Value) -> impl Iterator<Item = &Value> {
    node.get("content").and_then(Value::as_array).into_iter().flatten()
}

fn collect_hrefs(node: &Value, out: &mut Vec<String>) {
    for mark in node.get("marks").and_then(Value::as_array).into_iter().flatten() {
        if let Some(href) = mark.pointer("/attrs/href").and_then(Value::as_str)
            && !out.iter().any(|known| known == href)
        {
            out.push(href.to_owned());
        }
    }
    for child in child_nodes(node) {
        collect_hrefs(child, out);
    }
}

fn collect_references(node: &Value, out: &mut Vec<Value>) {
    if let Some(reference) = node.pointer("/attrs/confluence_reference") {
        out.push(reference.clone());
    }
    for child in child_nodes(node) {
        collect_references(child, out);
    }
}

/// Staged image URLs with the file name to give their asset.
fn staged_images(doc: &Value, project_id: u64) -> Vec<(String, String)> {
    fn walk(node: &Value, prefix: &str, out: &mut Vec<(String, String)>) {
        if node.get("type").and_then(Value::as_str) == Some("image")
            && let Some(src) = node.pointer("/attrs/src").and_then(Value::as_str)
            && src.starts_with(prefix)
            && !src.contains("..")
        {
            let name = src.rsplit('/').next().unwrap_or("image").to_owned();
            out.push((src.to_owned(), name));
        }
        for child in child_nodes(node) {
            walk(child, prefix, out);
        }
    }
    let mut out = Vec::new();
    walk(doc, &format!("/projects/{project_id}/confluence/imports/"), &mut out);
    out
}

struct Rewrite<'r> {
    files: &'r HashMap<String, Option<String>>,
    links: &'r HashMap<String, String>,
    references: &'r HashMap<String, Value>,
    is_vietnamese: bool,
}

fn missing_file_text(is_vietnamese: bool) -> &'static str {
    if is_vietnamese {
        " [không nhập được tệp]"
    } else {
        " [file could not be imported]"
    }
}

fn rewrite_document(node: &mut Value, with: &Rewrite<'_>) {
    if let Some(reference) = node.pointer("/attrs/confluence_reference") {
        if let Some(replacement) = with.references.get(&reference.to_string()) {
            *node = replacement.clone();
        }
        return;
    }

    let kind = node.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
    if kind == "image"
        && let Some(src) = node.pointer("/attrs/src").and_then(Value::as_str).map(str::to_owned)
        && let Some(stored) = with.files.get(&src)
    {
        match stored {
            Some(url) => node["attrs"]["src"] = json!(url),
            None => {
                let alt = node.pointer("/attrs/alt").and_then(Value::as_str).unwrap_or_default();
                let text = format!("{alt}{}", missing_file_text(with.is_vietnamese));
                *node = json!({ "type": "text", "text": text.trim_start() });
            }
        }
        return;
    }

    if kind == "text" {
        let mut is_missing = false;
        if let Some(marks) = node.get_mut("marks").and_then(Value::as_array_mut) {
            marks.retain_mut(|mark| {
                let Some(href) = mark.pointer("/attrs/href").and_then(Value::as_str).map(str::to_owned) else {
                    return true;
                };
                match with.files.get(&href) {
                    Some(Some(url)) => mark["attrs"]["href"] = json!(url),
                    Some(None) => {
                        is_missing = true;
                        return false;
                    }
                    None => {
                        if let Some(url) = with.links.get(&href) {
                            mark["attrs"]["href"] = json!(url);
                        }
                    }
                }
                true
            });
        }
        if is_missing {
            let text = node.get("text").and_then(Value::as_str).unwrap_or_default();
            node["text"] = json!(format!("{text}{}", missing_file_text(with.is_vietnamese)));
        }
    }

    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            let was_image = is_image(child);
            rewrite_document(child, with);
            // The notice for a lost image is text, which only text blocks may hold directly.
            if was_image && !is_image(child) && !is_text_block(&kind) {
                *child = paragraph(vec![child.take()]);
            }
        }
    }
}

fn is_text_block(kind: &str) -> bool {
    matches!(kind, "paragraph" | "heading")
}

/// The editor only accepts images between paragraphs, while Confluence puts them inside. Splitting
/// here keeps collaborative editing from discarding the paragraph.
fn lift_block_images(node: &mut Value) {
    let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) else {
        return;
    };
    let mut lifted = Vec::with_capacity(children.len());
    for mut child in std::mem::take(children) {
        if !child.get("type").and_then(Value::as_str).is_some_and(is_text_block) {
            lift_block_images(&mut child);
            lifted.push(child);
            continue;
        }
        let has_image = child_nodes(&child).any(is_image);
        if !has_image {
            lifted.push(child);
            continue;
        }
        let inlines = child
            .get_mut("content")
            .and_then(Value::as_array_mut)
            .map(std::mem::take)
            .unwrap_or_default();
        let mut run = Vec::new();
        for inline in inlines {
            if is_image(&inline) {
                push_text_block(&child, &mut run, &mut lifted);
                lifted.push(inline);
            } else {
                run.push(inline);
            }
        }
        push_text_block(&child, &mut run, &mut lifted);
    }
    *children = lifted;
    // List items must open with a paragraph.
    if matches!(node.get("type").and_then(Value::as_str), Some("listItem" | "taskItem"))
        && let Some(children) = node.get_mut("content").and_then(Value::as_array_mut)
        && children.first().is_some_and(is_image)
    {
        children.insert(0, json!({ "type": "paragraph" }));
    }
}

fn is_image(node: &Value) -> bool {
    node.get("type").and_then(Value::as_str) == Some("image")
}

fn push_text_block(template: &Value, run: &mut Vec<Value>, out: &mut Vec<Value>) {
    let is_blank = run.iter().all(|n| {
        n.get("type").and_then(Value::as_str) == Some("hardBreak")
            || n.get("text")
                .and_then(Value::as_str)
                .is_some_and(|t| t.trim().is_empty())
    });
    let content = std::mem::take(run);
    if !is_blank {
        let mut block = template.clone();
        block["content"] = Value::Array(content);
        out.push(block);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ConfluenceLink {
    Page(String),
    Title { space_key: String, title: String },
}

/// Recognizes the address of a Confluence page, on the imported site or written without a host.
fn parse_confluence_link(href: &str, base_url: Option<&str>) -> Option<ConfluenceLink> {
    let href = href.trim();
    let path = match base_url.and_then(|base| href.strip_prefix(base)) {
        Some(rest) => rest,
        None => href,
    };
    if !path.starts_with('/') || path.starts_with("//") {
        return None;
    }
    let (path, query) = path.split('#').next()?.split_once('?').unwrap_or((path, ""));
    let path = path.split('#').next()?;
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    match parts.as_slice() {
        ["pages", "viewpage.action"] => url::form_urlencoded::parse(query.as_bytes())
            .find(|(key, _)| key == "pageId")
            .map(|(_, id)| ConfluenceLink::Page(id.into_owned())),
        ["spaces", _, "pages", id, ..] if !id.is_empty() => Some(ConfluenceLink::Page((*id).to_owned())),
        ["display", space, title] if !title.is_empty() => Some(ConfluenceLink::Title {
            space_key: decode_component(space),
            title: decode_component(title),
        }),
        _ => None,
    }
}

/// Adds one draft to Docs, returning its page and whether the page is new.
pub async fn promote_confluence_draft(
    actor: &User,
    project: &Project,
    draft: &ImportedDocDraft,
    force_new: bool,
) -> laravel::Result<(Page, bool)> {
    let batch = ConfluenceImportBatch::find_or_fail(draft.batch_id).await?;
    let options = batch_options(&batch);
    let mut report = ImportReport::default();
    promote_one(actor, project, &batch, &options, draft, force_new, &mut report).await
}

async fn promote_one(
    actor: &User,
    project: &Project,
    batch: &ConfluenceImportBatch,
    options: &ImportOptions,
    draft: &ImportedDocDraft,
    force_new: bool,
    report: &mut ImportReport,
) -> laravel::Result<(Page, bool)> {
    if !draft.is_visible_to(actor.id) {
        return Err(laravel::abort(404));
    }
    let promoter = Promoter::new(actor, project, batch, options).await?;
    let mut draft = draft.clone();
    let (page, created) = promoter.place(&mut draft, force_new).await?;
    promoter.finish(&mut draft, options.update_mode, report).await?;
    Ok((Page::find_or_fail(page.id).await?, created))
}

/// Adds several drafts of one batch to Docs right away. Large batches go through the queue instead.
pub async fn promote_confluence_batch(
    actor: &User,
    project: &Project,
    drafts: &[ImportedDocDraft],
) -> laravel::Result<Vec<Page>> {
    let Some(first) = drafts.first() else {
        return Ok(Vec::new());
    };
    let batch = ConfluenceImportBatch::find_or_fail(first.batch_id).await?;
    let options = batch_options(&batch);
    let promoter = Promoter::new(actor, project, &batch, &options).await?;
    let mut report = ImportReport::default();
    let mut placed = Vec::new();
    for draft in drafts
        .iter()
        .filter(|d| d.batch_id == batch.id && d.is_visible_to(actor.id))
    {
        let mut draft = draft.clone();
        promoter.place(&mut draft, false).await?;
        placed.push(draft);
    }
    for draft in &mut placed {
        promoter.finish(draft, options.update_mode, &mut report).await?;
    }
    promoted_pages(batch.id, actor.id).await
}

fn batch_options(batch: &ConfluenceImportBatch) -> ImportOptions {
    serde_json::from_value(batch.options_json.clone()).unwrap_or_default()
}

async fn promoted_pages(batch_id: u64, viewer_id: u64) -> laravel::Result<Vec<Page>> {
    let drafts = ImportedDocDraft::query()
        .filter(ImportedDocDraft::batch_id.eq(batch_id) & ImportedDocDraft::promotion_status.eq("done"))
        .order_by(ImportedDocDraft::id.asc())
        .limit(500)
        .get()
        .await?;
    let ids: Vec<u64> = drafts
        .iter()
        .filter(|d| d.is_visible_to(viewer_id))
        .filter_map(|d| d.page_id)
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Page::query()
        .filter(Page::id.is_in(&ids) & Page::deleted_at.is_null())
        .order_by(Page::id.asc())
        .get()
        .await
}

/// Works through the drafts of a batch: first gives each one a page, then fills the pages in. Stops
/// at `deadline`; the status on every draft tells the next run where to continue.
pub(super) async fn promote_pending(
    actor: &User,
    project: &Project,
    batch: &mut ConfluenceImportBatch,
    options: &ImportOptions,
    report: &mut ImportReport,
    deadline: Instant,
) -> laravel::Result<Step> {
    let snapshot_of_batch = batch.clone();
    let promoter = Promoter::new(actor, project, &snapshot_of_batch, options).await?;

    for (statuses, is_placing) in [(["pending", "pending"], true), (["created", "matched"], false)] {
        loop {
            let drafts = ImportedDocDraft::query()
                .filter(
                    ImportedDocDraft::batch_id.eq(batch.id)
                        & (ImportedDocDraft::promotion_status.eq(statuses[0])
                            | ImportedDocDraft::promotion_status.eq(statuses[1])),
                )
                .order_by(ImportedDocDraft::id.asc())
                .limit(DRAFTS_PER_QUERY)
                .get()
                .await?;
            if drafts.is_empty() {
                break;
            }
            for mut draft in drafts {
                if Instant::now() >= deadline {
                    return Ok(Step::Paused);
                }
                if is_placing {
                    if draft.is_visible_to(actor.id) {
                        promoter.place(&mut draft, false).await?;
                    } else {
                        report.page_issue(&draft.title, "restricted_to_importer", None);
                        update!(draft {
                            promotion_status: "skipped"
                        })
                        .await?;
                    }
                } else {
                    let mut updated = report.clone();
                    promoter.finish(&mut draft, options.update_mode, &mut updated).await?;
                    *report = updated;
                }
                let promoted = batch.pages_promoted + i32::from(!is_placing);
                update!(batch {
                    pages_promoted: promoted,
                    report_json: serde_json::to_value(&*report)?,
                })
                .await?;
                confluence_import::renew_lease(batch.id).await?;
            }
        }
    }
    Ok(Step::Finished)
}

pub async fn promote_confluence_draft_handler(
    Authenticated(user): Authenticated<User>,
    project: Project,
    imported_doc_draft: ImportedDocDraft,
    input: ValidRequest<PromoteDraftInput>,
) -> laravel::Result<Response> {
    if imported_doc_draft.project_id != project.id || !imported_doc_draft.is_visible_to(user.id) {
        return Err(laravel::abort(404));
    }
    authorize_promotion(&user, &project).await?;
    let (form, request) = input.into_parts();
    let Some(update_mode) = UpdateMode::parse(form.update_mode.as_deref()) else {
        invalid!(update_mode => "Choose how to handle pages that are already imported.");
    };

    let batch = ConfluenceImportBatch::find_or_fail(imported_doc_draft.batch_id).await?;
    let mut options = batch_options(&batch);
    options.update_mode = update_mode;
    let mut report = ImportReport::default();
    let (page, created) = promote_one(
        &user,
        &project,
        &batch,
        &options,
        &imported_doc_draft,
        form.force_new.unwrap_or(false),
        &mut report,
    )
    .await?;
    let url = page.url_for(page.project_id().await?);
    if wants_json(&request) {
        let body = json!({
            "page": { "id": page.id, "title": page.title, "url": url },
            "created": created,
            "updated": report.pages_updated > 0,
            "report": report.for_viewer(true),
        });
        return Ok(if created {
            Created(body).into_response()
        } else {
            Json(body).into_response()
        });
    }
    Ok(Redirect::to(url).into_response())
}

/// Queues adding a whole batch to Docs. Responds 202 while the work continues in the background.
pub async fn promote_confluence_batch_handler(
    Authenticated(user): Authenticated<User>,
    project: Project,
    confluence_import_batch: ConfluenceImportBatch,
    input: ValidRequest<PromoteBatchInput>,
) -> laravel::Result<Response> {
    if confluence_import_batch.project_id != project.id {
        return Err(laravel::abort(404));
    }
    authorize_promotion(&user, &project).await?;
    let (form, request) = input.into_parts();
    let Some(update_mode) = UpdateMode::parse(form.update_mode.as_deref()) else {
        invalid!(update_mode => "Choose how to handle pages that are already imported.");
    };

    let mut options = batch_options(&confluence_import_batch);
    options.update_mode = update_mode;
    options.target_space_id = form.target_space_id.or(options.target_space_id);
    options.target_parent_page_id = form.target_parent_page_id.or(options.target_parent_page_id);
    options.vietnamese = user.locale.starts_with("vi");
    resolve_import_target(&user, &project, options.target_space_id, options.target_parent_page_id).await?;

    let batch = confluence_import::start_promotion(&user, &confluence_import_batch, options).await?;
    if batch.status == "failed" {
        return Err(laravel::Error::msg(
            batch
                .error_message
                .unwrap_or_else(|| "The pages could not be added to Docs.".to_owned()),
        ));
    }

    if wants_json(&request) {
        let is_done = batch.status == "completed";
        let mut pages = Vec::new();
        if is_done {
            for page in promoted_pages(batch.id, user.id).await? {
                let url = page.url_for(page.project_id().await?);
                pages.push(json!({ "id": page.id, "title": page.title, "parent_id": page.parent_id, "url": url }));
            }
        }
        let status = if is_done {
            StatusCode::CREATED
        } else {
            StatusCode::ACCEPTED
        };
        return Ok((status, Json(json!({ "batch": batch, "pages": pages }))).into_response());
    }
    inertia::flash("toast", "Adding the imported pages to Docs.")?;
    Ok(Redirect::to(format!("/projects/{}/docs", project.id)).into_response())
}

#[laravel::query]
pub struct ConfluenceViewPageQuery {
    #[serde(rename = "pageId")]
    pub page_id: Option<String>,
}

/// Sends an old `/display/{space}/{title}` bookmark to the imported page.
pub async fn redirect_confluence_display(
    Authenticated(user): Authenticated<User>,
    Params((space_key, title)): Params<(String, String)>,
) -> laravel::Result<Response> {
    let spaced = title.replace('+', " ");
    let rows = db::query!(
        "SELECT s.page_id AS id FROM confluence_page_sources s
         JOIN pages p ON p.id = s.page_id AND p.deleted_at IS NULL
         WHERE lower(s.space_key) = lower({space_key})
           AND (lower(s.title) = lower({title}) OR lower(s.title) = lower({spaced}))
         ORDER BY s.page_id LIMIT 50"
    )
    .select_as::<IdRow>()
    .await?;
    redirect_to_first_visible(&user, rows).await
}

/// Sends an old `/pages/viewpage.action?pageId=` bookmark to the imported page.
pub async fn redirect_confluence_view_page(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<ConfluenceViewPageQuery>,
) -> laravel::Result<Response> {
    let external_id = query.page_id.unwrap_or_default();
    let rows = db::query!(
        "SELECT p.id FROM pages p
         WHERE p.external_source = 'confluence' AND p.external_id = {external_id} AND p.deleted_at IS NULL
         ORDER BY p.id LIMIT 50"
    )
    .select_as::<IdRow>()
    .await?;
    redirect_to_first_visible(&user, rows).await
}

/// The same answer for a page that does not exist and one the user may not see.
async fn redirect_to_first_visible(user: &User, rows: Vec<IdRow>) -> laravel::Result<Response> {
    for row in rows {
        if let Some(page) = Page::find(row.id as u64).await?
            && user.can(PagePolicy::view, &page).await?
        {
            let url = page.url_for(page.project_id().await?);
            return Ok(Redirect::to(url).into_response());
        }
    }
    Err(laravel::abort(404))
}

async fn authorize_promotion(user: &User, project: &Project) -> laravel::Result<()> {
    if user.can(ProjectPolicy::administer, project).await? {
        return Ok(());
    }
    user.authorize(PagePolicy::create_in_project, project).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_old_page_addresses_of_the_imported_site_only() {
        let base = Some("https://wiki.example.com/confluence");
        assert_eq!(
            parse_confluence_link(
                "https://wiki.example.com/confluence/pages/viewpage.action?pageId=42#top",
                base
            ),
            Some(ConfluenceLink::Page("42".to_owned()))
        );
        assert_eq!(
            parse_confluence_link("/display/ENG/Release+notes+%26+plan", base),
            Some(ConfluenceLink::Title {
                space_key: "ENG".to_owned(),
                title: "Release notes & plan".to_owned(),
            })
        );
        assert_eq!(
            parse_confluence_link("https://wiki.example.com/confluence/spaces/ENG/pages/7/Plan", base),
            Some(ConfluenceLink::Page("7".to_owned()))
        );
        assert_eq!(
            parse_confluence_link("https://other.example.com/display/ENG/Plan", base),
            None
        );
        assert_eq!(parse_confluence_link("//evil.example.com/display/ENG/Plan", base), None);
    }

    #[test]
    fn rewrites_files_and_says_which_ones_are_missing() {
        let mut doc = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [
            { "type": "text", "text": "Plan.pdf", "marks": [{ "type": "link", "attrs": { "href": "/staged/a" } }] },
            { "type": "text", "text": "Old.pdf", "marks": [{ "type": "link", "attrs": { "href": "/staged/b" } }] },
            { "type": "image", "attrs": { "src": "/staged/c", "alt": "Chart" } }
        ] }] });
        let files = HashMap::from([
            ("/staged/a".to_owned(), Some("/docs/1/assets/2".to_owned())),
            ("/staged/b".to_owned(), None),
            ("/staged/c".to_owned(), None),
        ]);
        rewrite_document(
            &mut doc,
            &Rewrite {
                files: &files,
                links: &HashMap::new(),
                references: &HashMap::new(),
                is_vietnamese: false,
            },
        );
        let inlines = doc["content"][0]["content"].as_array().unwrap();
        assert_eq!(inlines[0]["marks"][0]["attrs"]["href"], "/docs/1/assets/2");
        assert_eq!(inlines[1]["text"], "Old.pdf [file could not be imported]");
        assert!(inlines[1]["marks"].as_array().unwrap().is_empty());
        assert_eq!(inlines[2]["text"], "Chart [file could not be imported]");
    }

    #[test]
    fn images_move_out_of_paragraphs() {
        let image = json!({ "type": "image", "attrs": { "src": "/a.png" } });
        let mut doc = json!({ "type": "doc", "content": [
            { "type": "paragraph", "content": [{ "type": "text", "text": "Before" }, image, { "type": "text", "text": "After" }] },
            { "type": "bulletList", "content": [
                { "type": "listItem", "content": [{ "type": "paragraph", "content": [image] }] }
            ] }
        ] });
        lift_block_images(&mut doc);
        let kinds: Vec<&str> = doc["content"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["type"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["paragraph", "image", "paragraph", "bulletList"]);
        let item = &doc["content"][3]["content"][0]["content"];
        assert_eq!(item[0]["type"], "paragraph");
        assert_eq!(item[1]["type"], "image");
    }

    #[test]
    fn replies_join_the_thread_they_started_from() {
        let parents = HashMap::from([("1", None), ("2", Some("1")), ("3", Some("2")), ("4", Some("gone"))]);
        assert_eq!(thread_root("3", &parents), "1");
        assert_eq!(thread_root("4", &parents), "4");
    }
}
