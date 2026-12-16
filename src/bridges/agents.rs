use std::sync::Arc;

use async_trait::async_trait;
use compasify_agents::AgentsHost;
use laravel::inertia::Page;

use crate::models::{Issue, OauthAccessToken, User};

pub struct AppAgentsHost;

pub fn register_agents_host() {
    compasify_agents::register_host(Arc::new(AppAgentsHost));
}

#[async_trait]
impl AgentsHost for AppAgentsHost {
    async fn oauth_access_token_scopes(&self, token_hash: &str) -> laravel::Result<Vec<String>> {
        Ok(
            OauthAccessToken::first_where(OauthAccessToken::access_token_hash.eq(token_hash))
                .await?
                .map(|token| token.scopes.0)
                .unwrap_or_default(),
        )
    }

    async fn render_issue_show(&self, user: &User, issue: Issue) -> laravel::Result<Page> {
        crate::http::handlers::issues::render_issue_show(user, issue).await
    }
}
