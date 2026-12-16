use laravel::event::{Event, listener};
use serde_json::json;

use crate::events::{IssueCommented, PageContentSynced, PageMetadataUpdated};
use crate::models::{AgentDelivery, Page, ProjectPage, SignalEvent};

#[listener]
pub async fn on_issue_commented(event: Event<IssueCommented>) {
    if event.mentioned_user_ids.is_empty() {
        return;
    }
    let _ = AgentDelivery::enqueue_signal(SignalEvent {
        organization_id: event.organization_id,
        project_id: event.project_id,
        event_kind: AgentDelivery::COMMENT_MENTIONED,
        event_key: format!("issue_comment:{}:mention", event.comment_id),
        target_agent_user_ids: Some(event.mentioned_user_ids.clone()),
        issue_id: Some(event.issue_id),
        page_id: None,
        payload_json: json!({
            "source": "issue_comment",
            "comment_id": event.comment_id,
            "issue_id": event.issue_id,
            "issue_key": event.issue_key,
            "actor_id": event.actor_id,
            "excerpt": event.excerpt,
        }),
    })
    .await;
}

#[listener]
pub async fn on_page_content_synced(event: Event<PageContentSynced>) {
    let Ok(Some(page)) = Page::find(event.page_id).await else {
        return;
    };
    if page.deleted_at.is_some() {
        return;
    }
    let Ok(links) = ProjectPage::query()
        .filter(ProjectPage::page_id.eq(page.id))
        .get()
        .await
    else {
        return;
    };
    for link in links {
        let _ = AgentDelivery::enqueue_signal(SignalEvent {
            organization_id: page.organization_id,
            project_id: link.project_id,
            event_kind: AgentDelivery::DOC_UPDATED,
            event_key: format!("doc:{}:v{}", page.id, event.content_version),
            target_agent_user_ids: None,
            issue_id: None,
            page_id: Some(page.id),
            payload_json: json!({
                "page_id": page.id,
                "title": event.title,
                "content_version": event.content_version,
                "actor_id": event.actor_id,
                "change": "content_synced",
            }),
        })
        .await;
    }
}

#[listener]
pub async fn on_page_metadata_updated(event: Event<PageMetadataUpdated>) {
    let Ok(Some(page)) = Page::find(event.page_id).await else {
        return;
    };
    if page.deleted_at.is_some() {
        return;
    }
    let Ok(links) = ProjectPage::query()
        .filter(ProjectPage::page_id.eq(page.id))
        .get()
        .await
    else {
        return;
    };
    for link in links {
        let _ = AgentDelivery::enqueue_signal(SignalEvent {
            organization_id: page.organization_id,
            project_id: link.project_id,
            event_kind: AgentDelivery::DOC_UPDATED,
            event_key: format!("doc:{}:meta:{}:v{}", page.id, event.change, page.content_version),
            target_agent_user_ids: None,
            issue_id: None,
            page_id: Some(page.id),
            payload_json: json!({
                "page_id": page.id,
                "title": page.title,
                "change": event.change,
                "is_locked": event.is_locked,
                "access": event.access,
                "archived": event.archived,
                "actor_id": event.actor_id,
            }),
        })
        .await;
    }
}
