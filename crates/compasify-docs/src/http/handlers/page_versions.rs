use laravel::http::{Created, Response};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde_json::json;

use crate::http::handlers::pages::{version_summary, versions_for, wants_json};
use crate::models::{Page, PageContentType, PagePolicy, PageVersion, PageVersionReason, User};
use crate::services::{docs, docs_approval_content, docs_diff, docs_notifications, docs_publishing, tiptap};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreVersionInput {
    pub version_name: Option<String>,
    pub version_note: Option<String>,
    pub notify_watchers: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateVersionInput {
    pub version_name: Sometimes<Option<String>>,
    pub version_note: Sometimes<Option<String>>,
}

#[laravel::query]
pub struct VersionDiffQuery {
    pub from: Option<u64>,
    pub to: Option<u64>,
}

pub(crate) fn normalize_version_name(raw: Option<String>) -> laravel::Result<Option<String>> {
    let Some(val) = raw else {
        return Ok(None);
    };
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > 160 {
        invalid!(version_name => "Version name must be 160 characters or fewer.");
    }
    Ok(Some(trimmed.to_owned()))
}

pub(crate) fn normalize_version_note(raw: Option<String>) -> laravel::Result<Option<String>> {
    let Some(val) = raw else {
        return Ok(None);
    };
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > 2000 {
        invalid!(version_note => "Version note must be 2000 characters or fewer.");
    }
    Ok(Some(trimmed.to_owned()))
}

pub async fn index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(json!({ "versions": versions_for(&page).await? })).into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::update, &page).await?;
    let is_json = wants_json(&request);

    let (version_name, version_note, notify_watchers) = if request.content().is_some_and(|b| !b.trim_ascii().is_empty())
    {
        let form: StoreVersionInput = request.validate().await?;
        (
            normalize_version_name(form.version_name)?,
            normalize_version_note(form.version_note)?,
            form.notify_watchers.unwrap_or(true),
        )
    } else {
        (None, None, true)
    };

    let published = docs_publishing::publish(page.id, &user, version_name.as_deref(), version_note.as_deref()).await;
    let mut version = match published {
        Ok(version) => version,
        Err(error) => return docs_publishing::approval_required_response(error),
    };
    version.load(PageVersion::author).await?;

    let notified_watchers = if notify_watchers {
        match docs_notifications::dispatch_page_published(
            &page,
            &user,
            version_name.as_deref(),
            version_note.as_deref(),
        )
        .await
        {
            Ok(count) => count,
            Err(err) => {
                tracing::warn!(page_id = page.id, error = %err, "Failed to dispatch watcher notifications on publish");
                0
            }
        }
    } else {
        0
    };

    crate::services::docs::dispatch_page_published_event(&page, user.id, version.version_number).await;

    if is_json {
        return Ok(Created(json!({
            "version": version_summary(&version),
            "notify_watchers": notify_watchers,
            "notified_watchers": notified_watchers,
        }))
        .into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_version: PageVersion,
) -> laravel::Result<Response> {
    if page_version.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    docs_approval_content::ensure_version_readable(&user, &page, &page_version).await?;
    page_version.load(PageVersion::author).await?;

    let mut payload = version_summary(&page_version);
    let content =
        crate::http::handlers::page_synced_blocks::redact_synced_blocks_for_viewer(&user, &page_version.content_json)
            .await?;
    payload["content_html"] = if content == page_version.content_json {
        json!(page_version.content_html)
    } else {
        json!(tiptap::to_clean_html(
            "",
            &content,
            true,
            &std::collections::HashMap::new()
        ))
    };
    payload["content_json"] = content;
    Ok(Json(payload).into_response())
}

pub async fn restore(
    Authenticated(user): Authenticated<User>,
    page: Page,
    page_version: PageVersion,
    request: Request,
) -> laravel::Result<Response> {
    if page_version.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    let restored = match docs::restore_version(&page, &page_version, &user).await? {
        Ok(page) => page,
        Err(err) => return Ok((StatusCode::CONFLICT, Json(err)).into_response()),
    };

    if wants_json(&request) {
        return Ok(Json(json!({
            "id": restored.id,
            "title": restored.title,
            "content_version": restored.content_version,
            "content_json": restored.content_json,
            "updated_at": restored.updated_at,
            "restored_from": page_version.version_number,
        }))
        .into_response());
    }
    let project_id = restored.project_id().await?;
    Ok(Redirect::to(restored.url_for(project_id)).into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: Page,
    mut page_version: PageVersion,
    request: Request,
) -> laravel::Result<Response> {
    if page.is_deleted() || page_version.page_id != page.id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    let is_json = wants_json(&request);
    let form: UpdateVersionInput = request.validate().await?;

    if let Sometimes::Present(raw_name) = form.version_name {
        let name = normalize_version_name(raw_name)?;
        update!(page_version {
            version_name: name.as_deref(),
        })
        .await?;
    }
    if let Sometimes::Present(raw_note) = form.version_note {
        let note = normalize_version_note(raw_note)?;
        update!(page_version {
            version_note: note.as_deref(),
        })
        .await?;
    }

    page_version.load(PageVersion::author).await?;
    if is_json {
        return Ok(Json(json!({ "version": version_summary(&page_version) })).into_response());
    }
    Ok(Redirect::back().into_response())
}

pub async fn diff(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<VersionDiffQuery>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    let Some(from_id) = query.from else {
        invalid!(from => "A 'from' version ID is required.");
    };

    let mut from_version = PageVersion::find(from_id).await?.or_abort(404)?;
    if from_version.page_id != page.id {
        return Err(laravel::abort(404));
    }
    docs_approval_content::ensure_version_readable(&user, &page, &from_version).await?;
    from_version.load(PageVersion::author).await?;

    from_version.content_json =
        crate::http::handlers::page_synced_blocks::redact_synced_blocks_for_viewer(&user, &from_version.content_json)
            .await?;

    // Without `to`, the version is compared with the page as it stands, leaving out what is still
    // only suggested, as the approval check does.
    let (to_version, result) = match query.to {
        Some(to_id) => {
            let mut to_version = PageVersion::find(to_id).await?.or_abort(404)?;
            if to_version.page_id != page.id {
                return Err(laravel::abort(404));
            }
            docs_approval_content::ensure_version_readable(&user, &page, &to_version).await?;
            to_version.load(PageVersion::author).await?;
            to_version.content_json = crate::http::handlers::page_synced_blocks::redact_synced_blocks_for_viewer(
                &user,
                &to_version.content_json,
            )
            .await?;
            let result = docs_diff::diff_documents(
                &from_version.title,
                &from_version.content_json,
                &to_version.title,
                &to_version.content_json,
            );
            (Some(to_version), result)
        }
        None => {
            // A sent version is compared with the page as a reviewer would be sent it now.
            let current = if from_version.snapshot_reason == PageVersionReason::Approval {
                if page.content_type == PageContentType::Database {
                    let shown = docs_approval_content::database_id_of(&page);
                    docs_approval_content::ensure_database_readable(&user, shown).await?;
                }
                docs_approval_content::reviewed_document(&page).await?
            } else {
                page.content_json.clone()
            };
            let current =
                crate::http::handlers::page_synced_blocks::redact_synced_blocks_for_viewer(&user, &current).await?;
            let result = docs_diff::diff_documents(
                &from_version.title,
                &tiptap::approved_document(&from_version.content_json),
                &page.title,
                &tiptap::approved_document(&current),
            );
            (None, result)
        }
    };

    Ok(Json(json!({
        "from_version": version_summary(&from_version),
        "to_version": to_version.as_ref().map(version_summary),
        "title_changed": result.title_changed,
        "old_title": result.old_title,
        "new_title": result.new_title,
        "blocks": result.blocks,
        "added_count": result.added_count,
        "removed_count": result.removed_count,
        "modified_count": result.modified_count,
        "unchanged_count": result.unchanged_count,
    }))
    .into_response())
}
