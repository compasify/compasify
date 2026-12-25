//! Web routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::http::middleware::{LimitBody, Timeout};
use laravel::prelude::*;
use laravel::time::ToSpan;

use crate::bridges::docs_confluence;
use crate::http::handlers::{
    admin_apps, admin_directories, admin_oauth_apps, admin_oidc_providers, admin_org_domains, collaboration_sync,
    dev_integrations, dev_webhooks, enterprise_integrations, enterprise_webhooks, importer, jira_sync, oauth_server,
    project_apps, redmine_sync, sync_wizard, webhooks,
};

/// Integrations, directories, sign-in providers, imports, sync and webhooks. Mount inside the group that blocks guests.
pub fn workspace(route: &mut Router) {
    route.get("/admin/integrations", dev_integrations::index);
    route.post("/admin/integrations", dev_integrations::store);
    route.patch("/admin/integrations/{dev_integration}", dev_integrations::update);
    route.delete("/admin/integrations/{dev_integration}", dev_integrations::destroy);

    // Apps & Integrations Hub, Read-Only Directory, OIDC SSO, OAuth 2.0 3LO & User Suspension
    route.post("/admin/apps/install", admin_apps::store);
    route.patch("/admin/apps/{plugin_installation}", admin_apps::update);
    route.delete("/admin/apps/{plugin_installation}", admin_apps::destroy);
    route.post(
        "/admin/apps/{plugin_installation}/health-check",
        admin_apps::health_check,
    );

    route.post("/admin/directories", admin_directories::store);
    route.patch("/admin/directories/{directory_config}", admin_directories::update);
    route.delete("/admin/directories/{directory_config}", admin_directories::destroy);
    route.post(
        "/admin/directories/{directory_config}/test-connection",
        admin_directories::test_connection,
    );
    route.post(
        "/admin/directories/{directory_config}/test-auth",
        admin_directories::test_auth,
    );
    route.post(
        "/admin/directories/{directory_config}/dry-run",
        admin_directories::dry_run,
    );
    route.post("/admin/directories/{directory_config}/sync", admin_directories::sync);

    route.post("/admin/oidc-providers", admin_oidc_providers::store);
    route.patch("/admin/oidc-providers/{oidc_provider}", admin_oidc_providers::update);
    route.delete("/admin/oidc-providers/{oidc_provider}", admin_oidc_providers::destroy);
    route.post(
        "/admin/oidc-providers/{oidc_provider}/test-discovery",
        admin_oidc_providers::test_discovery,
    );

    route.post("/admin/organization-domains", admin_org_domains::store);
    route.post(
        "/admin/organization-domains/{organization_domain}/verify",
        admin_org_domains::verify,
    );
    route.patch(
        "/admin/organization-domains/{organization_domain}",
        admin_org_domains::update_domain,
    );
    route.delete(
        "/admin/organization-domains/{organization_domain}",
        admin_org_domains::destroy,
    );

    route.post("/admin/oauth-apps", admin_oauth_apps::store);
    route.patch("/admin/oauth-apps/{oauth_app}", admin_oauth_apps::update);
    route.delete("/admin/oauth-apps/{oauth_app}", admin_oauth_apps::destroy);

    route.get("/oauth/authorize", oauth_server::authorize);
    route.post("/oauth/authorize", oauth_server::approve);

    route.get("/projects/{project}/apps/{plugin_id}", project_apps::show);

    route.post("/admin/importer", importer::store);
    route.get("/admin/importer/{import_job}", importer::show);

    route.get("/admin/sync/catalog/{provider}", collaboration_sync::index);
    route.post(
        "/admin/sync/catalog/{provider}/{alias}/preview",
        collaboration_sync::preview,
    );
    route.post(
        "/admin/sync/catalog/{provider}/{alias}/apply",
        collaboration_sync::apply,
    );
    route.get(
        "/admin/sync/catalog/{provider}/{alias}/bidirectional/status",
        collaboration_sync::bidirectional_status,
    );
    route.post(
        "/admin/sync/catalog/{provider}/{alias}/bidirectional/enroll",
        collaboration_sync::bidirectional_enroll,
    );
    route.post(
        "/admin/sync/catalog/{provider}/{alias}/bidirectional/cycle",
        collaboration_sync::bidirectional_cycle,
    );
    route.get("/admin/sync/profiles/{provider}", collaboration_sync::list_profiles);
    route.post("/admin/sync/profiles/{provider}", collaboration_sync::upsert_profile);
    route.delete(
        "/admin/sync/profiles/{provider}/{alias}",
        collaboration_sync::delete_profile,
    );
    route.get("/admin/sync/jira", jira_sync::index);
    route.post("/admin/sync/jira/{alias}/preview", jira_sync::preview);
    route.post("/admin/sync/jira/{alias}/apply", jira_sync::apply);
    route.get("/admin/sync/sources", sync_wizard::sources);
    route.get("/admin/sync/redmine", redmine_sync::list);
    route
        .patch("/admin/sync/redmine/{id}", redmine_sync::update)
        .middleware(Timeout::after(2.minutes()));
    route.delete("/admin/sync/redmine/{id}", redmine_sync::destroy);
    route.patch("/admin/sync/redmine/{id}/projects", redmine_sync::update_projects);
    route.patch(
        "/admin/sync/redmine/{id}/projects/{project_id}",
        redmine_sync::update_project,
    );
    route
        .delete(
            "/admin/sync/redmine/{id}/projects/{project_id}",
            redmine_sync::remove_project,
        )
        .middleware(Timeout::after(2.minutes()));
    route.get("/admin/sync/redmine/{id}/conflicts", redmine_sync::conflicts);
    route.post("/admin/sync/redmine/{id}/mode", redmine_sync::mode);
    route.post("/admin/sync/redmine/{id}/cycle", redmine_sync::cycle);
    route.post("/admin/sync/redmine/{id}/resolve", redmine_sync::resolve);
    route
        .post("/admin/sync/redmine/connections", redmine_sync::connect)
        .middleware(Timeout::after(2.minutes()));
    route.get("/admin/sync/redmine/{id}/discovery", redmine_sync::discovery);
    route.post("/admin/sync/redmine/{id}/approve", redmine_sync::approve);
    route.get("/admin/sync/redmine/{id}/status", redmine_sync::status);
    route.post("/admin/sync/redmine/{id}/scan", redmine_sync::scan);
    route.post("/admin/sync/redmine/{id}/pause", redmine_sync::pause);
    route.get("/admin/sync/redmine/{id}/import/options", redmine_sync::import_options);
    route.post(
        "/admin/sync/redmine/{id}/import/project",
        redmine_sync::create_import_project,
    );
    route.post(
        "/admin/sync/redmine/{id}/import/issue-type",
        redmine_sync::create_import_issue_type,
    );
    route.post(
        "/admin/sync/redmine/{id}/import/status",
        redmine_sync::create_import_status,
    );
    route
        .post("/admin/sync/redmine/{id}/import/preview", redmine_sync::import_preview)
        .middleware(Timeout::after(2.minutes()));
    route
        .post("/admin/sync/redmine/{id}/import/apply", redmine_sync::import_apply)
        .middleware(Timeout::after(5.minutes()));
    route
        .post("/admin/sync/redmine/{id}/import/extras", redmine_sync::import_extras)
        .middleware(Timeout::after(5.minutes()));
    route.get("/admin/sync/redmine/{id}/import/run", redmine_sync::import_run);
    route.post(
        "/admin/sync/redmine/{id}/import/run/{run}/resume",
        redmine_sync::import_resume,
    );
    route
        .post(
            "/admin/sync/redmine/{id}/import/reformat",
            redmine_sync::import_reformat,
        )
        .middleware(Timeout::after(5.minutes()));

    route.post("/admin/sync/connections", sync_wizard::connection);
    route.post("/admin/sync/projects", sync_wizard::project);
    route.post("/admin/sync/connections/{connection}/revisions", sync_wizard::revision);
    route.post("/admin/sync/revisions/{revision}/preview", sync_wizard::preview);
    route.post("/admin/sync/runs", sync_wizard::confirm);
    route.post("/admin/sync/runs/{id}/steps", sync_wizard::advance);
    route.post("/admin/sync/runs/{id}/control/{action}", sync_wizard::control);
    route.get("/admin/sync/runs/{id}/report", sync_wizard::report);

    route.get("/admin/webhooks", webhooks::index);
    route.post("/admin/webhooks", webhooks::store);
    route.patch("/admin/webhooks/{webhook}", webhooks::update);
    route.delete("/admin/webhooks/{webhook}", webhooks::destroy);

    // Enterprise Integrations Hub (Confluence, GitLab, CI/Alert Receivers, ChatOps, Mail Ingest, Smart Links)
    route.post(
        "/admin/confluence-instances",
        enterprise_integrations::store_confluence_instance,
    );
    route.patch(
        "/admin/confluence-instances/{confluence_instance}",
        enterprise_integrations::update_confluence_instance,
    );
    route.delete(
        "/admin/confluence-instances/{confluence_instance}",
        enterprise_integrations::destroy_confluence_instance,
    );
    route.post(
        "/admin/confluence-instances/{confluence_instance}/test-connection",
        enterprise_integrations::test_confluence_instance,
    );
    route.get(
        "/admin/confluence-instances/{confluence_instance}/spaces",
        enterprise_integrations::list_confluence_spaces,
    );

    route.post(
        "/admin/gitlab-instances",
        enterprise_integrations::store_gitlab_instance,
    );
    route.patch(
        "/admin/gitlab-instances/{gitlab_instance}",
        enterprise_integrations::update_gitlab_instance,
    );
    route.delete(
        "/admin/gitlab-instances/{gitlab_instance}",
        enterprise_integrations::destroy_gitlab_instance,
    );
    route.post(
        "/admin/gitlab-instances/{gitlab_instance}/test-connection",
        enterprise_integrations::test_gitlab_instance,
    );
    route.get(
        "/admin/gitlab-instances/{gitlab_instance}/user-links",
        enterprise_integrations::list_gitlab_user_links,
    );
    route.put(
        "/admin/gitlab-instances/{gitlab_instance}/user-links",
        enterprise_integrations::update_gitlab_user_links,
    );
    route.get(
        "/admin/gitlab-instances/{gitlab_instance}/groups",
        enterprise_integrations::list_gitlab_groups,
    );
    route.get(
        "/admin/gitlab-instances/{gitlab_instance}/projects",
        enterprise_integrations::list_gitlab_projects,
    );
    route.get(
        "/admin/gitlab-instances/{gitlab_instance}/oauth/authorize",
        enterprise_integrations::gitlab_oauth_authorize,
    );
    route.get(
        "/admin/gitlab-instances/{gitlab_instance}/oauth/callback",
        enterprise_integrations::gitlab_oauth_callback,
    );

    route.post(
        "/admin/chat-connections",
        enterprise_integrations::store_chat_connection,
    );
    route.patch(
        "/admin/chat-connections/{chat_connection}",
        enterprise_integrations::update_chat_connection,
    );
    route.delete(
        "/admin/chat-connections/{chat_connection}",
        enterprise_integrations::destroy_chat_connection,
    );
    route.post(
        "/admin/chat-connections/{chat_connection}/test-message",
        enterprise_integrations::test_chat_connection,
    );

    route.post("/admin/mail-ingest", enterprise_integrations::store_mail_ingest);
    route.patch(
        "/admin/mail-ingest/{mail_ingest_config}",
        enterprise_integrations::update_mail_ingest,
    );
    route.delete(
        "/admin/mail-ingest/{mail_ingest_config}",
        enterprise_integrations::destroy_mail_ingest,
    );
    route.post(
        "/admin/mail-ingest/{mail_ingest_config}/test-connection",
        enterprise_integrations::test_mail_ingest,
    );
    route.post(
        "/admin/mail-ingest/{mail_ingest_config}/poll",
        enterprise_integrations::poll_mail_ingest,
    );

    route.post(
        "/admin/ci-alert-receivers",
        enterprise_integrations::store_ci_alert_receiver,
    );
    route.patch(
        "/admin/ci-alert-receivers/{ci_alert_receiver}",
        enterprise_integrations::update_ci_alert_receiver,
    );
    route.delete(
        "/admin/ci-alert-receivers/{ci_alert_receiver}",
        enterprise_integrations::destroy_ci_alert_receiver,
    );

    route.get(
        "/projects/{project}/confluence",
        enterprise_integrations::project_confluence,
    );
    route.get(
        "/projects/{project}/confluence/imports/{batch_id}",
        enterprise_integrations::show_confluence_import,
    );
    route.post(
        "/projects/{project}/confluence/imports/{batch_id}/resume",
        enterprise_integrations::resume_confluence_import,
    );
    route.get(
        "/projects/{project}/confluence/drafts/{imported_doc_draft}",
        enterprise_integrations::show_confluence_draft,
    );
    route.get(
        "/projects/{project}/confluence/imports/{batch_id}/assets/{filename}",
        enterprise_integrations::confluence_import_asset,
    );
    route.post(
        "/projects/{project}/confluence/space-mappings",
        enterprise_integrations::store_confluence_space_mapping,
    );
    route.delete(
        "/projects/{project}/confluence/space-mappings/{mapping}",
        enterprise_integrations::destroy_confluence_space_mapping,
    );
    route.get(
        "/projects/{project}/confluence/spaces",
        enterprise_integrations::project_confluence_spaces,
    );
    route.get(
        "/projects/{project}/confluence/search",
        enterprise_integrations::search_confluence_pages,
    );
    route.post(
        "/projects/{project}/confluence/import",
        enterprise_integrations::import_confluence_pages,
    );
    route
        .post(
            "/projects/{project}/confluence/import-archive",
            enterprise_integrations::import_confluence_archive,
        )
        .middleware(LimitBody::bytes(105 * 1024 * 1024));

    route.get(
        "/projects/{project}/deployments",
        enterprise_integrations::project_deployments,
    );

    route.post(
        "/projects/{project}/gitlab/repo-mappings",
        enterprise_integrations::store_gitlab_repo_mapping,
    );
    route.patch(
        "/projects/{project}/gitlab/repo-mappings/{mapping}",
        enterprise_integrations::update_gitlab_repo_mapping,
    );
    route.delete(
        "/projects/{project}/gitlab/repo-mappings/{mapping}",
        enterprise_integrations::destroy_gitlab_repo_mapping,
    );
    route.post(
        "/projects/{project}/gitlab/repo-mappings/{mapping}/webhook",
        enterprise_integrations::register_gitlab_repo_webhook,
    );
    route.post(
        "/projects/{project}/gitlab/repo-mappings/{mapping}/history",
        enterprise_integrations::sync_gitlab_repo_history,
    );
    route.delete(
        "/projects/{project}/gitlab/repo-mappings/{mapping}/webhook",
        enterprise_integrations::remove_gitlab_repo_webhook,
    );

    route.post(
        "/projects/{project}/chat-channels",
        enterprise_integrations::store_chat_project_channel,
    );
    route.delete(
        "/projects/{project}/chat-channels/{channel}",
        enterprise_integrations::destroy_chat_project_channel,
    );
    route.post(
        "/projects/{project}/ci-alert-receivers",
        enterprise_integrations::store_project_ci_alert_receiver,
    );
    route.delete(
        "/projects/{project}/ci-alert-receivers/{receiver}",
        enterprise_integrations::destroy_project_ci_alert_receiver,
    );

    route.post(
        "/issues/{issue}/confluence-links",
        enterprise_integrations::store_issue_confluence_link,
    );
    route.delete(
        "/issues/{issue}/confluence-links/{link}",
        enterprise_integrations::destroy_issue_confluence_link,
    );
    route.get(
        "/issues/{issue}/confluence-links/{link}/preview",
        enterprise_integrations::preview_issue_confluence_link,
    );
    route.post(
        "/issues/{issue}/confluence-pages",
        enterprise_integrations::create_issue_confluence_page,
    );
    route.post(
        "/issues/{issue}/gitlab/branches",
        enterprise_integrations::create_issue_gitlab_branch,
    );
    route.post(
        "/issues/{issue}/gitlab/merge-requests",
        enterprise_integrations::create_issue_gitlab_mr,
    );
    route.post(
        "/issues/{issue}/dev-links",
        enterprise_integrations::store_issue_dev_link,
    );
    route.delete(
        "/issues/{issue}/dev-links/{link}",
        enterprise_integrations::destroy_issue_dev_link,
    );

    route.get(
        "/merge-requests/review-requests",
        enterprise_integrations::review_requests,
    );
    route.get("/smart-links/resolve", enterprise_integrations::resolve_smart_link);
    route.get("/profile/chat-link", enterprise_integrations::profile_chat_link_show);
    route.post("/profile/chat-link", enterprise_integrations::profile_chat_link_store);
    route.delete(
        "/profile/chat-link/{id}",
        enterprise_integrations::profile_chat_link_destroy,
    );

    // Bookmarks to the old Confluence keep working once its address points here.
    route.get(
        "/display/{space_key}/{title}",
        docs_confluence::redirect_confluence_display,
    );
    route.get("/pages/viewpage.action", docs_confluence::redirect_confluence_view_page);
}

/// Incoming calls from connected services. Every handler verifies its own signature or token.
pub fn webhooks(route: &mut Router) {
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
}

/// The OAuth token endpoint, called by other applications without a session.
pub fn oauth_token(route: &mut Router) {
    route.post("/oauth/token", oauth_server::token);
}
