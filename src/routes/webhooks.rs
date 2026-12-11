use laravel::prelude::*;

use crate::http::handlers::{dev_webhooks, m7_webhooks};

pub fn routes(route: &mut Router) {
    route.post("/webhooks/github/{dev_integration}", dev_webhooks::github);
    route.post("/webhooks/gitlab/{dev_integration}", dev_webhooks::gitlab);

    // M7: Fail-closed Enterprise Integration Webhooks (CSRF-exempt)
    route.post(
        "/webhooks/gitlab/instance/{gitlab_instance}",
        m7_webhooks::gitlab_instance_webhook,
    );
    route.post("/webhooks/ci/{provider}/{token}", m7_webhooks::ci_webhook);
    route.post("/webhooks/alerts/{provider}/{token}", m7_webhooks::alert_webhook);
    route.post(
        "/webhooks/chat/{provider}/{connection_id}/commands",
        m7_webhooks::chat_commands,
    );
    route.post(
        "/webhooks/chat/{provider}/{connection_id}/interactions",
        m7_webhooks::chat_interactions,
    );
    route.post(
        "/webhooks/chat/{provider}/{connection_id}/events",
        m7_webhooks::chat_events,
    );
    route.post("/webhooks/mail/{token}", m7_webhooks::mail_webhook);
}
