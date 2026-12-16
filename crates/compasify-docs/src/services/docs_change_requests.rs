use std::collections::HashMap;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};
use laravel::auth::Authorizable;
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Doc, ReadTxn, StateVector, Transact, Update};

use crate::events::page_events::{ChangeRequestCrdtDeltaBroadcast, PageChangeRequestUpdated, PageCrdtDeltaBroadcast};
use crate::models::{
    Page, PageChangeRequest, PageChangeRequestComment, PageChangeRequestPolicy, PageChangeRequestStatus, PagePolicy,
    PageSpace, PageVersion, PageVersionReason, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs_collab::{
    ChangeRequestDeltaOutcome, CollabError, apply_change_request_delta, sync_crdt_from_doc, tiptap_json_to_yrs_bytes,
    yrs_bytes_to_tiptap_json,
};
use crate::services::{docs, docs_diff, docs_git_sync, tiptap};

#[derive(db::FromRow)]
struct IdRow {
    #[allow(dead_code)]
    id: i64,
}

#[derive(db::FromRow)]
struct DraftCrdtRow {
    draft_content_crdt: Option<Vec<u8>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StaleBaseConflict {
    pub conflict: bool,
    pub stale_base: bool,
    pub current_version: i32,
    pub base_content_version: i32,
}

#[derive(Debug)]
pub enum MergeOutcome {
    Merged {
        change_request: PageChangeRequest,
        page: Page,
        version: PageVersion,
    },
    StaleBase(StaleBaseConflict),
}

#[derive(Clone, Debug, Serialize)]
pub struct ChangeRequestCollabState {
    pub change_request_id: u64,
    pub page_id: u64,
    pub state_b64: String,
    pub state_vector_b64: String,
    pub draft_version: i32,
    pub status: PageChangeRequestStatus,
    pub can_edit: bool,
}

pub fn change_request_summary_dto(cr: &PageChangeRequest, live_content_version: Option<i32>) -> Value {
    let stale_base = live_content_version.is_some_and(|v| v != cr.base_content_version);
    json!({
        "id": cr.id,
        "organization_id": cr.organization_id,
        "space_id": cr.space_id,
        "page_id": cr.page_id,
        "title": cr.title,
        "description": cr.description,
        "status": cr.status,
        "base_content_version": cr.base_content_version,
        "stale_base": stale_base,
        "draft_title": cr.draft_title,
        "draft_version": cr.draft_version,
        "author_id": cr.author_id,
        "author": cr.author.to_summary(),
        "reviewer_id": cr.reviewer_id,
        "reviewer": cr.reviewer.as_ref().map(|u| u.to_summary()),
        "merged_by_id": cr.merged_by_id,
        "merger": cr.merger.as_ref().map(|u| u.to_summary()),
        "merged_version_id": cr.merged_version_id,
        "approved_at": cr.approved_at,
        "merged_at": cr.merged_at,
        "closed_at": cr.closed_at,
        "created_at": cr.created_at,
        "updated_at": cr.updated_at,
    })
}

pub fn change_request_detail_dto(
    cr: &PageChangeRequest,
    live_page: &Page,
    comments: &[PageChangeRequestComment],
) -> Value {
    let mut dto = change_request_summary_dto(cr, Some(live_page.content_version));
    let diff = docs_diff::diff_documents(
        &live_page.title,
        &live_page.content_json,
        &cr.draft_title,
        &cr.draft_content_json,
    );
    dto["base_content_json"] = cr.base_content_json.clone();
    dto["draft_content_json"] = cr.draft_content_json.clone();
    dto["live_content_version"] = json!(live_page.content_version);
    dto["diff"] = serde_json::to_value(&diff).unwrap_or_else(|_| json!({}));
    dto["comments"] = json!(comments.iter().map(comment_dto).collect::<Vec<_>>());
    dto
}

pub fn comment_dto(comment: &PageChangeRequestComment) -> Value {
    json!({
        "id": comment.id,
        "change_request_id": comment.change_request_id,
        "author_id": comment.author_id,
        "author": comment.author.to_summary(),
        "body": comment.body,
        "created_at": comment.created_at,
        "updated_at": comment.updated_at,
    })
}

pub async fn list_for_page(user: &User, page: &Page) -> laravel::Result<Vec<Value>> {
    user.authorize(PagePolicy::view, page).await?;
    let is_guest = PagePolicy::membership(user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());

    let crs = PageChangeRequest::query()
        .filter(PageChangeRequest::page_id.eq(page.id))
        .with((
            PageChangeRequest::author,
            PageChangeRequest::reviewer,
            PageChangeRequest::merger,
        ))
        .order_by(PageChangeRequest::created_at.desc())
        .order_by(PageChangeRequest::id.desc())
        .limit(100)
        .get()
        .await?;

    Ok(crs
        .iter()
        .map(|cr| {
            let mut dto = change_request_summary_dto(cr, Some(page.content_version));
            if is_guest {
                redact_guest_emails(&mut dto);
            }
            dto
        })
        .collect())
}

pub async fn get_detail(user: &User, page: &Page, cr: &PageChangeRequest) -> laravel::Result<Value> {
    if cr.page_id != page.id || cr.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(PageChangeRequestPolicy::view, cr).await?;
    let mut loaded = PageChangeRequest::find_or_fail(cr.id).await?;
    loaded
        .load((
            PageChangeRequest::author,
            PageChangeRequest::reviewer,
            PageChangeRequest::merger,
        ))
        .await?;

    let comments = PageChangeRequestComment::query()
        .filter(PageChangeRequestComment::change_request_id.eq(cr.id))
        .with(PageChangeRequestComment::author)
        .order_by(PageChangeRequestComment::created_at.asc())
        .order_by(PageChangeRequestComment::id.asc())
        .get()
        .await?;

    let mut dto = change_request_detail_dto(&loaded, page, &comments);
    let is_guest = PagePolicy::membership(user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    if is_guest {
        redact_guest_emails(&mut dto);
    }
    Ok(dto)
}

pub async fn create_change_request(
    actor: &User,
    page: &Page,
    title: String,
    description: Option<String>,
    draft_title: Option<String>,
    draft_content_json: Option<Value>,
    request: Option<&Request>,
) -> laravel::Result<PageChangeRequest> {
    actor.authorize(PageChangeRequestPolicy::create, page).await?;

    let clean_title = title.trim();
    if clean_title.is_empty() || clean_title.chars().count() > 240 {
        invalid!(title => "Change request title must be between 1 and 240 characters.");
    }
    let clean_title = clean_title.to_owned();
    let clean_desc = description.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty());

    let space = resolve_page_space_for_cr(actor, page).await?;

    let next_draft_title = draft_title
        .as_deref()
        .map(docs::normalize_title)
        .unwrap_or_else(|| page.title.clone());
    let next_draft_doc = match draft_content_json {
        Some(raw) => {
            if raw.get("type").and_then(Value::as_str) != Some("doc") {
                invalid!(draft_content_json => "Draft content must be a TipTap document.");
            }
            tiptap::sanitize_doc_for_page(&raw)
        }
        None => page.content_json.clone(),
    };

    let crdt_bytes = tiptap_json_to_yrs_bytes(&next_draft_doc)
        .map_err(|err| laravel::Error::msg(format!("Failed to initialize CRDT draft state: {err}")))?;

    let mut cr = db::transaction(async |_| {
        let cr = create!(PageChangeRequest {
            organization_id: page.organization_id,
            space_id: space.id,
            page_id: page.id,
            title: &clean_title,
            description: clean_desc.as_deref(),
            status: PageChangeRequestStatus::Open,
            base_content_version: page.content_version,
            base_content_json: page.content_json.clone(),
            draft_title: &next_draft_title,
            draft_content_json: next_draft_doc.clone(),
            draft_version: 1,
            author_id: actor.id,
        })
        .await?;

        let cr_id = cr.id as i64;
        db::query!("UPDATE page_change_requests SET draft_content_crdt = {crdt_bytes} WHERE id = {cr_id}")
            .update()
            .await?;

        Ok(cr)
    })
    .await?;

    cr.load((
        PageChangeRequest::author,
        PageChangeRequest::reviewer,
        PageChangeRequest::merger,
    ))
    .await?;

    record_audit(
        request,
        page.organization_id,
        actor.id,
        "change_request.created",
        Some("page_change_request"),
        Some(cr.id),
        format!(
            "Opened change request #{} '{}' on page '{}'",
            cr.id, cr.title, page.title
        ),
        json!({
            "page_id": page.id,
            "change_request_id": cr.id,
            "base_content_version": cr.base_content_version,
        }),
    )
    .await?;

    broadcast_cr_updated(&cr, actor.id).await;
    Ok(cr)
}

#[allow(clippy::too_many_arguments)]
pub async fn update_change_request(
    actor: &User,
    page: &Page,
    cr: &mut PageChangeRequest,
    title: Option<String>,
    description: Option<Option<String>>,
    draft_title: Option<String>,
    draft_content_json: Option<Value>,
) -> laravel::Result<PageChangeRequest> {
    if cr.page_id != page.id || cr.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    actor.authorize(PageChangeRequestPolicy::update, cr).await?;

    if let Some(raw_title) = title {
        let trimmed = raw_title.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 240 {
            invalid!(title => "Change request title must be between 1 and 240 characters.");
        }
        update!(cr { title: trimmed }).await?;
    }

    if let Some(desc_opt) = description {
        let clean = desc_opt.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty());
        update!(cr {
            description: clean.as_deref(),
        })
        .await?;
    }

    let next_draft_title = draft_title.map(|t| docs::normalize_title(&t));
    let next_draft_doc = match draft_content_json {
        Some(raw) => {
            if raw.get("type").and_then(Value::as_str) != Some("doc") {
                invalid!(draft_content_json => "Draft content must be a TipTap document.");
            }
            Some(tiptap::sanitize_doc_for_page(&raw))
        }
        None => None,
    };

    let mut reset_crdt_bytes: Option<Vec<u8>> = None;

    if let Some(final_doc) = next_draft_doc {
        let cr_id = cr.id as i64;
        let final_title = next_draft_title.unwrap_or_else(|| cr.draft_title.clone());
        let crdt_bytes = tiptap_json_to_yrs_bytes(&final_doc)
            .map_err(|err| laravel::Error::msg(format!("Failed to serialize CRDT draft state: {err}")))?;
        let now: Timestamp = laravel::now().into();

        db::transaction(async |_| {
            db::query!("SELECT id FROM page_change_requests WHERE id = {cr_id} FOR UPDATE")
                .select_as::<IdRow>()
                .await?;
            db::query!(
                "UPDATE page_change_requests
                 SET draft_title = {final_title},
                     draft_content_json = {final_doc},
                     draft_content_crdt = {crdt_bytes},
                     draft_version = draft_version + 1,
                     updated_at = {now}
                 WHERE id = {cr_id}"
            )
            .update()
            .await?;
            Ok(())
        })
        .await?;

        reset_crdt_bytes = Some(crdt_bytes);
    } else if let Some(final_title) = next_draft_title {
        let cr_id = cr.id as i64;
        let now: Timestamp = laravel::now().into();

        db::transaction(async |_| {
            db::query!("SELECT id FROM page_change_requests WHERE id = {cr_id} FOR UPDATE")
                .select_as::<IdRow>()
                .await?;
            db::query!(
                "UPDATE page_change_requests
                 SET draft_title = {final_title},
                     updated_at = {now}
                 WHERE id = {cr_id}"
            )
            .update()
            .await?;
            Ok(())
        })
        .await?;
    }

    let mut refreshed = PageChangeRequest::find_or_fail(cr.id).await?;
    refreshed
        .load((
            PageChangeRequest::author,
            PageChangeRequest::reviewer,
            PageChangeRequest::merger,
        ))
        .await?;
    *cr = refreshed.clone();

    if let Some(new_crdt) = reset_crdt_bytes {
        let _ = broadcast::event(ChangeRequestCrdtDeltaBroadcast {
            change_request_id: cr.id,
            page_id: cr.page_id,
            actor_id: actor.id,
            update_b64: BASE64_STANDARD.encode(&new_crdt),
            draft_version: cr.draft_version,
            reset: true,
        })
        .await;
    }

    broadcast_cr_updated(cr, actor.id).await;
    Ok(refreshed)
}

pub async fn get_collab_state(
    user: &User,
    page: &Page,
    cr: &PageChangeRequest,
) -> laravel::Result<ChangeRequestCollabState> {
    if cr.page_id != page.id || cr.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(PageChangeRequestPolicy::view, cr).await?;
    let can_edit = user.can(PageChangeRequestPolicy::update, cr).await?;

    let cr_id_i64 = cr.id as i64;
    let row = db::query!("SELECT draft_content_crdt FROM page_change_requests WHERE id = {cr_id_i64}")
        .select_one_as::<DraftCrdtRow>()
        .await?;

    let state_bytes = match row.and_then(|r| r.draft_content_crdt).filter(|b| !b.is_empty()) {
        Some(bytes) => bytes,
        None => {
            let initialized = tiptap_json_to_yrs_bytes(&cr.draft_content_json)
                .map_err(|err| laravel::Error::msg(format!("Failed to initialize CRDT draft state: {err}")))?;
            db::query!(
                "UPDATE page_change_requests SET draft_content_crdt = {initialized} WHERE id = {cr_id_i64} AND draft_content_crdt IS NULL"
            )
            .update()
            .await?;
            initialized
        }
    };

    let doc = Doc::new();
    if let Ok(update) = Update::decode_v1(&state_bytes) {
        let mut txn = doc.transact_mut();
        let _ = txn.apply_update(update);
    }
    let txn = doc.transact();
    let encoded_state = txn.encode_state_as_update_v1(&StateVector::default());
    let encoded_sv = txn.state_vector().encode_v1();

    Ok(ChangeRequestCollabState {
        change_request_id: cr.id,
        page_id: cr.page_id,
        state_b64: BASE64_STANDARD.encode(encoded_state),
        state_vector_b64: BASE64_STANDARD.encode(encoded_sv),
        draft_version: cr.draft_version,
        status: cr.status,
        can_edit,
    })
}

pub async fn apply_collab_delta(
    actor: &User,
    page: &Page,
    cr: &PageChangeRequest,
    update_b64: &str,
) -> laravel::Result<Result<ChangeRequestDeltaOutcome, CollabError>> {
    if cr.page_id != page.id || cr.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    actor.authorize(PageChangeRequestPolicy::update, cr).await?;
    apply_change_request_delta(cr.id, actor, update_b64).await
}

pub async fn add_comment(
    actor: &User,
    page: &Page,
    cr: &PageChangeRequest,
    body: String,
) -> laravel::Result<PageChangeRequestComment> {
    if cr.page_id != page.id || cr.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    actor.authorize(PageChangeRequestPolicy::comment, cr).await?;

    let clean_body = body.trim();
    if clean_body.is_empty() || clean_body.chars().count() > 5000 {
        invalid!(body => "Comment body must be between 1 and 5000 characters.");
    }

    let mut comment = create!(PageChangeRequestComment {
        organization_id: cr.organization_id,
        change_request_id: cr.id,
        author_id: actor.id,
        body: clean_body,
    })
    .await?;
    comment.load(PageChangeRequestComment::author).await?;

    broadcast_cr_updated(cr, actor.id).await;
    Ok(comment)
}

pub async fn approve_change_request(
    actor: &User,
    page: &Page,
    cr: &mut PageChangeRequest,
    request: Option<&Request>,
) -> laravel::Result<PageChangeRequest> {
    if cr.page_id != page.id || cr.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    actor.authorize(PageChangeRequestPolicy::approve, cr).await?;

    let now: Timestamp = laravel::now().into();
    update!(cr {
        status: PageChangeRequestStatus::Approved,
        reviewer_id: Some(actor.id),
        approved_at: Some(now),
    })
    .await?;

    cr.load((
        PageChangeRequest::author,
        PageChangeRequest::reviewer,
        PageChangeRequest::merger,
    ))
    .await?;

    record_audit(
        request,
        cr.organization_id,
        actor.id,
        "change_request.approved",
        Some("page_change_request"),
        Some(cr.id),
        format!("Approved change request #{} '{}'", cr.id, cr.title),
        json!({ "page_id": cr.page_id, "change_request_id": cr.id }),
    )
    .await?;

    broadcast_cr_updated(cr, actor.id).await;
    Ok(cr.clone())
}

pub async fn merge_change_request(
    actor: &User,
    page: &Page,
    cr: &PageChangeRequest,
    force_overwrite: bool,
    request: Option<&Request>,
) -> laravel::Result<MergeOutcome> {
    if cr.page_id != page.id || cr.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    actor.authorize(PageChangeRequestPolicy::merge, cr).await?;

    let page_id = page.id;
    let pid_i64 = page.id as i64;
    let cr_id = cr.id;
    let cr_id_i64 = cr.id as i64;
    let actor_id = actor.id;
    let actor_id_i64 = actor.id as i64;
    let now: Timestamp = laravel::now().into();

    enum TxResult {
        Stale(StaleBaseConflict),
        Merged {
            cr: PageChangeRequest,
            page: Page,
            version: PageVersion,
            crdt_bytes: Vec<u8>,
            propagations: Vec<crate::http::handlers::page_synced_blocks::SyncedBlockPropagation>,
        },
    }

    let tx_outcome = db::transaction(async |_| {
        db::query!("SELECT id FROM pages WHERE id = {pid_i64} FOR UPDATE")
            .select_as::<IdRow>()
            .await?;
        db::query!("SELECT id FROM page_change_requests WHERE id = {cr_id_i64} FOR UPDATE")
            .select_as::<IdRow>()
            .await?;

        let current_page = Page::find_or_fail(page_id).await?;
        let current_cr = PageChangeRequest::find_or_fail(cr_id).await?;

        actor.authorize(PageChangeRequestPolicy::merge, &current_cr).await?;

        if current_page.content_version != current_cr.base_content_version && !force_overwrite {
            return Ok(TxResult::Stale(StaleBaseConflict {
                conflict: true,
                stale_base: true,
                current_version: current_page.content_version,
                base_content_version: current_cr.base_content_version,
            }));
        }

        let crdt_row = db::query!("SELECT draft_content_crdt FROM page_change_requests WHERE id = {cr_id_i64}")
            .select_one_as::<DraftCrdtRow>()
            .await?;

        let raw_doc = match crdt_row.and_then(|r| r.draft_content_crdt).filter(|b| !b.is_empty()) {
            Some(bytes) => yrs_bytes_to_tiptap_json(&bytes).unwrap_or_else(|_| current_cr.draft_content_json.clone()),
            None => current_cr.draft_content_json.clone(),
        };
        let mut clean_doc = tiptap::sanitize_doc_for_page(&raw_doc);
        let propagations = crate::http::handlers::page_synced_blocks::sanitize_and_propagate_on_page_save(
            actor,
            &current_page,
            &mut clean_doc,
        )
        .await?;
        let next_title = docs::normalize_title(&current_cr.draft_title);
        let next_slug = docs::slugify(&next_title);
        let content_html = tiptap::to_clean_html("", &clean_doc, true, &HashMap::new());
        let content_stripped = tiptap::extract_text(&clean_doc);
        let stripped_opt = Some(content_stripped.clone());

        let next_version_number =
            db::query!("SELECT COALESCE(MAX(version_number), 0) + 1 FROM page_versions WHERE page_id = {pid_i64}")
                .scalar::<i32>()
                .await?
                .unwrap_or(1);

        let version_name = format!("CR #{}: {}", current_cr.id, current_cr.title)
            .chars()
            .take(160)
            .collect::<String>();

        let version = create!(PageVersion {
            organization_id: current_page.organization_id,
            page_id: current_page.id,
            version_number: next_version_number,
            title: &next_title,
            content_json: clean_doc.clone(),
            content_html: &content_html,
            content_stripped: stripped_opt.as_deref(),
            snapshot_reason: PageVersionReason::Manual,
            version_name: Some(version_name.as_str()),
            version_note: current_cr.description.as_deref(),
            created_by_id: actor_id,
            created_at: now,
        })
        .await?;

        db::query!(
            "UPDATE pages
             SET title = {next_title},
                 slug = {next_slug},
                 content_json = {clean_doc},
                 content_html = {content_html},
                 content_stripped = {stripped_opt},
                 content_version = content_version + 1,
                 updated_by_id = {actor_id_i64},
                 updated_at = {now}
             WHERE id = {pid_i64}"
        )
        .update()
        .await?;

        let crdt_bytes = sync_crdt_from_doc(page_id, &clean_doc).await?;

        let refreshed_page = Page::find_or_fail(page_id).await?;
        docs::sync_page_logs(&refreshed_page, &clean_doc, actor_id).await?;

        let version_id_i64 = version.id as i64;
        db::query!(
            "UPDATE page_change_requests
             SET status = 'merged',
                 reviewer_id = COALESCE(reviewer_id, {actor_id_i64}),
                 approved_at = COALESCE(approved_at, {now}),
                 merged_by_id = {actor_id_i64},
                 merged_at = {now},
                 merged_version_id = {version_id_i64},
                 updated_at = {now}
             WHERE id = {cr_id_i64}"
        )
        .update()
        .await?;

        let refreshed_cr = PageChangeRequest::find_or_fail(cr_id).await?;
        Ok(TxResult::Merged {
            cr: refreshed_cr,
            page: refreshed_page,
            version,
            crdt_bytes,
            propagations,
        })
    })
    .await?;

    match tx_outcome {
        TxResult::Stale(conflict) => Ok(MergeOutcome::StaleBase(conflict)),
        TxResult::Merged {
            cr: mut merged_cr,
            page: mut updated_page,
            version,
            crdt_bytes,
            propagations,
        } => {
            crate::http::handlers::page_synced_blocks::emit_synced_block_propagations(&propagations).await;
            merged_cr
                .load((
                    PageChangeRequest::author,
                    PageChangeRequest::reviewer,
                    PageChangeRequest::merger,
                ))
                .await?;

            docs::on_page_content_or_title_changed(&mut updated_page, actor.id).await?;

            record_audit(
                request,
                updated_page.organization_id,
                actor.id,
                "change_request.merged",
                Some("page"),
                Some(updated_page.id),
                format!(
                    "Merged change request #{} '{}' into page '{}'",
                    merged_cr.id, merged_cr.title, updated_page.title
                ),
                json!({
                    "change_request_id": merged_cr.id,
                    "page_id": updated_page.id,
                    "merged_version_id": version.id,
                    "new_content_version": updated_page.content_version,
                    "force_overwrite": force_overwrite,
                }),
            )
            .await?;

            docs::broadcast_content(&updated_page, actor).await;
            let _ = broadcast::event(PageCrdtDeltaBroadcast {
                page_id: updated_page.id,
                actor_id: actor.id,
                actor_name: actor.name.clone(),
                update_b64: BASE64_STANDARD.encode(&crdt_bytes),
                content_version: updated_page.content_version,
                updated_at: updated_page.updated_at,
                reset: true,
            })
            .await;
            broadcast_cr_updated(&merged_cr, actor.id).await;

            if let Err(err) = docs_git_sync::dispatch_auto_push_if_enabled(merged_cr.space_id).await {
                tracing::warn!(
                    space_id = merged_cr.space_id,
                    error = %err,
                    "Failed to dispatch git auto_push after change request merge"
                );
            }

            Ok(MergeOutcome::Merged {
                change_request: merged_cr,
                page: updated_page,
                version,
            })
        }
    }
}

pub async fn close_change_request(
    actor: &User,
    page: &Page,
    cr: &mut PageChangeRequest,
    request: Option<&Request>,
) -> laravel::Result<PageChangeRequest> {
    if cr.page_id != page.id || cr.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    actor.authorize(PageChangeRequestPolicy::close, cr).await?;

    let now: Timestamp = laravel::now().into();
    update!(cr {
        status: PageChangeRequestStatus::Closed,
        closed_at: Some(now),
    })
    .await?;

    cr.load((
        PageChangeRequest::author,
        PageChangeRequest::reviewer,
        PageChangeRequest::merger,
    ))
    .await?;

    record_audit(
        request,
        cr.organization_id,
        actor.id,
        "change_request.closed",
        Some("page_change_request"),
        Some(cr.id),
        format!("Closed change request #{} '{}'", cr.id, cr.title),
        json!({ "page_id": cr.page_id, "change_request_id": cr.id }),
    )
    .await?;

    broadcast_cr_updated(cr, actor.id).await;
    Ok(cr.clone())
}

async fn resolve_page_space_for_cr(actor: &User, page: &Page) -> laravel::Result<PageSpace> {
    if let Some(sp) = page.resolve_space().await? {
        return Ok(sp);
    }
    if let Some(proj) = page.project().await? {
        return crate::services::docs_spaces::ensure_project_space(&proj, actor.id).await;
    }
    crate::services::docs_spaces::ensure_default_workspace_space(page.organization_id, actor.id).await
}

async fn broadcast_cr_updated(cr: &PageChangeRequest, actor_id: u64) {
    let _ = broadcast::event(PageChangeRequestUpdated {
        page_id: cr.page_id,
        change_request_id: cr.id,
        status: cr.status.as_str().to_owned(),
        actor_id,
    })
    .to_others()
    .await;
}

fn redact_guest_emails(val: &mut Value) {
    for field in ["author", "reviewer", "merger"] {
        if let Some(obj) = val.get_mut(field).and_then(Value::as_object_mut) {
            obj.insert("email".to_owned(), Value::Null);
        }
    }
    if let Some(comments) = val.get_mut("comments").and_then(Value::as_array_mut) {
        for c in comments {
            if let Some(obj) = c.get_mut("author").and_then(Value::as_object_mut) {
                obj.insert("email".to_owned(), Value::Null);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn record_audit(
    request: Option<&Request>,
    organization_id: u64,
    actor_id: u64,
    action: &str,
    target_type: Option<&str>,
    target_id: Option<u64>,
    summary: String,
    diff: Value,
) -> laravel::Result<()> {
    match request {
        Some(req) => {
            AuditLogger::record_from_request(
                req,
                organization_id,
                actor_id,
                "docs",
                action,
                target_type,
                target_id,
                summary,
                diff,
            )
            .await?;
        }
        None => {
            AuditLogger::record(
                organization_id,
                Some(actor_id),
                "docs",
                action,
                target_type,
                target_id,
                summary,
                diff,
                None,
            )
            .await?;
        }
    }
    Ok(())
}
