use std::sync::Arc;

use async_trait::async_trait;
use compasify_chat::host::{ChatHost, Previews, References};
use laravel::auth::Authorizable;
use serde_json::json;

use crate::bridges::docs::{issue_preview_model, resolve_issue_keys_models};
use crate::models::{Issue, Page, PagePolicy, User};

pub struct AppChatHost;

pub fn register_chat_host() {
    compasify_chat::host::register(Arc::new(AppChatHost));
}

#[async_trait]
impl ChatHost for AppChatHost {
    async fn previews(&self, user: &User, organization_id: u64, wanted: &References) -> laravel::Result<Previews> {
        let mut previews = Previews::default();

        for (key, issue) in resolve_issue_keys_models(organization_id, &wanted.issue_keys).await? {
            if let Some(mut card) = issue_preview_model(user, issue).await? {
                // A moved issue answers under its new key, so the browser is told which key it asked for.
                card["asked_key"] = json!(key);
                previews.issues.push(card);
            }
        }
        if !wanted.issue_ids.is_empty() {
            for issue in Issue::query()
                .filter(Issue::organization_id.eq(organization_id) & Issue::id.is_in(&wanted.issue_ids))
                .get()
                .await?
            {
                if let Some(card) = issue_preview_model(user, issue).await? {
                    previews.issues.push(card);
                }
            }
        }
        if !wanted.page_ids.is_empty() {
            for page in Page::query()
                .filter(Page::organization_id.eq(organization_id) & Page::id.is_in(&wanted.page_ids))
                .get()
                .await?
            {
                if !page.is_deleted() && user.can(PagePolicy::view, &page).await? {
                    previews.pages.push(json!({
                        "id": page.id,
                        "title": page.title,
                        "content_type": page.content_type,
                        "emoji": page.icon_emoji,
                        "url": format!("/docs/{}", page.id),
                        "updated_at": page.updated_at,
                    }));
                }
            }
        }
        Ok(previews)
    }
}
