//! Broadcast channels owned by this crate and who may listen to them.

use laravel::broadcast::{Channels, Member};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{
    Page, PageChangeRequest, PageChangeRequestPolicy, PageImportBatch, PageImportBatchPolicy, PagePolicy, PageSpace,
    PageSpacePolicy, User,
};

/// Live updates of pages, spaces, change requests and imports.
pub fn channels(channel: &mut Channels) {
    channel.presence("pages.{page}", page_presence);
    channel.private("pages.{page}", page_private);
    channel.private("spaces.{space}", space_private);
    channel.private("change-requests.{page_change_request}", change_request_private);
    channel.private("doc-imports.{page_import_batch}", doc_import_private);
}

async fn page_presence(page: Page, user: Authenticated<User>) -> laravel::Result<Option<Member>> {
    if page.is_deleted() || !user.can(PagePolicy::view, &page).await? {
        return Ok(None);
    }

    Ok(Some(Member::new(
        user.id.to_string(),
        json!({
            "id": user.id,
            "name": user.name,
            "avatar_url": user.avatar_url(),
        }),
    )?))
}

async fn page_private(page: Page, user: Authenticated<User>) -> laravel::Result<bool> {
    Ok(!page.is_deleted() && user.can(PagePolicy::view, &page).await?)
}

async fn space_private(space: PageSpace, user: Authenticated<User>) -> laravel::Result<bool> {
    user.can(PageSpacePolicy::view, &space).await
}

async fn change_request_private(
    page_change_request: PageChangeRequest,
    user: Authenticated<User>,
) -> laravel::Result<bool> {
    user.can(PageChangeRequestPolicy::view, &page_change_request).await
}

async fn doc_import_private(page_import_batch: PageImportBatch, user: Authenticated<User>) -> laravel::Result<bool> {
    user.can(PageImportBatchPolicy::view, &page_import_batch).await
}
