use std::collections::HashMap;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::Valid;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::events::PageCrdtDeltaBroadcast;
use crate::models::{Page, PagePolicy, User, space_requires_change_requests};
use crate::services::{docs, docs_approvals, docs_collab, docs_git_sync, docs_macros, tiptap};
use compasify_core::services::org_context::ensure_user_has_organization;

#[laravel::query]
pub struct ExcerptMacroQuery {
    pub page_id: Option<u64>,
    pub name: Option<String>,
}

#[laravel::query]
pub struct ContentByLabelQuery {
    pub labels: Option<String>,
    pub scope: Option<String>,
    pub parent_page_id: Option<u64>,
    pub limit: Option<usize>,
    pub current_page_id: Option<u64>,
    pub show_excerpt: Option<bool>,
}

#[laravel::query]
pub struct PropertiesReportQuery {
    pub labels: Option<String>,
    pub parent_page_id: Option<u64>,
    pub columns: Option<String>,
    pub limit: Option<usize>,
}

#[laravel::query]
pub struct InlineTasksReportQuery {
    pub scope: Option<String>,
    pub status: Option<String>,
    pub assignee_id: Option<u64>,
    pub page_id: Option<u64>,
    pub limit: Option<usize>,
}

#[derive(Deserialize)]
pub struct ToggleInlineTaskParams {
    pub task_key: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ToggleInlineTaskInput {
    pub checked: bool,
}

fn parse_csv(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

pub async fn excerpt(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<ExcerptMacroQuery>,
) -> laravel::Result<Json<Value>> {
    let target_page_id = query.page_id.unwrap_or(0);
    let resolved = docs_macros::resolve_excerpt_for_viewer(&user, target_page_id, query.name.as_deref()).await?;
    Ok(Json(json!({
        "restricted": resolved.restricted,
        "page_id": resolved.page_id,
        "page_title": resolved.page_title,
        "page_url": resolved.page_url,
        "excerpt_name": resolved.excerpt_name,
        "content_doc": resolved.content_doc,
        "content_json": resolved.content_doc,
    })))
}

pub async fn content_by_label(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<ContentByLabelQuery>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let labels = parse_csv(query.labels.as_deref());
    let scope = match query.scope.as_deref() {
        Some(s @ ("all" | "space" | "subtree")) => s,
        _ => "space",
    };
    let limit = query.limit.unwrap_or(20).clamp(1, 50);
    let show_excerpt = query.show_excerpt.unwrap_or(false);

    let current_page = match query.current_page_id {
        Some(pid) => match Page::find(pid).await? {
            Some(p) if p.organization_id == org.id && !p.is_deleted() => {
                if PagePolicy::view(&user, &p).await? != Access::allow() {
                    return Ok(Json(json!({ "pages": [] })));
                }
                Some(p)
            }
            _ => return Ok(Json(json!({ "pages": [] }))),
        },
        None => None,
    };

    let pages = docs_macros::query_content_by_label(
        &user,
        org.id,
        &labels,
        scope,
        query.parent_page_id,
        current_page.as_ref(),
        limit,
        show_excerpt,
    )
    .await?;

    Ok(Json(json!({ "pages": pages })))
}

pub async fn properties_report(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<PropertiesReportQuery>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let labels = parse_csv(query.labels.as_deref());
    let columns = parse_csv(query.columns.as_deref());
    let limit = query.limit.unwrap_or(20).clamp(1, 50);

    let rows = docs_macros::query_properties_report(&user, org.id, &labels, query.parent_page_id, limit).await?;
    Ok(Json(json!({ "rows": rows, "columns": columns })))
}

pub async fn inline_tasks(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<InlineTasksReportQuery>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let scope = match query.scope.as_deref() {
        Some(s @ ("all" | "space" | "page" | "mine")) => s,
        _ => "all",
    };
    let status = match query.status.as_deref() {
        Some(s @ ("pending" | "completed" | "all")) => s,
        _ => "pending",
    };
    let limit = query.limit.unwrap_or(50).clamp(1, 100);

    let scope_page = match query.page_id {
        Some(pid) => match Page::find(pid).await? {
            Some(p) if p.organization_id == org.id && !p.is_deleted() => {
                if PagePolicy::view(&user, &p).await? != Access::allow() {
                    return Ok(Json(json!({ "tasks": [] })));
                }
                Some(p)
            }
            _ => return Ok(Json(json!({ "tasks": [] }))),
        },
        None => None,
    };

    let tasks = docs_macros::query_inline_tasks(
        &user,
        org.id,
        scope,
        status,
        query.assignee_id,
        scope_page.as_ref(),
        limit,
    )
    .await?;

    Ok(Json(json!({ "tasks": tasks })))
}

pub async fn toggle_inline_task(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Params(params): Params<ToggleInlineTaskParams>,
    Valid(input): Valid<ToggleInlineTaskInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;

    let task_key = params.task_key.trim().to_owned();
    if task_key.is_empty() || task_key.len() > 64 {
        return Err(laravel::abort(404));
    }

    let page_id = page.id;
    let pid = page.id as i64;
    let actor_id = user.id as i64;
    let checked = input.checked;
    let now: Timestamp = laravel::now().into();

    let outcome = db::transaction(async |_| {
        let current = db::query!("SELECT * FROM pages WHERE id = {pid} FOR UPDATE")
            .select_one_as::<Page>()
            .await?
            .or_abort(404)?;
        if current.is_deleted() {
            return Err(laravel::abort(404));
        }
        if current
            .resolve_space()
            .await?
            .is_some_and(|space| space_requires_change_requests(&space))
        {
            return Ok(None);
        }

        let mut doc = current.content_json.clone();
        let mut counter = 0_i32;
        if !toggle_task_item_in_doc(&mut doc, &task_key, checked, &mut counter) {
            return Err(laravel::abort(404));
        }

        let clean_doc = tiptap::sanitize_doc_for_page(&doc);
        let content_html = tiptap::to_clean_html("", &clean_doc, true, &HashMap::new());
        let content_stripped = tiptap::extract_text(&clean_doc);
        let stripped = Some(content_stripped.as_str());

        db::query!(
            "UPDATE pages
             SET content_json = {clean_doc},
                 content_html = {content_html},
                 content_stripped = {stripped},
                 content_version = content_version + 1,
                 updated_by_id = {actor_id},
                 updated_at = {now}
             WHERE id = {pid}"
        )
        .update()
        .await?;

        db::query!(
            "UPDATE page_inline_tasks
             SET checked = {checked}, updated_at = {now}
             WHERE page_id = {pid} AND task_key = {task_key}"
        )
        .update()
        .await?;

        let crdt_bytes = docs_collab::sync_crdt_from_doc(page_id, &clean_doc).await?;

        let updated = Page::find_or_fail(page_id).await?;
        docs_approvals::follow_task_tick(page_id, current.content_version, updated.content_version).await?;
        docs::sync_page_logs(&updated, &clean_doc, user.id).await?;
        Ok(Some((updated, crdt_bytes)))
    })
    .await?;

    let Some((refreshed, crdt_bytes)) = outcome else {
        return Ok((
            StatusCode::CONFLICT,
            Json(json!({
                "change_request_required": true,
                "message": "Direct edits are disabled; use a Change Request.",
            })),
        )
            .into_response());
    };

    docs::broadcast_content(&refreshed, &user).await;
    let _ = broadcast::event(PageCrdtDeltaBroadcast {
        page_id: refreshed.id,
        actor_id: user.id,
        actor_name: user.name.clone(),
        update_b64: BASE64.encode(&crdt_bytes),
        content_version: refreshed.content_version,
        updated_at: refreshed.updated_at,
        reset: true,
    })
    .to_others()
    .await;
    if let Some(space_id) = refreshed.space_id
        && let Err(err) = docs_git_sync::dispatch_auto_push_if_enabled(space_id).await
    {
        tracing::warn!(space_id, error = %err, "Failed to dispatch git auto_push after task toggle");
    }

    Ok(Json(json!({
        "task_key": task_key,
        "checked": checked,
        "content_version": refreshed.content_version,
        "content_json": refreshed.content_json,
    }))
    .into_response())
}

fn toggle_task_item_in_doc(node: &mut Value, target_key: &str, checked: bool, counter: &mut i32) -> bool {
    if node.get("type").and_then(Value::as_str) == Some("taskItem") {
        let key = format!("t-{}", *counter);
        *counter += 1;
        if key == target_key {
            if let Some(obj) = node.as_object_mut() {
                let attrs = obj.entry("attrs").or_insert_with(|| json!({}));
                if let Some(attrs_obj) = attrs.as_object_mut() {
                    attrs_obj.insert("checked".to_owned(), Value::Bool(checked));
                } else {
                    *attrs = json!({ "checked": checked });
                }
            }
            return true;
        }
    }
    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            if toggle_task_item_in_doc(child, target_key, checked, counter) {
                return true;
            }
        }
    }
    false
}
