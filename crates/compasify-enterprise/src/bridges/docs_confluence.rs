use std::collections::HashMap;

use compasify_docs::http::handlers::pages::wants_json;
use compasify_docs::services::docs::{NewPage, create_page, descendant_ids, sync_page_logs, try_store_asset_bytes};
use compasify_richtext::tiptap;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::models::{
    ConfluenceImportBatch, ImportedDocDraft, Page, PageAccess, PagePolicy, Project, ProjectPolicy, User,
};
use crate::services::file_storage;

#[laravel::input]
#[validate(authenticated)]
pub struct PromoteDraftInput {
    pub force_new: Option<bool>,
}

/// Promotes a Confluence import draft into a project doc, copying its imported images into page assets.
pub async fn promote_confluence_draft(
    actor: &User,
    project: &Project,
    draft: &ImportedDocDraft,
    force_new: bool,
) -> laravel::Result<(Page, bool)> {
    if !force_new
        && let Some(existing) = Page::first_where(
            Page::organization_id.eq(project.organization_id)
                & Page::external_source.eq("confluence")
                & Page::external_id.eq(&draft.external_page_id)
                & Page::deleted_at.is_null(),
        )
        .await?
    {
        return Ok((existing, false));
    }

    let page = create_page(
        actor,
        NewPage {
            organization_id: project.organization_id,
            project: Some(project),
            parent_id: None,
            title: draft.title.clone(),
            icon_emoji: None,
            cover_color: None,
            access: PageAccess::Public,
            content_json: Some(draft.content_json.clone()),
            external: Some(("confluence", draft.external_page_id.clone())),
        },
    )
    .await?;

    let batch_disk = ConfluenceImportBatch::find(draft.batch_id)
        .await?
        .map(|b| b.storage_disk)
        .filter(|d| !d.trim().is_empty())
        .unwrap_or_else(|| "local".to_owned());

    let mut doc = page.content_json.clone();
    let prefix = format!("/projects/{}/confluence/imports/", draft.project_id);
    let mut rewrote = false;
    migrate_import_images(
        &mut doc,
        &prefix,
        draft.project_id,
        &batch_disk,
        &page,
        actor.id,
        &mut rewrote,
    )
    .await?;
    if !rewrote {
        return Ok((page, true));
    }

    let doc = tiptap::sanitize_doc_for_page(&doc);
    let html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
    let stripped = tiptap::extract_text(&doc);
    let pid = page.id as i64;
    let mut page = page;
    update!(page {
        content_json: doc.clone(),
        content_html: &html,
        content_stripped: Some(stripped.as_str()),
    })
    .await?;
    db::query!("UPDATE page_versions SET content_json = {doc}, content_html = {html} WHERE page_id = {pid}")
        .update()
        .await?;
    sync_page_logs(&page, &doc, actor.id).await?;
    Ok((page, true))
}

async fn migrate_import_images(
    node: &mut Value,
    prefix: &str,
    source_project_id: u64,
    batch_disk: &str,
    page: &Page,
    actor_id: u64,
    rewrote: &mut bool,
) -> laravel::Result<()> {
    if node.get("type").and_then(Value::as_str) == Some("image")
        && let Some(src) = node.pointer("/attrs/src").and_then(Value::as_str).map(str::to_owned)
        && let Some(rest) = src.strip_prefix(prefix)
    {
        let parts: Vec<&str> = rest.split('/').collect();
        if let [batch_id, "assets", filename] = parts.as_slice()
            && batch_id.chars().all(|c| c.is_ascii_digit())
            && !filename.contains("..")
        {
            let source = format!("confluence-imports/{source_project_id}/{batch_id}/{filename}");
            let disk = file_storage::disk_for_stored(batch_disk).await?;
            if disk.exists(&source).await? {
                let bytes = disk.get(&source).await?;
                match try_store_asset_bytes(page, actor_id, filename, &bytes).await? {
                    Ok(asset) => {
                        node["attrs"]["src"] = json!(asset.url());
                        *rewrote = true;
                    }
                    Err(rejection) => {
                        tracing::warn!(
                            page_id = page.id,
                            filename,
                            reason = %rejection.message,
                            "Skipped rejected Confluence import asset"
                        );
                        node["attrs"]["src"] = json!("");
                        *rewrote = true;
                    }
                }
            }
        }
    }

    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            Box::pin(migrate_import_images(
                child,
                prefix,
                source_project_id,
                batch_disk,
                page,
                actor_id,
                rewrote,
            ))
            .await?;
        }
    }
    Ok(())
}

pub async fn promote_confluence_batch(
    actor: &User,
    project: &Project,
    drafts: &[ImportedDocDraft],
) -> laravel::Result<Vec<Page>> {
    let mut by_external: HashMap<String, Page> = HashMap::new();
    for draft in drafts {
        let (page, _) = promote_confluence_draft(actor, project, draft, false).await?;
        by_external.insert(draft.external_page_id.clone(), page);
    }

    let parent_ids: Vec<String> = drafts
        .iter()
        .filter_map(|d| d.parent_external_id.clone())
        .filter(|id| !by_external.contains_key(id))
        .collect();
    if !parent_ids.is_empty() {
        for page in Page::query()
            .filter(
                Page::organization_id.eq(project.organization_id)
                    & Page::external_source.eq("confluence")
                    & Page::external_id.is_in(&parent_ids)
                    & Page::deleted_at.is_null(),
            )
            .get()
            .await?
        {
            if let Some(external_id) = page.external_id.clone() {
                by_external.entry(external_id).or_insert(page);
            }
        }
    }

    for draft in drafts {
        let Some(parent_external) = &draft.parent_external_id else {
            continue;
        };
        let (Some(child), Some(parent)) = (
            by_external.get(&draft.external_page_id),
            by_external.get(parent_external),
        ) else {
            continue;
        };
        if child.id == parent.id
            || child.parent_id == Some(parent.id)
            || parent.project_id().await? != Some(project.id)
            || descendant_ids(child.id).await?.contains(&parent.id)
        {
            continue;
        }
        let child_id = child.id as i64;
        let parent_id = parent.id as i64;
        db::query!("UPDATE pages SET parent_id = {parent_id} WHERE id = {child_id}")
            .update()
            .await?;
    }

    let mut pages_by_title: HashMap<String, String> = HashMap::new();
    for page in by_external.values() {
        pages_by_title
            .entry(page.title.trim().to_ascii_lowercase())
            .or_insert_with(|| page.url_for(Some(project.id)));
    }

    let ids: Vec<u64> = drafts
        .iter()
        .filter_map(|d| by_external.get(&d.external_page_id).map(|p| p.id))
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut promoted = Page::query().filter(Page::id.is_in(&ids)).get().await?;
    for page in &mut promoted {
        let mut doc = page.content_json.clone();
        let mut rewrote = false;
        rewrite_confluence_page_links(&mut doc, &pages_by_title, &mut rewrote);
        if rewrote {
            let clean_doc = tiptap::sanitize_doc_for_page(&doc);
            let html = tiptap::to_clean_html("", &clean_doc, true, &HashMap::new());
            let stripped = tiptap::extract_text(&clean_doc);
            let pid = page.id as i64;
            update!(page {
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
            sync_page_logs(page, &clean_doc, actor.id).await?;
        } else {
            sync_page_logs(page, &doc, actor.id).await?;
        }
    }

    Ok(promoted)
}

fn rewrite_confluence_page_links(node: &mut Value, by_title: &HashMap<String, String>, rewrote: &mut bool) {
    if let Some(marks) = node.get_mut("marks").and_then(Value::as_array_mut) {
        for mark in marks {
            if mark.get("type").and_then(Value::as_str) == Some("link")
                && let Some(href) = mark.pointer("/attrs/href").and_then(Value::as_str).map(str::to_owned)
                && let Some(title) = extract_confluence_display_title(&href)
                && let Some(target_url) = by_title.get(&title.to_ascii_lowercase())
            {
                mark["attrs"]["href"] = json!(target_url);
                *rewrote = true;
            }
        }
    }

    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            rewrite_confluence_page_links(child, by_title, rewrote);
        }
    }
}

fn extract_confluence_display_title(href: &str) -> Option<String> {
    let trimmed = href.trim();
    let path = if let Some(idx) = trimmed.find("://") {
        let rest = &trimmed[idx + 3..];
        &rest[rest.find('/')?..]
    } else {
        trimmed
    };
    let path_only = path.split(['?', '#']).next()?;
    let parts: Vec<&str> = path_only.trim_start_matches('/').split('/').collect();
    if let ["display", _space, raw_title] = parts.as_slice() {
        let decoded: String = url::form_urlencoded::parse(raw_title.as_bytes())
            .map(|(k, v)| {
                if v.is_empty() {
                    k.into_owned()
                } else {
                    format!("{k}={v}")
                }
            })
            .collect::<Vec<_>>()
            .join("&");
        let title = if decoded.is_empty() {
            raw_title.replace('+', " ")
        } else {
            decoded
        };
        let clean = title.trim().to_owned();
        if !clean.is_empty() {
            return Some(clean);
        }
    }
    None
}

pub async fn promote_confluence_draft_handler(
    Authenticated(user): Authenticated<User>,
    project: Project,
    imported_doc_draft: ImportedDocDraft,
    input: ValidRequest<PromoteDraftInput>,
) -> laravel::Result<Response> {
    if imported_doc_draft.project_id != project.id {
        return Err(laravel::abort(404));
    }
    authorize_promotion(&user, &project).await?;
    let (form, request) = input.into_parts();

    let (page, created) =
        promote_confluence_draft(&user, &project, &imported_doc_draft, form.force_new.unwrap_or(false)).await?;
    let url = page.url_for(Some(project.id));
    if wants_json(&request) {
        let body = json!({ "page": { "id": page.id, "title": page.title, "url": url }, "created": created });
        return Ok(if created {
            Created(body).into_response()
        } else {
            Json(body).into_response()
        });
    }
    Ok(Redirect::to(url).into_response())
}

pub async fn promote_confluence_batch_handler(
    Authenticated(user): Authenticated<User>,
    project: Project,
    confluence_import_batch: ConfluenceImportBatch,
    request: Request,
) -> laravel::Result<Response> {
    if confluence_import_batch.project_id != project.id {
        return Err(laravel::abort(404));
    }
    authorize_promotion(&user, &project).await?;

    let drafts = ImportedDocDraft::query()
        .filter(ImportedDocDraft::batch_id.eq(confluence_import_batch.id))
        .order_by(ImportedDocDraft::id.asc())
        .get()
        .await?;
    let pages = promote_confluence_batch(&user, &project, &drafts).await?;
    let payload: Vec<Value> = pages
        .iter()
        .map(|p| json!({ "id": p.id, "title": p.title, "parent_id": p.parent_id, "url": p.url_for(Some(project.id)) }))
        .collect();

    if wants_json(&request) {
        return Ok(Created(json!({ "pages": payload })).into_response());
    }
    inertia::flash("toast", format!("Promoted {} page(s) to Native Docs.", pages.len()))?;
    Ok(Redirect::to(format!("/projects/{}/docs", project.id)).into_response())
}

async fn authorize_promotion(user: &User, project: &Project) -> laravel::Result<()> {
    if user.can(ProjectPolicy::administer, project).await? {
        return Ok(());
    }
    user.authorize(PagePolicy::create_in_project, project).await
}
