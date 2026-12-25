//! Broadcast channels owned by this crate and who may listen to them.

use laravel::broadcast::{Channels, Member};
use laravel::prelude::*;
use serde_json::json;

use crate::models::{BulkOperationJob, BulkOperationJobPolicy, Issue, IssuePolicy, Project, ProjectPolicy, User};

/// Live updates of issues, boards and bulk edits.
pub fn channels(channel: &mut Channels) {
    channel.presence("issues.{issue}", issue_presence);
    channel.private("issues.{issue}", issue_private);
    channel.presence("projects.{project}.board", board_presence);
    channel.private("projects.{project}.board", board_private);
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

async fn bulk_job_private(bulk_job: BulkOperationJob, user: Authenticated<User>) -> laravel::Result<bool> {
    user.can(BulkOperationJobPolicy::view, &bulk_job).await
}
