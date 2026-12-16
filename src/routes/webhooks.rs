use laravel::prelude::*;

use crate::http::handlers::{dev_webhooks, enterprise_webhooks, space_git_sync};

pub fn routes(route: &mut Router) {
    route.post("/webhooks/github/{dev_integration}", dev_webhooks::github);
    route.post("/webhooks/gitlab/{dev_integration}", dev_webhooks::gitlab);

    // Fail-closed Enterprise Integration Webhooks (CSRF-exempt)
    route.post(
        "/webhooks/gitlab/instance/{gitlab_instance}",
        enterprise_webhooks::gitlab_instance_webhook,
    );
    route.post("/webhooks/ci/{provider}/{token}", enterprise_webhooks::ci_webhook);
    route.post(
        "/webhooks/alerts/{provider}/{token}",
        enterprise_webhooks::alert_webhook,
    );
    route.post(
        "/webhooks/chat/{provider}/{connection_id}/commands",
        enterprise_webhooks::chat_commands,
    );
    route.post(
        "/webhooks/chat/{provider}/{connection_id}/interactions",
        enterprise_webhooks::chat_interactions,
    );
    route.post(
        "/webhooks/chat/{provider}/{connection_id}/events",
        enterprise_webhooks::chat_events,
    );
    route.post("/webhooks/mail/{token}", enterprise_webhooks::mail_webhook);
    route.post("/webhooks/docs-git/{space_git_sync_config}", space_git_sync::webhook);
    route.post(
        "/webhooks/docs-git-sync/{space_git_sync_config}",
        space_git_sync::webhook,
    );
}
