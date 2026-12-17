use laravel::broadcast::{Channels, Member};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{
    BulkOperationJob, BulkOperationJobPolicy, ImportJob, ImportJobPolicy, Issue, IssuePolicy, Page, PageChangeRequest,
    PageChangeRequestPolicy, PageImportBatch, PageImportBatchPolicy, PagePolicy, PageSpace, PageSpacePolicy, Project,
    ProjectPolicy, User,
};

pub fn routes(channel: &mut Channels) {
    channel.presence("issues.{issue}", issue_presence);
    channel.private("issues.{issue}", issue_private);
    channel.presence("pages.{page}", page_presence);
    channel.private("pages.{page}", page_private);
    channel.private("spaces.{space}", space_private);
    channel.private("change-requests.{page_change_request}", change_request_private);
    channel.private("doc-imports.{page_import_batch}", doc_import_private);
    channel.private("users.{user}", user_private);
    channel.presence("projects.{project}.board", board_presence);
    channel.private("projects.{project}.board", board_private);
    channel.private("imports.{import_job}", import_private);
    channel.private("bulk-jobs.{bulk_operation_job}", bulk_job_private);
}

async fn issue_presence(issue: Issue, user: Authenticated<User>) -> laravel::Result<Option<Member>> {
    if !user.can(IssuePolicy::view, &issue).await? {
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

async fn issue_private(issue: Issue, user: Authenticated<User>) -> laravel::Result<bool> {
    user.can(IssuePolicy::view, &issue).await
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

async fn user_private(Params(target_user_id): Params<u64>, user: Authenticated<User>) -> bool {
    user.id == target_user_id
}

async fn board_presence(project: Project, user: Authenticated<User>) -> laravel::Result<Option<Member>> {
    if !user.can(ProjectPolicy::browse, &project).await? {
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

async fn board_private(project: Project, user: Authenticated<User>) -> laravel::Result<bool> {
    user.can(ProjectPolicy::browse, &project).await
}

async fn import_private(import: ImportJob, user: Authenticated<User>) -> laravel::Result<bool> {
    user.can(ImportJobPolicy::view, &import).await
}

async fn bulk_job_private(bulk_job: BulkOperationJob, user: Authenticated<User>) -> laravel::Result<bool> {
    user.can(BulkOperationJobPolicy::view, &bulk_job).await
}

async fn doc_import_private(page_import_batch: PageImportBatch, user: Authenticated<User>) -> laravel::Result<bool> {
    user.can(PageImportBatchPolicy::view, &page_import_batch).await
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
