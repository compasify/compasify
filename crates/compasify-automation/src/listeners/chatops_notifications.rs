use integration_chat::ChatNotificationPayload;
use laravel::event::{Event, listener};

use crate::events::{IssueCommented, IssueCreated, IssueUpdated, SprintUpdated};
use crate::models::{Issue, Project, Sprint, Team, User};
use crate::services::enterprise_integrations::{ChatOpsService, GitLabService};
use crate::support::provenance::{self, ActorType};

fn should_sync_gitlab(automation_depth: u8) -> bool {
    automation_depth == 0
        && !matches!(
            provenance::current_actor_type(),
            ActorType::Automation | ActorType::Sync
        )
}

async fn dispatch_mention_notifications(
    issue: &Issue,
    actor_name: Option<String>,
    issue_url: &str,
    mentioned_user_ids: &[u64],
    mentioned_team_ids: &[u64],
    context_label: &str,
    excerpt: &str,
) -> laravel::Result<()> {
    if mentioned_user_ids.is_empty() && mentioned_team_ids.is_empty() {
        return Ok(());
    }

    let mut targets: Vec<String> = Vec::new();
    if !mentioned_user_ids.is_empty() {
        let users = User::find_many(mentioned_user_ids.to_vec()).await?;
        for u in users {
            targets.push(format!("@{}", u.name));
        }
    }
    if !mentioned_team_ids.is_empty() {
        let teams = Team::find_many(mentioned_team_ids.to_vec()).await?;
        for t in teams {
            targets.push(format!("@{}", t.name));
        }
    }
    if targets.is_empty() {
        return Ok(());
    }

    let body = if excerpt.trim().is_empty() {
        format!("Mentioned {} in {}", targets.join(", "), context_label)
    } else {
        format!("Mentioned {} — {}", targets.join(", "), excerpt)
    };

    let _ = ChatOpsService::dispatch_project_event_notifications(
        issue.project_id,
        "user_mentioned",
        ChatNotificationPayload {
            event_type: "user_mentioned".to_owned(),
            title: format!("Mention on {}", issue.key),
            body,
            issue_key: Some(issue.key.clone()),
            issue_url: Some(issue_url.to_owned()),
            status: Some(issue.status.name.clone()),
            priority: Some(issue.priority.name.clone()),
            assignee: issue.assignee.as_ref().map(|u| u.name.clone()),
            actor: actor_name,
            color: Some("#0C66E4".to_owned()),
        },
    )
    .await;

    Ok(())
}

#[listener(queued)]
pub async fn handle_chatops_issue_created(event: Event<IssueCreated>) -> laravel::Result<()> {
    let Some(mut issue) = Issue::find(event.issue_id).await? else {
        return Ok(());
    };
    issue.load((Issue::status, Issue::priority, Issue::assignee)).await?;
    let actor_name = User::find(event.actor_id).await?.map(|u| u.name);
    let issue_url = format!(
        "{}/browse/{}",
        laravel::config().app.url.trim_end_matches('/'),
        issue.key
    );

    let _ = ChatOpsService::dispatch_project_event_notifications(
        event.project_id,
        "issue_created",
        ChatNotificationPayload {
            event_type: "issue_created".to_owned(),
            title: format!("{} created", issue.key),
            body: issue.summary.clone(),
            issue_key: Some(issue.key.clone()),
            issue_url: Some(issue_url.clone()),
            status: Some(issue.status.name.clone()),
            priority: Some(issue.priority.name.clone()),
            assignee: issue.assignee.as_ref().map(|u| u.name.clone()),
            actor: actor_name.clone(),
            color: Some("#0C66E4".to_owned()),
        },
    )
    .await;

    let _ = dispatch_mention_notifications(
        &issue,
        actor_name,
        &issue_url,
        &event.mentioned_user_ids,
        &event.mentioned_team_ids,
        &issue.key,
        &issue.summary,
    )
    .await;

    if should_sync_gitlab(event.automation_depth) {
        let _ = GitLabService::sync_issue_to_gitlab(&issue, None).await;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_chatops_issue_updated(event: Event<IssueUpdated>) -> laravel::Result<()> {
    let Some(mut issue) = Issue::find(event.issue_id).await? else {
        return Ok(());
    };
    issue.load((Issue::status, Issue::priority, Issue::assignee)).await?;
    let actor_name = User::find(event.actor_id).await?.map(|u| u.name);
    let issue_url = format!(
        "{}/browse/{}",
        laravel::config().app.url.trim_end_matches('/'),
        issue.key
    );

    if event.updated_fields.iter().any(|f| f == "status_id") {
        let _ = ChatOpsService::dispatch_project_event_notifications(
            event.project_id,
            "issue_transitioned",
            ChatNotificationPayload {
                event_type: "issue_transitioned".to_owned(),
                title: format!("{} transitioned to {}", issue.key, issue.status.name),
                body: issue.summary.clone(),
                issue_key: Some(issue.key.clone()),
                issue_url: Some(issue_url.clone()),
                status: Some(issue.status.name.clone()),
                priority: Some(issue.priority.name.clone()),
                assignee: issue.assignee.as_ref().map(|u| u.name.clone()),
                actor: actor_name.clone(),
                color: Some("#00875A".to_owned()),
            },
        )
        .await;
    }

    let _ = dispatch_mention_notifications(
        &issue,
        actor_name,
        &issue_url,
        &event.mentioned_user_ids,
        &event.mentioned_team_ids,
        &format!("{} description", issue.key),
        &issue.summary,
    )
    .await;

    if should_sync_gitlab(event.automation_depth) {
        let _ = GitLabService::sync_issue_to_gitlab(&issue, None).await;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_chatops_issue_commented(event: Event<IssueCommented>) -> laravel::Result<()> {
    let Some(mut issue) = Issue::find(event.issue_id).await? else {
        return Ok(());
    };
    issue.load((Issue::status, Issue::priority, Issue::assignee)).await?;
    let actor_name = User::find(event.actor_id).await?.map(|u| u.name);
    let issue_url = format!(
        "{}/browse/{}",
        laravel::config().app.url.trim_end_matches('/'),
        issue.key
    );

    let _ = ChatOpsService::dispatch_project_event_notifications(
        event.project_id,
        "issue_commented",
        ChatNotificationPayload {
            event_type: "issue_commented".to_owned(),
            title: format!("New comment on {}", issue.key),
            body: event.excerpt.clone(),
            issue_key: Some(issue.key.clone()),
            issue_url: Some(issue_url.clone()),
            status: Some(issue.status.name.clone()),
            priority: Some(issue.priority.name.clone()),
            assignee: issue.assignee.as_ref().map(|u| u.name.clone()),
            actor: actor_name.clone(),
            color: Some("#6554C0".to_owned()),
        },
    )
    .await;

    let _ = dispatch_mention_notifications(
        &issue,
        actor_name,
        &issue_url,
        &event.mentioned_user_ids,
        &event.mentioned_team_ids,
        &format!("{} comment", issue.key),
        &event.excerpt,
    )
    .await;

    if should_sync_gitlab(event.automation_depth) {
        let _ = GitLabService::sync_issue_to_gitlab(&issue, Some(&event.excerpt)).await;
    }

    Ok(())
}

#[listener(queued)]
pub async fn handle_chatops_sprint_updated(event: Event<SprintUpdated>) -> laravel::Result<()> {
    let event_name = match event.action.as_str() {
        "started" => "sprint_started",
        "completed" => "sprint_completed",
        _ => return Ok(()),
    };
    let Some(sprint) = Sprint::find(event.sprint_id).await? else {
        return Ok(());
    };
    let Some(project) = Project::find(event.project_id).await? else {
        return Ok(());
    };
    let actor_name = User::find(event.actor_id).await?.map(|u| u.name);
    let board_url = format!(
        "{}/projects/{}/board",
        laravel::config().app.url.trim_end_matches('/'),
        project.id
    );
    let (title, color) = if event_name == "sprint_started" {
        (format!("Sprint started: {} ({})", sprint.name, project.key), "#00875A")
    } else {
        (
            format!("Sprint completed: {} ({})", sprint.name, project.key),
            "#0C66E4",
        )
    };
    let body = sprint
        .goal
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|g| format!("Goal: {g}"))
        .unwrap_or_else(|| format!("Project {} sprint {}", project.name, event.action));

    let _ = ChatOpsService::dispatch_project_event_notifications(
        event.project_id,
        event_name,
        ChatNotificationPayload {
            event_type: event_name.to_owned(),
            title,
            body,
            issue_key: None,
            issue_url: Some(board_url),
            status: Some(event.state.clone()),
            priority: None,
            assignee: None,
            actor: actor_name,
            color: Some(color.to_owned()),
        },
    )
    .await;

    Ok(())
}
