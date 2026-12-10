use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{
    admin_apps, admin_directories, admin_oauth_apps, admin_oidc_providers, admin_user_suspensions, api_tokens,
    audit_logs, auth, automation_rules, backlog, board_settings, boards, bulk_issues, comment_reactions, components,
    custom_fields, dashboard_gadgets, dashboards, dev_integrations, editor_uploads, field_screens,
    filter_subscriptions, groups, importer, invitation_accepts, invitations, issue_attachments, issue_comments,
    issue_descriptions, issue_links, issue_moves, issue_navigator, issue_previews, issue_security_schemes,
    issue_transitions, issue_votes, issue_watchers, issue_worklogs, issues, jql_autocomplete, mentions,
    notification_schemes, notifications, oauth_server, onboarding_checklists, organization_logos,
    organization_switches, organizations, permission_schemes, profile, profile_locales, project_apps, project_archives,
    project_roles, project_settings, project_templates, projects, quick_search, releases, reports, saved_filters,
    setup, sprint_completions, sprint_starts, sprints, teams, webhooks, welcome, workflow_schemes, workflows,
    your_work,
};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::root);
    route.get("/setup", setup::show);
    route.post("/setup/admin", setup::store_admin);

    route.patch("/profile/locale", profile_locales::update_locale);
    route.patch("/profile/theme", profile_locales::update_theme);
    route.patch("/profile/density", profile_locales::update_density);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::login::show);
        route.post("/login", auth::login::store);

        route.get("/register", auth::register::show);
        route.post("/register", auth::register::store);

        route.get("/forgot-password", auth::passwords::show_forgot);
        route.post("/forgot-password", auth::passwords::send_reset_link);
        route.get("/reset-password/{token}", auth::passwords::show_reset);
        route.post("/reset-password", auth::passwords::reset);

        route.get("/auth/oidc/{slug}/redirect", auth::oidc::redirect);
        route.get("/auth/oidc/{slug}/callback", auth::oidc::callback);

        route.get("/auth/{provider}/redirect", auth::social::redirect);
        route.get("/auth/{provider}/stub", auth::social::stub_page);
        route.post("/auth/{provider}/stub", auth::social::stub_submit);
        route.get("/auth/{provider}/callback", auth::social::callback);
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", auth::login::destroy);

        route.get("/verify-email", auth::verification::notice);
        route
            .post("/verify-email", auth::verification::resend)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", auth::verification::verify)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));

        route.get("/your-work", your_work::index);

        route.post("/setup/organization", setup::store_organization);
        route.post("/setup/directory", setup::store_directory);
        route.post("/setup/project", setup::store_project);
        route.post("/setup/invite", setup::store_invite);

        route.patch("/onboarding/checklist", onboarding_checklists::update);

        route.get("/profile", profile::show);
        route.patch("/profile", profile::update);
        route.put("/profile/password", profile::update_password);
        route.post("/profile/avatar", profile::upload_avatar);
        route.get("/profile/avatar/{user}", profile::avatar);
        route.delete("/profile/sessions/{session_id}", auth::sessions::destroy);
        route.post("/profile/logout-other-devices", auth::sessions::logout_other_devices);

        route.get("/profile/api-tokens", api_tokens::index);
        route.post("/profile/api-tokens", api_tokens::store);
        route.delete("/profile/api-tokens/{token}", api_tokens::destroy);

        route.get("/organizations", organizations::index);
        route.post("/organizations", organizations::store);
        route.post("/organizations/switch/{organization}", organization_switches::store);
        route.get("/organizations/settings", organizations::settings);
        route.patch("/organizations/settings", organizations::update);
        route.post("/organizations/logo", organization_logos::store);
        route.get("/organizations/{organization}/logo", organization_logos::show);
        route.get("/organizations/project-templates", project_templates::index);
        route.delete(
            "/organizations/project-templates/{template}",
            project_templates::destroy,
        );

        route.get("/organizations/members", invitations::index);
        route.post("/organizations/invitations", invitations::store);
        route.delete("/organizations/invitations/{invitation}", invitations::destroy);

        route.get("/invitations/{token}/accept", invitation_accepts::show);
        route.post("/invitations/{token}/accept", invitation_accepts::store);

        route.get("/organizations/groups", groups::index);
        route.post("/organizations/groups", groups::store);
        route.patch("/organizations/groups/{group}", groups::update);
        route.delete("/organizations/groups/{group}", groups::destroy);
        route.post("/organizations/groups/{group}/members", groups::add_member);
        route.delete("/organizations/groups/{group}/members/{member}", groups::remove_member);

        route.get("/organizations/permission-schemes", permission_schemes::index);
        route.post("/organizations/permission-schemes", permission_schemes::store);
        route.patch("/organizations/permission-schemes/{scheme}", permission_schemes::update);
        route.delete(
            "/organizations/permission-schemes/{scheme}",
            permission_schemes::destroy,
        );

        route.get("/organizations/project-roles", permission_schemes::roles_index);
        route.post("/organizations/project-roles", permission_schemes::roles_store);
        route.delete("/organizations/project-roles/{role}", permission_schemes::roles_destroy);

        route.post("/organizations/project-categories", project_settings::store_category);
        route.delete(
            "/organizations/project-categories/{project_category}",
            project_settings::destroy_category,
        );
        route.post("/organizations/issue-types", project_settings::store_issue_type);
        route.delete(
            "/organizations/issue-types/{issue_type}",
            project_settings::destroy_issue_type,
        );

        route.get("/organizations/notification-schemes", notification_schemes::index);
        route.post("/organizations/notification-schemes", notification_schemes::store);
        route.patch(
            "/organizations/notification-schemes/{notification_scheme}",
            notification_schemes::update,
        );
        route.delete(
            "/organizations/notification-schemes/{notification_scheme}",
            notification_schemes::destroy,
        );

        route.get("/teams", teams::index);
        route.post("/teams", teams::store);
        route.get("/teams/{team}", teams::show);
        route.patch("/teams/{team}", teams::update);
        route.delete("/teams/{team}", teams::destroy);
        route.post("/teams/{team}/members", teams::add_member);
        route.delete("/teams/{team}/members/{member}", teams::remove_member);

        route.get("/projects", projects::index);
        route.get("/projects/create", projects::create);
        route.post("/projects", projects::store);
        route.get("/projects/{project}/settings", projects::settings);
        route.patch("/projects/{project}/settings", projects::update);
        route.post("/projects/{project}/templates", project_templates::store);
        route.post("/projects/{project}/roles", project_roles::store);
        route.delete("/projects/{project}/roles", project_roles::destroy);
        route.post("/projects/{project}/archive", project_archives::store);
        route.delete("/projects/{project}/archive", project_archives::destroy);
        route.get("/projects/{project}/issues", issues::index);
        route.post("/projects/{project}/issues", issues::store);

        route.get("/issues/create-meta", issues::create_meta);
        route.get("/browse/{key}", issues::show_by_key);
        route.get("/issues/preview/{key}", issue_previews::show);
        route.patch("/issues/{issue}", issues::update);
        route.delete("/issues/{issue}", issues::destroy);
        route.patch("/issues/{issue}/description", issue_descriptions::update);
        route.post("/issues/{issue}/move", issue_moves::store);

        route.get("/mentions/search", mentions::index);

        route.post("/issues/{issue}/comments", issue_comments::store);
        route.patch("/issues/{issue}/comments", issue_comments::update);
        route.delete("/issues/{issue}/comments", issue_comments::destroy);
        route.patch("/issues/{issue}/comments/{comment}", issue_comments::update_by_id);
        route.delete("/issues/{issue}/comments/{comment}", issue_comments::destroy_by_id);
        route.post("/comments/{comment}/reactions", comment_reactions::store);

        route.post("/issues/{issue}/watchers", issue_watchers::store);
        route.delete("/issues/{issue}/watchers", issue_watchers::destroy);
        route.post("/issues/{issue}/votes", issue_votes::store);
        route.delete("/issues/{issue}/votes", issue_votes::destroy);

        route.post("/issues/{issue}/links", issue_links::store);
        route.delete("/issues/{issue}/links", issue_links::destroy);
        route.delete("/issues/{issue}/links/{issue_link}", issue_links::destroy_by_id);

        route.post("/issues/{issue}/worklogs", issue_worklogs::store);
        route.delete("/issues/{issue}/worklogs", issue_worklogs::destroy);
        route.delete("/issues/{issue}/worklogs/{worklog}", issue_worklogs::destroy_by_id);

        route.post("/issues/{issue}/attachments", issue_attachments::store);
        route.get("/attachments/{attachment}", issue_attachments::show);
        route.delete("/attachments/{attachment}", issue_attachments::destroy);

        route.post("/uploads/editor-images", editor_uploads::store);
        route.get("/uploads/editor-images/{file}", editor_uploads::show);

        route.get("/notifications", notifications::index);
        route.post("/notifications/read-all", notifications::read_all);
        route.post("/notifications/{notification}/read", notifications::mark_read);

        // M2: Workflows, Backlog, Sprints, Boards, Releases, Components, Reports
        route.get("/organizations/workflows", workflows::index);
        route.post("/organizations/workflows", workflows::store);
        route.patch("/organizations/workflows/{workflow}", workflows::update);
        route.delete("/organizations/workflows/{workflow}", workflows::destroy);
        route.post("/organizations/statuses", workflows::store_status);

        route.get("/organizations/workflow-schemes", workflow_schemes::index);
        route.post("/organizations/workflow-schemes", workflow_schemes::store);
        route.patch(
            "/organizations/workflow-schemes/{workflow_scheme}",
            workflow_schemes::update,
        );
        route.delete(
            "/organizations/workflow-schemes/{workflow_scheme}",
            workflow_schemes::destroy,
        );

        route.get("/projects/{project}/backlog", backlog::index);
        route.get("/projects/{project}/board", boards::show);
        route.get("/projects/{project}/board/settings", board_settings::edit);
        route.patch("/projects/{project}/board/settings", board_settings::update);

        route.post("/projects/{project}/sprints", sprints::store);
        route.patch("/sprints/{sprint}", sprints::update);
        route.delete("/sprints/{sprint}", sprints::destroy);
        route.post("/sprints/{sprint}/start", sprint_starts::store);
        route.post("/sprints/{sprint}/complete", sprint_completions::store);

        route.patch("/issues/{issue}/rank", backlog::rank);
        route.get("/issues/{issue}/transitions", issue_transitions::index);
        route.post("/issues/{issue}/transitions", issue_transitions::store);

        route.get("/projects/{project}/releases", releases::index);
        route.post("/projects/{project}/releases", releases::store);
        route.get("/projects/{project}/releases/{version}", releases::show);
        route.patch("/projects/{project}/releases/{version}", releases::update);
        route.delete("/projects/{project}/releases/{version}", releases::destroy);

        route.get("/projects/{project}/components", components::index);
        route.post("/projects/{project}/components", components::store);
        route.patch("/projects/{project}/components/{component}", components::update);
        route.delete("/projects/{project}/components/{component}", components::destroy);

        route.get("/projects/{project}/reports", reports::index);
        route.get("/projects/{project}/reports/{report_type}", reports::show);

        route.get("/search/quick", quick_search::index);

        // M3: Issue Navigator, JQL, Saved Filters, Bulk Ops, Dashboards, Custom Fields, Screens & Security
        route.get("/issues", issue_navigator::index);
        route.get("/issues/export", issue_navigator::export);
        route.get("/jql/autocomplete", jql_autocomplete::index);
        route.post("/issues/bulk", bulk_issues::store);

        route.get("/filters", saved_filters::index);
        route.post("/filters", saved_filters::store);
        route.patch("/filters/{saved_filter}", saved_filters::update);
        route.delete("/filters/{saved_filter}", saved_filters::destroy);
        route.post("/filters/{saved_filter}/favorite", saved_filters::favorite);
        route.delete("/filters/{saved_filter}/favorite", saved_filters::unfavorite);
        route.post("/filters/{saved_filter}/subscriptions", filter_subscriptions::store);
        route.patch("/filters/{saved_filter}/subscriptions", filter_subscriptions::update);
        route.delete("/filters/{saved_filter}/subscriptions", filter_subscriptions::destroy);
        route.patch(
            "/filters/{saved_filter}/subscriptions/{subscription}",
            filter_subscriptions::update_by_id,
        );
        route.delete(
            "/filters/{saved_filter}/subscriptions/{subscription}",
            filter_subscriptions::destroy_by_id,
        );

        route.get("/dashboards", dashboards::index);
        route.post("/dashboards", dashboards::store);
        route.get("/dashboards/{dashboard}", dashboards::show);
        route.patch("/dashboards/{dashboard}", dashboards::update);
        route.delete("/dashboards/{dashboard}", dashboards::destroy);
        route.post("/dashboards/{dashboard}/gadgets", dashboard_gadgets::store);
        route.patch("/dashboards/{dashboard}/gadgets", dashboard_gadgets::update);
        route.delete("/dashboards/{dashboard}/gadgets", dashboard_gadgets::destroy);
        route.patch(
            "/dashboards/{dashboard}/gadgets/{gadget}",
            dashboard_gadgets::update_by_id,
        );
        route.delete(
            "/dashboards/{dashboard}/gadgets/{gadget}",
            dashboard_gadgets::destroy_by_id,
        );

        route.get("/admin/custom-fields", custom_fields::index);
        route.post("/admin/custom-fields", custom_fields::store);
        route.patch("/admin/custom-fields/{custom_field}", custom_fields::update);
        route.delete("/admin/custom-fields/{custom_field}", custom_fields::destroy);

        route.get("/admin/field-screens", field_screens::index);
        route.post("/admin/field-screens", field_screens::store);
        route.patch("/admin/field-screens/{id}", field_screens::update);
        route.delete("/admin/field-screens/{id}", field_screens::destroy);

        route.get("/admin/security-schemes", issue_security_schemes::index);
        route.post("/admin/security-schemes", issue_security_schemes::store);
        route.patch(
            "/admin/security-schemes/{issue_security_scheme}",
            issue_security_schemes::update,
        );
        route.delete(
            "/admin/security-schemes/{issue_security_scheme}",
            issue_security_schemes::destroy,
        );

        // M4: Automation Rules, Dev Integrations, Jira Importer, Audit Log & Webhooks
        route.get("/projects/{project}/automation", automation_rules::project_index);
        route.get(
            "/projects/{project}/automation/builder",
            automation_rules::project_create_builder,
        );
        route.post("/projects/{project}/automation", automation_rules::project_store);
        route.get(
            "/projects/{project}/automation/{automation_rule}/edit",
            automation_rules::project_edit_builder,
        );
        route.patch(
            "/projects/{project}/automation/{automation_rule}",
            automation_rules::project_update,
        );
        route.delete(
            "/projects/{project}/automation/{automation_rule}",
            automation_rules::project_destroy,
        );
        route.get(
            "/projects/{project}/automation/{automation_rule}/runs",
            automation_rules::project_runs,
        );

        route.get("/admin/automation", automation_rules::admin_index);
        route.get("/admin/automation/builder", automation_rules::admin_create_builder);
        route.post("/admin/automation", automation_rules::admin_store);
        route.get(
            "/admin/automation/{automation_rule}/edit",
            automation_rules::admin_edit_builder,
        );
        route.patch("/admin/automation/{automation_rule}", automation_rules::admin_update);
        route.delete("/admin/automation/{automation_rule}", automation_rules::admin_destroy);
        route.get("/admin/automation/{automation_rule}/runs", automation_rules::admin_runs);

        route.get("/admin/integrations", dev_integrations::index);
        route.post("/admin/integrations", dev_integrations::store);
        route.patch("/admin/integrations/{dev_integration}", dev_integrations::update);
        route.delete("/admin/integrations/{dev_integration}", dev_integrations::destroy);

        // M6: Apps & Integrations Hub, Read-Only Directory, OIDC SSO, OAuth 2.0 3LO & User Suspension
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

        route.post("/admin/oauth-apps", admin_oauth_apps::store);
        route.patch("/admin/oauth-apps/{oauth_app}", admin_oauth_apps::update);
        route.delete("/admin/oauth-apps/{oauth_app}", admin_oauth_apps::destroy);

        route.post("/admin/users/{user}/suspend", admin_user_suspensions::store);
        route.delete("/admin/users/{user}/suspend", admin_user_suspensions::destroy);

        route.get("/oauth/authorize", oauth_server::authorize);
        route.post("/oauth/authorize", oauth_server::approve);

        route.get("/projects/{project}/apps/{plugin_id}", project_apps::show);

        route.get("/admin/importer", importer::index);
        route.post("/admin/importer", importer::store);
        route.get("/admin/importer/{import_job}", importer::show);

        route.get("/admin/audit-log", audit_logs::index);

        route.get("/admin/webhooks", webhooks::index);
        route.post("/admin/webhooks", webhooks::store);
        route.patch("/admin/webhooks/{webhook}", webhooks::update);
        route.delete("/admin/webhooks/{webhook}", webhooks::destroy);
    });

    route.fallback(async || laravel::abort(404));
}
