use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::{PreventRequestForgery, Throttle, Timeout};
use laravel::prelude::*;
use laravel::time::ToSpan;

use crate::http::handlers::{
    admin_apps, admin_directories, admin_oauth_apps, admin_oidc_providers, admin_org_domains, admin_overview,
    admin_user_suspensions, agent_accounts, agent_runtime_settings, ai_ubiquity, api_token_suspensions, api_tokens,
    app_extensions, approval_inbox, approval_previews, approval_reviewers, approvals, audit_logs, auth,
    automation_rules, backlog, board_columns, board_settings, boards, bulk_issues, calendar_sync, checklist_templates,
    collaboration_sync, comment_reactions, components, crm, custom_fields, cycle_cadences, dashboard_gadgets,
    dashboards, dev_integrations, discovery, editor_uploads, enterprise_compliance, enterprise_integrations,
    field_screens, filter_subscriptions, financials, goal_key_results, goal_links, goals, governance_bundles, groups,
    guest_sandbox, health_pulse, hierarchy_levels, importer, invitation_accepts, invitations, issue_archives,
    issue_attachments, issue_checklists, issue_clones, issue_commands, issue_comments, issue_descriptions,
    issue_drafts, issue_flags, issue_links, issue_moves, issue_navigator, issue_placements, issue_previews,
    issue_security_schemes, issue_templates, issue_transitions, issue_votes, issue_watchers, issue_web_links,
    issue_worklogs, issues, itsm_portal, jira_sync, jql_autocomplete, managed_apps, mentions, my_tasks,
    notification_preferences, notification_schemes, notifications, oauth_server, onboarding_checklists, option_bundles,
    organization_logos, organization_switches, organizations, page_ai, page_analytics, page_approval_reviewers,
    page_approvals, page_assets, page_change_requests, page_collab, page_comments, page_databases, page_exports,
    page_freshness, page_imports, page_issue_links, page_labels, page_macros, page_openapi, page_public_links,
    page_spaces, page_synced_blocks, page_template_content, page_tree, page_versions, page_watchers, pages,
    permission_schemes, planning, pmo_governance, profile, profile_locales, project_access_requests,
    project_approval_flow, project_apps, project_archived_issues, project_archives, project_blueprints, project_boards,
    project_calendar, project_custom_filters, project_favorites, project_feedback, project_fields, project_forms,
    project_inbox, project_memories, project_roles, project_settings, project_shares, project_shortcuts, project_teams,
    project_templates, project_view_configs, project_views, projects, proofing_approvals, public_boards, public_forms,
    quick_search, recurring_tasks, redmine_sync, releases, reports, resource_planner, saved_filters, setup,
    space_approval_flow, space_git_sync, space_guests, sprint_completions, sprint_starts, sprints, sync_wizard,
    system_branding_assets, system_settings, system_test_mail, table_views, teams, timesheets, trash, webhooks,
    welcome, workflow_field_rules, workflow_schemes, workflows, workspace_trash, your_work,
};
use crate::http::middleware::block_guest_workspace_routes;

pub fn routes(route: &mut Router) {
    route.get("/", welcome::root);
    route.get("/home", welcome::home);
    route.get("/setup", setup::show);
    route.post("/setup/admin", setup::store_admin);
    route.get("/system/branding/{slot}", system_branding_assets::show);

    route.patch("/profile/locale", profile_locales::update_locale);
    route.patch("/profile/theme", profile_locales::update_theme);
    route.patch("/profile/density", profile_locales::update_density);

    // Public revocable iCalendar (.ics) feeds (token-authenticated)
    route.get("/feeds/ical/{token}", calendar_sync::serve_ical);

    // M9: Unauthenticated public intake forms
    route.get("/intake/{token}", public_forms::show);
    route
        .post("/intake/{token}", public_forms::submit)
        .without_middleware::<PreventRequestForgery>()
        .middleware(Throttle::per_minute(30).bucket("public-intake"));

    // Public Roadmaps / DeployBoards / Release Changelogs (unauthenticated)
    route.get("/public/boards/{slug}", public_boards::show_public);
    route
        .post("/public/boards/{slug}/interact", public_boards::interact_public)
        .without_middleware::<PreventRequestForgery>()
        .middleware(Throttle::per_minute(60).bucket("public-board-interact"));
    route
        .post("/public/boards/{slug}/intake", public_boards::intake_public)
        .without_middleware::<PreventRequestForgery>()
        .middleware(Throttle::per_minute(30).bucket("public-board-intake"));

    // Branded Helpdesk / Service Portal (unauthenticated unlimited Portal Requesters + KB Deflection)
    route.get("/portal/{slug}", itsm_portal::show_public_portal);
    route
        .post("/portal/{slug}/deflect", itsm_portal::deflect_public_portal)
        .without_middleware::<PreventRequestForgery>()
        .middleware(Throttle::per_minute(60).bucket("public-portal-deflect"));
    route
        .post("/portal/{slug}/tickets", itsm_portal::submit_public_ticket)
        .without_middleware::<PreventRequestForgery>()
        .middleware(Throttle::per_minute(30).bucket("public-portal-ticket"));

    // SCIM 2.0 RFC 7643/7644 Provisioning Server (Bearer token auth, no CSRF, rate limited)
    route
        .get("/scim/v2/Users", enterprise_compliance::scim_list_users)
        .without_middleware::<PreventRequestForgery>()
        .middleware(Throttle::per_minute(120).bucket("scim-v2"));
    route
        .post("/scim/v2/Users", enterprise_compliance::scim_create_user)
        .without_middleware::<PreventRequestForgery>()
        .middleware(Throttle::per_minute(120).bucket("scim-v2"));
    route
        .patch("/scim/v2/Users/{id}", enterprise_compliance::scim_patch_user)
        .without_middleware::<PreventRequestForgery>()
        .middleware(Throttle::per_minute(120).bucket("scim-v2"));
    route
        .get("/scim/v2/Groups", enterprise_compliance::scim_list_groups)
        .without_middleware::<PreventRequestForgery>()
        .middleware(Throttle::per_minute(120).bucket("scim-v2"));

    // SAML 2.0 SP Metadata XML
    route.get(
        "/auth/saml/{saml_provider}/metadata",
        enterprise_compliance::saml_sp_metadata,
    );

    // Unauthenticated public shared Docs links
    route.get("/public/docs/{token}", page_public_links::show);
    route
        .post("/public/docs/{token}/unlock", page_public_links::unlock)
        .without_middleware::<PreventRequestForgery>();
    route.get("/public/docs/{token}/pages/{page}", page_public_links::show_subpage);
    route.get(
        "/public/docs/{token}/assets/{page_asset}",
        page_public_links::show_asset,
    );

    route.get("/auth/{provider}/redirect", auth::social::redirect);
    route.get("/auth/{provider}/callback", auth::social::callback);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::login::show);
        route.get("/login/org/{slug}", auth::login::show_org);
        route.get("/login/sso", auth::login::sso_show);
        route
            .post("/login/sso/discover", auth::login::sso_discover)
            .middleware(Throttle::per_minute(20).bucket("sso-discover"));
        route.post("/login", auth::login::store);

        route.get("/register", auth::register::show);
        route.post("/register", auth::register::store);

        route.get("/forgot-password", auth::passwords::show_forgot);
        route
            .post("/forgot-password", auth::passwords::send_reset_link)
            .middleware(Throttle::per_minute(5).bucket("forgot-password"));
        route.get("/reset-password/{token}", auth::passwords::show_reset);
        route.post("/reset-password", auth::passwords::reset);

        route.get("/auth/oidc/{slug}/redirect", auth::oidc::redirect);
        route.get("/auth/oidc/{slug}/callback", auth::oidc::callback);

        route.get("/two-factor-challenge", auth::two_factor::challenge_show);
        route.post("/two-factor-challenge", auth::two_factor::challenge_store);
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", auth::login::destroy);
        {
            use crate::http::handlers::wasm_apps;
            use laravel::http::middleware::LimitBody;
            route.post("/apps/http-probe/invoke", wasm_apps::probe).middleware((
                LimitBody::bytes(1024),
                Throttle::per_minute(10).bucket("app-http-probe"),
            ));
            route
                .post("/apps/test-cases/session", wasm_apps::open)
                .middleware((LimitBody::bytes(1024), Throttle::per_minute(30).bucket("app-frame")));
            route
                .post("/apps/test-cases/invoke", wasm_apps::invoke)
                .middleware((LimitBody::bytes(8192), Throttle::per_minute(60).bucket("app-call")));
            route
                .post("/apps/test-cases/retention", wasm_apps::retention)
                .middleware((LimitBody::bytes(1024), Throttle::per_minute(10).bucket("app-retention")));
        }

        route.get("/verify-email", auth::verification::notice);
        route
            .post("/verify-email", auth::verification::resend)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", auth::verification::verify)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));

        route.middleware(block_guest_workspace_routes).group(|route| {
            route.get("/your-work", your_work::index);
            route.get("/admin/system/overview", admin_overview::system_index);
            route.get("/admin/overview", admin_overview::org_index);
            route.get("/admin/system-settings", system_settings::show);
            route.get("/admin/system-apps", managed_apps::system);
            route.post("/admin/system-apps", managed_apps::publish);
            route
                .post(
                    "/admin/system-apps/packages",
                    crate::http::handlers::system_apps::review,
                )
                .middleware(laravel::http::middleware::LimitBody::bytes(
                    integration_sdk::app_package::MAX_BYTES.div_ceil(3) * 4 + 1024,
                ));
            route
                .post("/admin/development-apps", managed_apps::development)
                .middleware(laravel::http::middleware::LimitBody::bytes(1024));
            route
                .post("/admin/development-apps/preview", managed_apps::preview)
                .middleware((
                    laravel::http::middleware::LimitBody::bytes(1024),
                    Throttle::per_minute(20).bucket("dev-preview"),
                ));
            route.get("/admin/managed-apps", managed_apps::index);
            route.post("/admin/managed-apps", managed_apps::change);
            route.patch("/admin/system-settings", system_settings::update);
            route.post(
                "/admin/system-settings/branding-assets/{slot}",
                system_branding_assets::store,
            );
            route.delete(
                "/admin/system-settings/branding-assets/{slot}",
                system_branding_assets::destroy,
            );
            route.post("/admin/system-settings/test-mail", system_test_mail::store);
            route.patch(
                "/admin/system-settings/social-providers/{provider}",
                system_settings::update_social_provider,
            );
            route.get("/admin/settings/ai", page_ai::system_show);
            route.patch("/admin/settings/ai", page_ai::system_update);
            route.post("/admin/settings/ai/test", page_ai::system_test);
            route.post("/admin/settings/ai/models", page_ai::system_models);

            route.post("/setup/organization", setup::store_organization);
            route.post("/setup/project", setup::store_project);
            route.post("/setup/invite", setup::store_invite);

            route.patch("/onboarding/checklist", onboarding_checklists::update);
        });

        route.get("/profile", profile::show);
        route.patch("/profile", profile::update);
        route.patch("/profile/agent-runtime", agent_runtime_settings::update_user);
        route.put("/profile/password", profile::update_password);
        route.post("/profile/avatar", profile::upload_avatar);
        route.get("/profile/avatar/{user}", profile::avatar);
        route.get("/profile/social/{provider}/connect", auth::social::connect);
        route.delete("/profile/social/{provider}", auth::social::disconnect);
        route.get("/profile/sessions", auth::sessions::index);
        route.delete("/profile/sessions/{session_id}", auth::sessions::destroy);
        route.post("/profile/sessions/revoke-others", auth::sessions::revoke_others);
        route.post("/profile/logout-other-devices", auth::sessions::logout_other_devices);
        route.get("/profile/two-factor/status", auth::two_factor::status);
        route.post("/profile/two-factor/setup", auth::two_factor::setup);
        route.post("/profile/two-factor/confirm", auth::two_factor::confirm);
        route.delete("/profile/two-factor", auth::two_factor::destroy);
        route.post(
            "/profile/two-factor/recovery-codes",
            auth::two_factor::regenerate_recovery_codes,
        );

        route.get("/profile/api-tokens", api_tokens::index);
        route.post("/profile/api-tokens", api_tokens::store);
        route.patch("/profile/api-tokens/{token}", api_tokens::update);
        route.delete("/profile/api-tokens/{token}", api_tokens::destroy);
        route.post("/profile/api-tokens/{token}/suspend", api_token_suspensions::store);
        route.delete("/profile/api-tokens/{token}/suspend", api_token_suspensions::destroy);

        route.get("/organizations", organizations::index);
        route.post("/organizations", organizations::store);
        route.post("/organizations/switch/{organization}", organization_switches::store);
        route.middleware(block_guest_workspace_routes).group(|route| {
            route.get("/organizations/settings", organizations::settings);
            route.patch("/organizations/settings", organizations::update);
            route.get("/organizations/settings/ai", page_ai::org_show);
            route.patch("/organizations/settings/ai", page_ai::org_update);
            route.post("/organizations/settings/ai/test", page_ai::org_test);
            route.post("/organizations/settings/ai/models", page_ai::org_models);
            route.post("/organizations/logo", organization_logos::store);
            route.get("/organizations/{organization}/logo", organization_logos::show);
            route.get("/organizations/project-templates", project_templates::index);
            route.delete(
                "/organizations/project-templates/{template}",
                project_templates::destroy,
            );

            route.get("/organizations/members", invitations::index);
            route.patch("/organizations/members/{member}", invitations::update_member);
            route.patch(
                "/organizations/global-permissions",
                invitations::update_global_permissions,
            );
            route.post("/organizations/invitations", invitations::store);
            route.delete("/organizations/invitations/{invitation}", invitations::destroy);
        });

        route.get("/invitations/{token}/accept", invitation_accepts::show);
        route.post("/invitations/{token}/accept", invitation_accepts::store);

        route.middleware(block_guest_workspace_routes).group(|route| {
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
            route.post("/projects/{project}/avatar", projects::upload_avatar);
            route.get("/projects/{project}/avatar", projects::avatar);
            route.post("/projects/{project}/background", projects::upload_background);
            route.get("/projects/{project}/background", projects::background);
            route.patch(
                "/projects/{project}/settings/agent-runtime",
                agent_runtime_settings::update_project,
            );
            #[cfg(feature = "agent-runtime")]
            route
                .patch(
                    "/projects/{project}/settings/agent-runtime/runner",
                    agent_runtime_settings::update_runner,
                )
                .middleware(laravel::http::middleware::LimitBody::bytes(8192));

            route.post("/projects/{project}/templates", project_templates::store);
            route.post("/projects/{project}/roles", project_roles::store);
            route.patch(
                "/projects/{project}/roles/{project_role_assignment}",
                project_roles::update,
            );
            route.delete("/projects/{project}/roles", project_roles::destroy);
            route.post("/projects/{project}/access-requests", project_access_requests::store);
            route.post(
                "/projects/{project}/access-requests/{project_access_request}/approve",
                project_access_requests::approve,
            );
            route.post(
                "/projects/{project}/access-requests/{project_access_request}/deny",
                project_access_requests::deny,
            );
            route.post("/projects/{project}/custom-filters", project_custom_filters::store);
            route.patch(
                "/projects/{project}/custom-filters/{board_quick_filter}",
                project_custom_filters::update,
            );
            route.delete(
                "/projects/{project}/custom-filters/{board_quick_filter}",
                project_custom_filters::destroy,
            );
            route.patch("/projects/{project}/fields/{custom_field}", project_fields::update);
            route.post("/projects/{project}/archive", project_archives::store);
            route.delete("/projects/{project}/archive", project_archives::destroy);

            // M5.1-B: Project header, actions, views config & deletion
            route.delete("/projects/{project}", projects::destroy);
            route.get(
                "/projects/{project}/preferences",
                crate::http::handlers::project_preferences::show,
            );
            route.patch(
                "/projects/{project}/preferences",
                crate::http::handlers::project_preferences::update,
            );
            route.patch("/projects/{project}/views", project_view_configs::update);
            route.get("/projects/{project}/teams", project_teams::index);
            route.post("/projects/{project}/teams", project_teams::store);
            route.delete("/projects/{project}/teams/{team}", project_teams::destroy);
            route.post("/projects/{project}/favorite", project_favorites::store);
            route.delete("/projects/{project}/favorite", project_favorites::destroy);
            route.get("/projects/{project}/share", project_shares::show);
            route.patch("/projects/{project}/share/access", project_shares::update_access);
            route.post("/projects/{project}/feedback", project_feedback::store);
            route.get(
                "/projects/{project}/automation/audit-log",
                automation_rules::project_audit_log,
            );

            // M5.1-C: Project views & issue archiving
            route.get("/projects/{project}/summary", project_views::summary);
            route.get("/projects/{project}/archived", project_archived_issues::index);
            route.post("/issues/{issue}/archive", issue_archives::store);
            route.delete("/issues/{issue}/archive", issue_archives::destroy);
            route.get("/projects/{project}/attachments", project_views::attachments);
            route.get("/projects/{project}/development", project_views::development);
            route.get("/projects/{project}/shortcuts", project_shortcuts::index);
            route.post("/projects/{project}/shortcuts", project_shortcuts::store);
            route.patch(
                "/projects/{project}/shortcuts/{project_shortcut}",
                project_shortcuts::update,
            );
            route.delete(
                "/projects/{project}/shortcuts/{project_shortcut}",
                project_shortcuts::destroy,
            );

            route.get("/projects/{project}/issue-templates", issue_templates::index);
            route.post("/projects/{project}/issue-templates", issue_templates::store);
            route.patch(
                "/projects/{project}/issue-templates/{issue_template}",
                issue_templates::update,
            );
            route.delete(
                "/projects/{project}/issue-templates/{issue_template}",
                issue_templates::destroy,
            );
            route.get(
                "/projects/{project}/issue-templates/{issue_template}/apply",
                issue_templates::apply,
            );

            route.get("/projects/{project}/trash", trash::index);
            route.post("/projects/{project}/trash/restore", trash::restore);
            route.delete("/projects/{project}/trash/purge", trash::purge);

            route.get("/projects/{project}/issues", issues::index);
            route.post("/projects/{project}/issues", issues::store);

            route.get("/issues/create-meta", issues::create_meta);
            route.get("/projects/{project}/issue-create-fields", issues::create_fields);
            route.get("/issues/{issue}/activity", issues::activity);
            route.get("/browse/{key}", issues::show_by_key);
            route.get(
                "/legacy/redmine/{connection_id}/issues/{source_id}",
                issues::legacy_redmine,
            );
            route.get("/issues/preview/{key}", issue_previews::show);
            route.get(
                "/projects/{project}/issues/{issue}/preview",
                crate::http::handlers::project_issue_previews::show,
            );
            route.patch("/issues/{issue}", issues::update);
            route.delete("/issues/{issue}", issues::destroy);
            route.patch("/issues/{issue}/description", issue_descriptions::update);
            route.post("/issues/{issue}/move", issue_moves::store);
            route.post("/issues/{issue}/clone", issue_clones::store);
            route.get("/issues/{issue}/workflow", workflows::issue_workflow);
            route.post(
                "/issues/{issue}/workflow/statuses",
                workflows::attach_status_to_issue_workflow,
            );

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
            route.patch("/issues/{issue}/links/{issue_link}", issue_links::update_by_id);
            route.delete("/issues/{issue}/links", issue_links::destroy);
            route.delete("/issues/{issue}/links/{issue_link}", issue_links::destroy_by_id);

            route.post("/issues/{issue}/web-links", issue_web_links::store);
            route.delete("/issues/{issue}/web-links/{issue_web_link}", issue_web_links::destroy);

            route.get("/issues/{issue}/placements", issue_placements::index);
            route.post("/issues/{issue}/placements", issue_placements::store);
            route.delete("/issues/{issue}/placements/{project}", issue_placements::destroy);

            route.get("/organizations/hierarchy-levels", hierarchy_levels::index);
            route.post("/organizations/hierarchy-levels", hierarchy_levels::store);
            route.patch(
                "/organizations/hierarchy-levels/{organization_hierarchy_level}",
                hierarchy_levels::update_level,
            );
            route.delete(
                "/organizations/hierarchy-levels/{organization_hierarchy_level}",
                hierarchy_levels::destroy,
            );

            route.post("/issues/{issue}/worklogs", issue_worklogs::store);
            route.delete("/issues/{issue}/worklogs", issue_worklogs::destroy);
            route.delete("/issues/{issue}/worklogs/{worklog}", issue_worklogs::destroy_by_id);

            route.post("/issues/{issue}/attachments", issue_attachments::store);
            route.get("/attachments/{attachment}", issue_attachments::show);
            route.delete("/attachments/{attachment}", issue_attachments::destroy);

            route.post("/uploads/editor-images", editor_uploads::store);
            route.get("/uploads/editor-images/{file}", editor_uploads::show);

            route.get("/issues/{issue}/checklists", issue_checklists::index);
            route.post("/issues/{issue}/checklists", issue_checklists::store);
            route.patch("/issues/{issue}/checklists/reorder", issue_checklists::reorder);
            route.patch("/issues/{issue}/checklists/{checklist_item}", issue_checklists::update);
            route.delete("/issues/{issue}/checklists/{checklist_item}", issue_checklists::destroy);
            route.post(
                "/issues/{issue}/checklists/{checklist_item}/convert",
                issue_checklists::convert_to_subtask,
            );

            route.post("/issues/{issue}/mute", notification_preferences::mute_issue);
            route.delete("/issues/{issue}/mute", notification_preferences::unmute_issue);
        });

        route.get("/notifications", notifications::index);
        route.get("/notifications/inbox", notifications::inbox);
        route.get("/notifications/preferences", notification_preferences::show);
        route.patch("/notifications/preferences", notification_preferences::update);
        route.post("/notifications/read-all", notifications::read_all);
        route.post("/notifications/{notification}/read", notifications::mark_read);
        route.post("/notifications/{notification}/unread", notifications::mark_unread);

        // Sandboxed External Guest Collaboration (strict client_visible + Internal Note isolation + Expiring Shares)
        route.get("/guest/shared-work", guest_sandbox::list_shared_work);
        route.get("/guest/shared-work/issues/{issue}", guest_sandbox::show_shared_issue);
        route.post(
            "/guest/shared-work/issues/{issue}/comments",
            guest_sandbox::comment_shared_issue,
        );

        // Passkeys / WebAuthn Credentials
        route.get("/profile/passkeys", enterprise_compliance::list_passkeys);
        route.post("/profile/passkeys", enterprise_compliance::store_passkey);

        // M2: Workflows, Backlog, Sprints, Boards, Releases, Components, Reports
        route.middleware(block_guest_workspace_routes).group(|route| {
            route.get("/organizations/workflows", workflows::index);
            route.post("/organizations/workflows", workflows::store);
            route.patch("/organizations/workflows/{workflow}", workflows::update);
            route.delete("/organizations/workflows/{workflow}", workflows::destroy);
            route.post("/organizations/statuses", workflows::store_status);
            route.patch("/organizations/statuses/{status}", workflows::update_status);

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
            route.get("/projects/{project}/boards", project_boards::index);
            route.post("/projects/{project}/boards", project_boards::store);
            route.get("/projects/{project}/boards/{board}", boards::show_for_board);
            route.patch("/projects/{project}/boards/{board}", project_boards::update_board);
            route.delete("/projects/{project}/boards/{board}", project_boards::destroy);
            route.get("/boards", project_boards::org_index);
            route.post("/boards", project_boards::org_store);
            route.get("/boards/{board}", boards::show_cross_project);
            route.delete("/boards/{board}", project_boards::org_destroy);
            route.post("/boards/{board}/cards/{issue}/axis-move", project_boards::axis_move);
            route.get("/projects/{project}/board/settings", board_settings::edit);
            route.patch("/projects/{project}/board/settings", board_settings::update);
            route.post("/projects/{project}/board/columns", board_columns::store);
            route.patch(
                "/projects/{project}/board/columns/{board_column}",
                board_columns::update,
            );
            route.delete(
                "/projects/{project}/board/columns/{board_column}",
                board_columns::destroy,
            );
            route.post("/issues/{issue}/flag", issue_flags::store);
            route.delete("/issues/{issue}/flag", issue_flags::destroy);

            route.post("/projects/{project}/sprints", sprints::store);
            route.patch("/sprints/{sprint}", sprints::update);
            route.delete("/sprints/{sprint}", sprints::destroy);
            route.post("/sprints/{sprint}/start", sprint_starts::store);
            route.post("/sprints/{sprint}/complete", sprint_completions::store);
            // M5.1-D: Complete sprint summary
            route.get("/sprints/{sprint}/completion-summary", sprint_completions::summary);

            route.patch("/issues/{issue}/rank", backlog::rank);
            route.get("/issues/{issue}/transitions", issue_transitions::index);
            route.post("/issues/{issue}/transitions", issue_transitions::store);

            route.get("/projects/{project}/releases", releases::index);
            route.get("/projects/{project}/releases/shared", releases::list_shared);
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

            route.post(
                "/projects/{project}/custom-fields/recalculate",
                custom_fields::recalculate_project,
            );
            route.get("/projects/{project}/cycle-cadence", cycle_cadences::show);
            route.put("/projects/{project}/cycle-cadence", cycle_cadences::upsert);
            route.post("/projects/{project}/cycle-cadence/tick", cycle_cadences::run_tick);
        });

        route.get("/search/quick", quick_search::index);

        // M3: Issue Navigator, JQL, Saved Filters, Bulk Ops, Dashboards, Custom Fields, Screens & Security
        route.middleware(block_guest_workspace_routes).group(|route| {
            route.get("/issues", issue_navigator::index);
            route.get("/issues/export", issue_navigator::export);
            route.get("/jql/autocomplete", jql_autocomplete::index);
            route.post("/issues/bulk", bulk_issues::store);
            route.get("/issues/bulk/jobs/{bulk_operation_job}", bulk_issues::show_job);
            route.post("/issues/{issue}/commands", issue_commands::store);
            route.post("/issues/{issue}/comments/{comment}/resolve", issue_comments::resolve);
            route.delete("/issues/{issue}/comments/{comment}/resolve", issue_comments::reopen);

            route.get("/projects/tree", projects::tree);

            // Timesheets Hub, Live Timer & Approval Locking
            route.get("/activity-types", timesheets::activity_types_index);
            route.post("/activity-types", timesheets::activity_types_store);
            route.get("/timers/active", timesheets::active_timer);
            route.post("/timers/start", timesheets::start_timer);
            route.post("/timers/{worklog_timer}/stop", timesheets::stop_timer);
            route.get("/timesheets", timesheets::index);
            route.post("/timesheets/entries", timesheets::store_entry);
            route.post("/timesheets/submit", timesheets::submit_period);
            route.post("/timesheets/{timesheet_period}/review", timesheets::review_period);
            route.post("/timesheets/{timesheet_period}/lock", timesheets::lock_period);
            route.get("/timesheets/export", timesheets::export_csv);

            // Org-Wide Resource Planner, Placeholders & Soft/Hard Bookings
            route.get("/resource-planner", resource_planner::index);
            route.post("/job-roles", resource_planner::store_job_role);
            route.post("/placeholder-users", resource_planner::store_placeholder);
            route.post(
                "/placeholder-users/{placeholder_user}/swap",
                resource_planner::swap_placeholder,
            );
            route.post("/resource-bookings", resource_planner::store_booking);
            route.patch(
                "/resource-bookings/{resource_booking}",
                resource_planner::update_booking,
            );
            route.delete(
                "/resource-bookings/{resource_booking}",
                resource_planner::destroy_booking,
            );

            // Project Financials, Dual Rate Cards, Budgets, EVM & Portfolio Margin Rollup
            route.get("/portfolio/financials", financials::portfolio_summary);
            route.get("/projects/{project}/financials", financials::show);
            route.post("/projects/{project}/rate-cards", financials::upsert_rate_card);
            route.post("/projects/{project}/budgets", financials::store_budget);
            route.post(
                "/projects/{project}/budgets/{project_budget}/items",
                financials::store_budget_item,
            );

            // Visual File Proofing & Multi-Stage Formal Approvals
            route.get("/attachments/{attachment}/proofing", proofing_approvals::show_proofing);
            route.post("/attachments/{attachment}/versions", proofing_approvals::store_version);
            route.post(
                "/attachments/{attachment}/annotations",
                proofing_approvals::store_annotation,
            );
            route.patch(
                "/annotations/{attachment_annotation}/resolve",
                proofing_approvals::resolve_annotation,
            );
            route.post(
                "/annotations/{attachment_annotation}/convert-subtask",
                proofing_approvals::convert_annotation_to_subtask,
            );
            route.get("/approvals", approvals::index);
            route.get("/approvals/inbox", approval_inbox::index);
            route.get("/approvals/inbox/count", approval_inbox::count);
            route.get("/approvals/reviewers", approval_reviewers::index);
            route.post("/approvals", approvals::store);
            route.get("/projects/{project}/approval-flow", project_approval_flow::show);
            route.put("/projects/{project}/approval-flow", project_approval_flow::update);
            route.delete("/projects/{project}/approval-flow", project_approval_flow::destroy);
            route.post("/approvals/{approval_request}/decide", approvals::decide);
            route.delete("/approvals/{approval_request}", approvals::destroy);
            route.patch("/approvals/{approval_request}/approvers", approvals::update);
            route.post("/approvals/{approval_request}/hand-over", approvals::hand_over);

            // PMO Governance Suite (Lifecycles/Phase Gates, RAID Log, Meetings, VSA & DORA, Freeform Grid & Pivot)
            route.get("/projects/{project}/governance", pmo_governance::show_governance);
            route.post("/projects/{project}/lifecycles", pmo_governance::store_lifecycle_stage);
            route.patch(
                "/projects/{project}/lifecycles/{project_lifecycle_stage}",
                pmo_governance::update_lifecycle_stage,
            );
            route.post("/projects/{project}/raid", pmo_governance::store_raid_item);
            route.patch("/projects/{project}/raid/{raid_item}", pmo_governance::update_raid_item);
            route.post("/projects/{project}/meetings", pmo_governance::store_meeting);
            route.post(
                "/projects/{project}/meetings/{project_meeting}/agenda",
                pmo_governance::store_agenda_item,
            );
            route.post(
                "/projects/{project}/meetings/{project_meeting}/carryover",
                pmo_governance::carryover_meeting_backlog,
            );
            route.post(
                "/meeting-agenda/{meeting_agenda_item}/convert-issue",
                pmo_governance::convert_agenda_to_issue,
            );
            route.get("/projects/{project}/vsa-dora", pmo_governance::show_vsa_dora);
            route.patch(
                "/dashboards/{dashboard}/grid-layout",
                pmo_governance::update_dashboard_grid,
            );
            route.post("/reports/pivot", pmo_governance::build_pivot_report);

            // Opt-In CRM & Zero-Friction Sales-to-Delivery Pipeline
            route.get("/crm", crm::index);
            route.patch("/crm/settings", crm::update_settings);
            route.post("/crm/contacts", crm::store_contact);
            route.post("/crm/leads", crm::store_lead);
            route.post("/crm/leads/{crm_lead}/convert", crm::convert_lead);
            route.post("/crm/products", crm::store_product);
            route.post("/crm/deals", crm::store_deal);
            route.patch("/crm/deals/{crm_deal}", crm::update_deal);
            route.post("/crm/deals/{crm_deal}/line-items", crm::store_line_item);
            route.post("/crm/activities", crm::store_activity);
            route.post("/crm/activities/{crm_activity}/complete", crm::complete_activity);
            route.post("/crm/deals/{crm_deal}/smart-doc", crm::generate_smart_doc);
            route.post("/crm/deals/{crm_deal}/win", crm::win_deal);

            // ITSM Helpdesk, SLA Engine & CMDB Assets
            route.post("/projects/{project}/service-portals", itsm_portal::store_portal);
            route.post(
                "/projects/{project}/service-portals/{service_portal}/request-types",
                itsm_portal::store_request_type,
            );
            route.post("/projects/{project}/sla-policies", itsm_portal::store_sla_policy);
            route.post("/issues/{issue}/sla/evaluate", itsm_portal::evaluate_issue_sla);
            route.get("/cmdb/assets", itsm_portal::list_cmdb_assets);
            route.post("/cmdb/assets", itsm_portal::store_cmdb_asset);
            route.post("/issues/{issue}/cmdb-assets", itsm_portal::link_cmdb_asset);

            // Guest Sharing Admin & Per-Item Client Visibility Toggle
            route.post("/projects/{project}/guest-shares", guest_sandbox::store_share);
            route.delete("/guest-shares/{work_item_share}", guest_sandbox::revoke_share);
            route.patch(
                "/issues/{issue}/client-visibility",
                guest_sandbox::toggle_client_visibility,
            );

            // Enterprise Identity (SCIM/SAML) & Compliance (SIEM, Retention/Legal Hold, Full Org Backup/Restore, Cloud Links)
            route.get("/admin/compliance", enterprise_compliance::overview);
            route.post("/admin/scim/tokens", enterprise_compliance::create_scim_token);
            route.post("/admin/saml/providers", enterprise_compliance::store_saml_provider);
            route.post("/admin/compliance/siem", enterprise_compliance::store_siem_stream);
            route.put(
                "/admin/compliance/retention",
                enterprise_compliance::upsert_retention_policy,
            );
            route.post(
                "/admin/compliance/backups",
                enterprise_compliance::create_backup_snapshot,
            );
            route.post(
                "/admin/compliance/backups/{org_backup_snapshot}/verify-restore",
                enterprise_compliance::verify_backup_restore,
            );
            route.post("/issues/{issue}/cloud-links", enterprise_compliance::store_cloud_link);

            // Workspace Semantic AI, AI Studio Guardrails, Agent Fleet v2, Whiteboards & PWA Offline Sync
            route.post("/ai/semantic/index", ai_ubiquity::index_semantic_entity);
            route.post("/ai/semantic/search", ai_ubiquity::semantic_search);
            route
                .post("/projects/{project}/ai/issue-draft", issue_drafts::store)
                .middleware((
                    Throttle::per_minute(10).bucket("ai-issue-draft"),
                    Timeout::after(90.seconds()),
                ));
            route
                .post("/issues/{issue}/ai/doc-draft", issue_drafts::doc_from_issue)
                .middleware((
                    Throttle::per_minute(10).bucket("ai-issue-draft"),
                    Timeout::after(90.seconds()),
                ));
            route.post("/projects/{project}/ai/duplicates", ai_ubiquity::detect_duplicates);
            route.put("/projects/{project}/ai/budget", ai_ubiquity::upsert_ai_budget);
            route.post("/projects/{project}/ai/evaluate", ai_ubiquity::evaluate_ai_step);
            route.post("/issues/{issue}/ai/autofill", ai_ubiquity::run_ai_autofill);
            route.post("/ai/writing-assist", ai_ubiquity::writing_assist);
            route.post("/issues/{issue}/agent-sessions", ai_ubiquity::start_agent_session);
            route.patch("/agent-sessions/{agent_session}", ai_ubiquity::update_agent_session);
            route.post("/admin/mcp-servers", ai_ubiquity::store_external_mcp_server);
            route.get("/admin/agent-fleet", ai_ubiquity::agent_fleet_console);
            route.post(
                "/projects/{project}/agentic-workflows",
                ai_ubiquity::store_agentic_workflow,
            );
            route.get("/projects/{project}/whiteboards", ai_ubiquity::project_whiteboards);
            route.post("/projects/{project}/whiteboards", ai_ubiquity::store_whiteboard);
            route.patch("/whiteboards/{whiteboard}", ai_ubiquity::update_whiteboard);
            route.post(
                "/whiteboards/{whiteboard}/sticky-to-issue",
                ai_ubiquity::sticky_to_issue,
            );
            route.post("/offline/sync", ai_ubiquity::replay_offline_sync);
            route.get("/projects/{project}/checklist-templates", checklist_templates::index);
            route.post("/projects/{project}/checklist-templates", checklist_templates::store);
            route.delete(
                "/checklist-templates/{checklist_template}",
                checklist_templates::destroy,
            );
            route.post(
                "/issues/{issue}/checklists/apply-template",
                checklist_templates::apply_to_issue,
            );

            route.get(
                "/admin/workflows/{workflow}/field-rules",
                workflow_field_rules::index_field_rules,
            );
            route.post(
                "/admin/workflows/{workflow}/field-rules",
                workflow_field_rules::store_field_rule,
            );
            route.delete(
                "/admin/workflows/{workflow}/field-rules/{workflow_field_rule}",
                workflow_field_rules::destroy_field_rule,
            );
            route.get(
                "/admin/custom-fields/{custom_field}/state-machines",
                workflow_field_rules::index_state_machines,
            );
            route.post(
                "/admin/custom-fields/{custom_field}/state-machines",
                workflow_field_rules::store_state_machine,
            );
            route.delete(
                "/admin/custom-fields/{custom_field}/state-machines/{custom_field_state_machine}",
                workflow_field_rules::destroy_state_machine,
            );
            route.get("/admin/custom-field-bundles", option_bundles::index_bundles);
            route.post("/admin/custom-field-bundles", option_bundles::store_bundle);
            route.patch(
                "/admin/custom-field-bundles/{custom_field_option_bundle}",
                option_bundles::update_bundle,
            );
            route.delete(
                "/admin/custom-field-bundles/{custom_field_option_bundle}",
                option_bundles::destroy_bundle,
            );
            route.post(
                "/admin/custom-fields/{custom_field}/detach-bundle",
                option_bundles::detach_bundle,
            );
            route.get(
                "/entities/{entity_type}/{entity_id}/custom-fields",
                option_bundles::show_entity_values,
            );
            route.put(
                "/entities/{entity_type}/{entity_id}/custom-fields",
                option_bundles::sync_entity_values,
            );
            route.put("/profile/availability", profile::update_availability);

            route.get("/calendar/feeds", calendar_sync::index_tokens);
            route.post("/calendar/feeds", calendar_sync::create_token);
            route.delete("/calendar/feeds/{calendar_feed_token}", calendar_sync::revoke_token);
            route.get("/calendar/connections", calendar_sync::index_connections);
            route.post("/calendar/connections", calendar_sync::store_connection);
            route.post(
                "/calendar/connections/{external_calendar_connection}/sync",
                calendar_sync::sync_connection,
            );
            route.delete(
                "/calendar/connections/{external_calendar_connection}",
                calendar_sync::destroy_connection,
            );

            route.get("/filters", saved_filters::index);
            route.get("/filters/list", saved_filters::list_json);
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
            route.post(
                "/projects/{project}/automation/preview",
                automation_rules::preview::project_store,
            );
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
            route.post("/admin/automation/preview", automation_rules::preview::admin_store);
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
            route.get("/admin/companion-apps", app_extensions::list_companions);
            route.post("/admin/companion-apps", app_extensions::register_companion);
            route.patch(
                "/admin/companion-apps/{app_id}/status",
                app_extensions::transition_companion,
            );
            route.delete("/admin/companion-apps/{app_id}", app_extensions::destroy_companion);
            route.get("/admin/managed-apps/policy", app_extensions::get_org_policy);
            route.put("/admin/managed-apps/policy", app_extensions::update_org_policy);
            route.get("/admin/managed-apps/observability", app_extensions::observability);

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

            route.post("/admin/users/{user}/suspend", admin_user_suspensions::store);
            route.delete("/admin/users/{user}/suspend", admin_user_suspensions::destroy);

            route.get("/oauth/authorize", oauth_server::authorize);
            route.post("/oauth/authorize", oauth_server::approve);

            route.get("/projects/{project}/apps/{plugin_id}", project_apps::show);
            route
                .post(
                    "/projects/{project}/apps/tools/invoke",
                    app_extensions::invoke_project_tool,
                )
                .middleware(Throttle::per_minute(60).bucket("app-tool-invoke"));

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

            route.get("/admin/audit-log", audit_logs::index);

            route.get("/admin/webhooks", webhooks::index);
            route.post("/admin/webhooks", webhooks::store);
            route.patch("/admin/webhooks/{webhook}", webhooks::update);
            route.delete("/admin/webhooks/{webhook}", webhooks::destroy);

            // M7: Enterprise Integrations Hub (Confluence, GitLab, CI/Alert Receivers, ChatOps, Mail Ingest, Smart Links)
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
            // Bookmarks to the old Confluence keep working once its address points here.
            route.get(
                "/display/{space_key}/{title}",
                compasify_enterprise::bridges::docs_confluence::redirect_confluence_display,
            );
            route.get(
                "/pages/viewpage.action",
                compasify_enterprise::bridges::docs_confluence::redirect_confluence_view_page,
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
                .middleware(laravel::http::middleware::LimitBody::bytes(105 * 1024 * 1024));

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
                "/sprints/{sprint}/confluence/retro-page",
                sprints::create_confluence_retro_page,
            );
            route.post(
                "/projects/{project}/releases/{version}/confluence/release-notes",
                releases::publish_confluence_release_notes,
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

            route.get("/merge-requests/review-requests", enterprise_integrations::review_requests);
            route.get("/smart-links/resolve", enterprise_integrations::resolve_smart_link);
            route.get("/profile/chat-link", enterprise_integrations::profile_chat_link_show);
            route.post("/profile/chat-link", enterprise_integrations::profile_chat_link_store);
            route.delete(
                "/profile/chat-link/{id}",
                enterprise_integrations::profile_chat_link_destroy,
            );
        });

        route.get("/docs", pages::workspace_index);
        route.post("/docs", pages::store_workspace);
        route.get("/docs/spaces", page_spaces::index);
        route.post("/docs/spaces", page_spaces::store);
        route.get("/docs/spaces/{space}", page_spaces::show);
        route.patch("/docs/spaces/{space}", page_spaces::update);
        route.delete("/docs/spaces/{space}", page_spaces::destroy);
        route.get("/docs/spaces/{space}/blog", page_spaces::blog_index);
        route.get("/docs/spaces/{space}/permissions", page_spaces::permissions_index);
        route.put("/docs/spaces/{space}/permissions", page_spaces::permissions_update);
        route.get("/docs/spaces/{space}/publishing-impact", page_spaces::publishing_impact);
        route.get("/docs/spaces/{space}/approval-flow", space_approval_flow::show);
        route.put("/docs/spaces/{space}/approval-flow", space_approval_flow::update);
        route.delete("/docs/spaces/{space}/approval-flow", space_approval_flow::destroy);
        route.get("/docs/spaces/{space}/guests", space_guests::index);
        route.post("/docs/spaces/{space}/guests", space_guests::store);
        route.delete(
            "/docs/spaces/{space}/guests/{space_guest_membership}",
            space_guests::destroy,
        );
        route.get("/docs/spaces/{space}/retention", page_analytics::show_retention);
        route.put("/docs/spaces/{space}/retention", page_analytics::update_retention);
        route.get("/docs/page-search", pages::search_pages);
        route.post(
            "/docs/comments/{page_comment}/reactions",
            page_comments::toggle_reaction,
        );
        route.get("/docs/macros/excerpt", page_macros::excerpt);
        route.get("/docs/macros/content-by-label", page_macros::content_by_label);
        route.get("/docs/macros/properties-report", page_macros::properties_report);
        route.get("/docs/macros/jql-issues", page_issue_links::jql_issues);
        route.get("/docs/macros/saved-filters", page_issue_links::saved_filters);
        route.get("/docs/spaces/{space}/databases", page_databases::index);
        route.post("/docs/spaces/{space}/databases", page_databases::store);
        route.get("/docs/databases/{page_database}", page_databases::show);
        route.patch("/docs/databases/{page_database}", page_databases::update);
        route.delete("/docs/databases/{page_database}", page_databases::destroy);
        route.post("/docs/databases/{page_database}/views", page_databases::store_view);
        route.post("/docs/databases/{page_database}/rows", page_databases::store_row);
        route.patch("/docs/database-views/{page_database_view}", page_databases::update_view);
        route.patch("/docs/database-rows/{page_database_row}", page_databases::update_row);
        route.delete("/docs/database-rows/{page_database_row}", page_databases::destroy_row);
        route.post(
            "/docs/database-rows/{page_database_row}/expand",
            page_databases::expand_row,
        );
        route.get("/docs/synced-blocks/{sync_group_id}", page_synced_blocks::show);
        route.patch("/docs/synced-blocks/{sync_group_id}", page_synced_blocks::update);
        route.get("/docs/spaces/{space}/git-sync", space_git_sync::show);
        route.put("/docs/spaces/{space}/git-sync", space_git_sync::upsert);
        route.delete("/docs/spaces/{space}/git-sync", space_git_sync::destroy);
        route.post("/docs/spaces/{space}/git-sync/pull", space_git_sync::pull);
        route.post("/docs/spaces/{space}/git-sync/push", space_git_sync::push);
        route.get("/docs/spaces/{space}/git-sync/runs", space_git_sync::runs);
        route.middleware(block_guest_workspace_routes).group(|route| {
            route.get("/docs/templates", pages::templates_index);
            route.delete("/docs/templates/{page_template}", pages::destroy_template);
            route.get("/docs/issue-search", page_issue_links::search_issues);
            route
                .post("/docs/import/preview", page_imports::preview_workspace)
                .middleware(laravel::http::middleware::LimitBody::bytes(105 * 1024 * 1024));
            route
                .post("/docs/import", page_imports::store_workspace)
                .middleware(laravel::http::middleware::LimitBody::bytes(105 * 1024 * 1024));
            route.get("/docs/import/{page_import_batch}", page_imports::show);
            route.get("/docs/trash", workspace_trash::index);
            route.post("/docs/trash/restore", workspace_trash::restore);
            route.delete("/docs/trash/purge", workspace_trash::purge);
            route.post("/docs/bulk/archive", page_tree::bulk_archive);
            route.post("/docs/bulk/move", page_tree::bulk_move);
            route.post("/docs/bulk/delete", page_tree::bulk_delete);
            route.get("/docs/macros/inline-tasks", page_macros::inline_tasks);
            route.get("/docs/labels", page_labels::index);
            route.get("/docs/labels/{page_label}", page_labels::show);
            route.get("/docs/analytics", page_analytics::index);
            route.get("/docs/spaces/{space}/analytics", page_analytics::space_index);
        });
        route.post("/docs/ai/rewrite", page_ai::rewrite).middleware((
            Throttle::per_minute(30).bucket("ai-rewrite"),
            Timeout::after(90.seconds()),
        ));
        route
            .post("/docs/ai/ask", page_ai::ask)
            .middleware((Throttle::per_minute(30).bucket("ai-docs"), Timeout::after(90.seconds())));
        route
            .post("/docs/ai/deflect", page_ai::kb_deflection)
            .middleware((Throttle::per_minute(30).bucket("ai-docs"), Timeout::after(90.seconds())));
        route
            .post("/docs/{page}/ai/summarize", page_ai::summarize)
            .middleware((Throttle::per_minute(30).bucket("ai-docs"), Timeout::after(90.seconds())));
        route
            .post("/docs/{page}/ai/issue-drafts", issue_drafts::from_page)
            .middleware((
                Throttle::per_minute(10).bucket("ai-issue-draft"),
                Timeout::after(90.seconds()),
            ));
        route
            .post("/docs/{page}/ai/summarize-diff", page_ai::summarize_diff)
            .middleware((Throttle::per_minute(30).bucket("ai-docs"), Timeout::after(90.seconds())));
        route
            .post("/docs/{page}/ai/context-pack", page_ai::context_pack)
            .middleware((Throttle::per_minute(30).bucket("ai-docs"), Timeout::after(90.seconds())));
        route.get("/docs/{page}", pages::show);
        route.patch("/docs/{page}", pages::update_meta);
        route.delete("/docs/{page}", pages::destroy);
        route.patch("/docs/{page}/content", pages::save_content);
        route.post("/docs/{page}/lock", pages::lock);
        route.delete("/docs/{page}/lock", pages::unlock);
        route.post("/docs/{page}/archive", pages::archive);
        route.delete("/docs/{page}/archive", pages::restore);
        route.post("/docs/{page}/favorite", pages::favorite);
        route.delete("/docs/{page}/favorite", pages::unfavorite);
        route.patch("/docs/{page}/move", pages::move_page);
        route.post("/docs/{page}/redirect", pages::redirect_page);
        route.patch("/docs/{page}/access", pages::update_access);
        route.post("/docs/{page}/shares", pages::store_share);
        route.delete("/docs/{page}/shares/{page_share}", pages::destroy_share);
        route.post("/docs/{page}/labels", pages::attach_label);
        route.delete("/docs/{page}/labels/{page_label}", pages::detach_label);
        route.post("/docs/{page}/save-as-template", pages::save_as_template);
        route.post("/docs/{page}/template-content", page_template_content::store);
        route.get("/docs/{page}/freshness", page_freshness::show);
        route.post("/docs/{page}/freshness", page_freshness::store);
        route.post("/docs/{page}/convert-to-issue", page_issue_links::convert_to_issue);
        route.post("/docs/{page}/duplicate", page_tree::duplicate);
        route.get("/docs/{page}/watchers", page_watchers::index);
        route.post("/docs/{page}/watchers", page_watchers::store);
        route.delete("/docs/{page}/watchers", page_watchers::destroy);
        route.post("/docs/{page}/mute", page_watchers::mute);
        route.delete("/docs/{page}/mute", page_watchers::unmute);
        route.post(
            "/docs/{page}/inline-tasks/{task_key}/toggle",
            page_macros::toggle_inline_task,
        );
        route.get("/docs/{page}/versions", page_versions::index);
        route.post("/docs/{page}/versions", page_versions::store);
        route.get("/docs/{page}/versions/diff", page_versions::diff);
        route.get("/docs/{page}/versions/{page_version}", page_versions::show);
        route.patch("/docs/{page}/versions/{page_version}", page_versions::update);
        route.post("/docs/{page}/versions/{page_version}/restore", page_versions::restore);
        route.get("/docs/{page}/comments", page_comments::index);
        route.post("/docs/{page}/comments", page_comments::store);
        route.patch("/docs/{page}/comments/{page_comment}", page_comments::update);
        route.delete("/docs/{page}/comments/{page_comment}", page_comments::destroy);
        route.post("/docs/{page}/comments/{page_comment}/resolve", page_comments::resolve);
        route.delete("/docs/{page}/comments/{page_comment}/resolve", page_comments::reopen);
        route.get("/docs/{page}/assets", page_assets::index);
        route.post("/docs/{page}/assets", page_assets::store);
        route.get("/docs/{page}/assets/{page_asset}", page_assets::show);
        route.delete("/docs/{page}/assets/{page_asset}", page_assets::destroy);
        route.get("/docs/{page}/export", page_exports::export);
        route.get("/docs/{page}/print", page_exports::print_view);
        route.get("/docs/{page}/public-links", page_public_links::index);
        route.post("/docs/{page}/public-links", page_public_links::store);
        route.delete(
            "/docs/{page}/public-links/{page_public_link}",
            page_public_links::destroy,
        );
        route.post("/approvals/preview", approval_previews::store);
        route.get("/docs/{page}/approvals", page_approvals::index);
        route.post("/docs/{page}/approvals", page_approvals::store);
        route.post("/docs/{page}/approvals/decide", page_approvals::decide);
        route.delete("/docs/{page}/approvals", page_approvals::destroy);
        route.patch("/docs/{page}/approvals/approvers", page_approvals::update);
        route.post("/docs/{page}/approvals/hand-over", page_approvals::hand_over);
        route.get("/docs/{page}/approvals/reviewers", page_approval_reviewers::index);
        route.post("/docs/{page}/verify", page_approvals::verify);
        route.delete("/docs/{page}/verify", page_approvals::unverify);
        route.get("/docs/{page}/preview", page_issue_links::page_preview);
        route.post("/docs/{page}/synced-blocks", page_synced_blocks::store);
        route
            .post("/docs/{page}/openapi/inspect", page_openapi::inspect)
            .middleware(Throttle::per_minute(20).bucket("docs-openapi-inspect"));
        route.get("/docs/{page}/collab/state", page_collab::state);
        route.post("/docs/{page}/collab/delta", page_collab::apply_delta);
        route.post("/docs/{page}/collab/awareness", page_collab::awareness);
        route.post("/docs/{page}/suggestions/propose", page_collab::propose_suggestion);
        route.post("/docs/{page}/suggestions/decide", page_collab::decide_suggestion);
        route.get("/docs/{page}/change-requests", page_change_requests::index);
        route.post("/docs/{page}/change-requests", page_change_requests::store);
        route.get(
            "/docs/{page}/change-requests/{page_change_request}",
            page_change_requests::show,
        );
        route.patch(
            "/docs/{page}/change-requests/{page_change_request}",
            page_change_requests::update,
        );
        route.get(
            "/docs/{page}/change-requests/{page_change_request}/collab/state",
            page_change_requests::collab_state,
        );
        route.post(
            "/docs/{page}/change-requests/{page_change_request}/collab/delta",
            page_change_requests::collab_delta,
        );
        route.post(
            "/docs/{page}/change-requests/{page_change_request}/comments",
            page_change_requests::store_comment,
        );
        route.post(
            "/docs/{page}/change-requests/{page_change_request}/approve",
            page_change_requests::approve,
        );
        route.post(
            "/docs/{page}/change-requests/{page_change_request}/merge",
            page_change_requests::merge,
        );
        route.post(
            "/docs/{page}/change-requests/{page_change_request}/close",
            page_change_requests::close,
        );

        route.middleware(block_guest_workspace_routes).group(|route| {
            route.get("/projects/{project}/docs", pages::project_index);
            route.get("/projects/{project}/memory", project_memories::index);
            route.get(
                "/projects/{project}/memory/issues/{issue}",
                project_memories::show_source_issue,
            );
            route.post("/projects/{project}/memory", project_memories::store_decision);
            route
                .post(
                    "/projects/{project}/memory/issue-draft",
                    project_memories::assistant::draft,
                )
                .middleware(Throttle::per_minute(10).bucket("project-issue-draft"));
            route.get(
                "/projects/{project}/memory/sprints/{sprint}",
                project_memories::assistant::sprint_summary,
            );
            #[cfg(feature = "agent-runtime")]
            {
                use crate::http::handlers::agent_approvals;
                route.get("/projects/{project}/agent-runs", agent_approvals::index);
                route.post(
                    "/projects/{project}/agent-runs/dead-letters/{delivery_id}/redrive",
                    agent_approvals::redrive,
                );
                route.patch("/projects/{project}/agent-runs/policy", agent_approvals::policy);
                route.post(
                    "/projects/{project}/agent-runs/approvals/{approval_id}",
                    agent_approvals::decide,
                );
                route.post(
                    "/projects/{project}/agent-runs/{run_id}/control",
                    agent_approvals::control,
                );
                route.post(
                    "/projects/{project}/agent-runs/{run_id}/rollback-summary",
                    agent_approvals::rollback,
                );
                route.post(
                    "/projects/{project}/agent-runs/suggestions/{delivery_id}/dismiss",
                    agent_approvals::dismiss_suggestion,
                );
            }
            route.get("/projects/{project}/agents", agent_accounts::index);
            route.post("/projects/{project}/agents", agent_accounts::store);
            route.delete("/projects/{project}/agents/{agent_account}", agent_accounts::destroy);
            route.patch("/projects/{project}/memory", project_memories::update);
            route.post("/projects/{project}/docs", pages::store_project);
            route
                .post("/projects/{project}/docs/import/preview", page_imports::preview_project)
                .middleware(laravel::http::middleware::LimitBody::bytes(105 * 1024 * 1024));
            route
                .post("/projects/{project}/docs/import", page_imports::store_project)
                .middleware(laravel::http::middleware::LimitBody::bytes(105 * 1024 * 1024));
            route.get("/projects/{project}/docs/{page}", pages::project_show);
            route.post(
                "/projects/{project}/confluence/drafts/{imported_doc_draft}/promote",
                pages::promote_confluence_draft,
            );
            route.post(
                "/projects/{project}/confluence/batches/{confluence_import_batch}/promote",
                pages::promote_confluence_batch,
            );

            // M9: Dynamic Table Lens, Calendar, My Tasks, Goals / OKRs & Project Forms
            route.get("/projects/{project}/issues/table-data", issues::table_data);
            route.get("/projects/{project}/table-views", table_views::index);
            route.post("/projects/{project}/table-views", table_views::store);
            route.patch("/projects/{project}/table-views/{table_view}", table_views::update);
            route.delete("/projects/{project}/table-views/{table_view}", table_views::destroy);

            route.get("/projects/{project}/calendar", project_calendar::show);
            route.get("/projects/{project}/timeline", planning::show);
            route.get(
                "/projects/{project}/timeline/journal-snapshot",
                planning::commits::journal_snapshot,
            );
            route.patch("/projects/{project}/scheduling-config", planning::config::update);
            route.post("/projects/{project}/schedule-commits", planning::commits::store);
            route.post(
                "/projects/{project}/schedule-commits/{undo_token}/undo",
                planning::commits::undo,
            );
            route
                .post("/projects/{project}/schedule-imports", planning::imports::store)
                .middleware(Throttle::per_minute(10).bucket("schedule-imports"));
            route
                .post("/projects/{project}/schedule-preview", planning::preview::store)
                .middleware(Throttle::per_minute(90).bucket("schedule-preview"));
            route
                .post("/projects/{project}/schedule-exchange", planning::exchange::store)
                .middleware(Throttle::per_minute(15).bucket("schedule-exchange"));
            route.post("/projects/{project}/baselines", planning::baselines::store);
            route.get("/projects/{project}/capacity", planning::capacity::show);
            route.post("/projects/{project}/capacity/rates", planning::capacity::store);
            route.get("/projects/{project}/plans", planning::plans::index);
            route.post("/projects/{project}/plans", planning::plans::store);
            route.get("/projects/{project}/plans/{portfolio_plan}", planning::plans::show);
            route.patch("/projects/{project}/plans/{portfolio_plan}", planning::plans::update);
            route.delete("/projects/{project}/plans/{portfolio_plan}", planning::plans::destroy);
            route.delete(
                "/projects/{project}/plans/{portfolio_plan}/unavailable-sources",
                planning::plans::unavailable_sources::destroy,
            );
            route.get("/my-tasks", my_tasks::index);

            route.get("/goals", goals::workspace_index);
            route.post("/goals", goals::store);
            route.get("/goals/{goal}", goals::show);
            route.patch("/goals/{goal}", goals::update);
            route.delete("/goals/{goal}", goals::destroy);
            route.post("/goals/{goal}/recalculate", goals::recalculate);
            route.get("/projects/{project}/goals", goals::project_index);
            route.post("/projects/{project}/goals", goals::store_for_project);
            route.post("/goals/{goal}/key-results", goal_key_results::store);
            route.patch("/goals/{goal}/key-results/{key_result}", goal_key_results::update);
            route.delete("/goals/{goal}/key-results/{key_result}", goal_key_results::destroy);
            route.post("/goals/{goal}/links", goal_links::store);
            route.delete("/goals/{goal}/links/{goal_link}", goal_links::destroy);

            route.get("/projects/{project}/forms", project_forms::index);
            route.post("/projects/{project}/forms", project_forms::store);
            route.patch("/projects/{project}/forms/{project_form}", project_forms::update);
            route.delete("/projects/{project}/forms/{project_form}", project_forms::destroy);
            route.get(
                "/projects/{project}/forms/{project_form}/submit",
                project_forms::show_internal,
            );
            route.post(
                "/projects/{project}/forms/{project_form}/submit",
                project_forms::submit_internal,
            );
            route.get(
                "/projects/{project}/forms/{project_form}/export-yaml",
                project_forms::export_yaml,
            );
            route.post("/projects/{project}/forms/import-yaml", project_forms::import_yaml);

            // Project Inbox Triage Queue
            route.get("/projects/{project}/inbox", project_inbox::index);
            route.post("/projects/{project}/inbox", project_inbox::ingest);
            route.post("/projects/{project}/inbox/{issue}/accept", project_inbox::accept);
            route.post("/projects/{project}/inbox/{issue}/merge", project_inbox::merge);
            route.post("/projects/{project}/inbox/{issue}/snooze", project_inbox::snooze);
            route.post("/projects/{project}/inbox/{issue}/decline", project_inbox::decline);
            route.post("/projects/{project}/inbox/unsnooze-due", project_inbox::unsnooze_due);
            route.post("/projects/{project}/inbox/rules", project_inbox::store_rule);
            route.delete(
                "/projects/{project}/inbox/rules/{project_triage_rule}",
                project_inbox::destroy_rule,
            );

            // Manual Trigger Buttons & Issue Runs (Automation)
            route.get(
                "/projects/{project}/automation/buttons",
                automation_rules::manual_buttons,
            );
            route.post(
                "/automation-rules/{automation_rule}/trigger",
                automation_rules::manual_trigger,
            );
            route.get("/issues/{issue}/automation-runs", automation_rules::issue_runs);

            // Native Recurring Tasks
            route.get("/projects/{project}/recurring-tasks", recurring_tasks::index);
            route.post("/projects/{project}/recurring-tasks", recurring_tasks::store);
            route.patch(
                "/projects/{project}/recurring-tasks/{recurring_task_rule}",
                recurring_tasks::update_rule,
            );
            route.delete(
                "/projects/{project}/recurring-tasks/{recurring_task_rule}",
                recurring_tasks::destroy,
            );
            route.post("/projects/{project}/recurring-tasks/tick", recurring_tasks::tick);

            // Isolated Blueprints Staging
            route.get("/blueprints", project_blueprints::index);
            route.post("/blueprints", project_blueprints::store);
            route.patch("/blueprints/{project_blueprint}", project_blueprints::update_blueprint);
            route.delete("/blueprints/{project_blueprint}", project_blueprints::destroy);
            route.post("/blueprints/{project_blueprint}/launch", project_blueprints::launch);

            // Cross-Project Governance Bundles
            route.get("/admin/governance-bundles", governance_bundles::index);
            route.post("/admin/governance-bundles", governance_bundles::store);
            route.patch(
                "/admin/governance-bundles/{governance_bundle}",
                governance_bundles::update_bundle,
            );
            route.delete(
                "/admin/governance-bundles/{governance_bundle}",
                governance_bundles::destroy,
            );
            route.post(
                "/admin/governance-bundles/{governance_bundle}/projects",
                governance_bundles::bind_projects,
            );
            route.delete(
                "/admin/governance-bundles/{governance_bundle}/projects/{project}",
                governance_bundles::unbind_project,
            );
            route.post(
                "/admin/governance-bundles/{governance_bundle}/preview",
                governance_bundles::preview,
            );
            route.post(
                "/admin/governance-bundles/{governance_bundle}/sync",
                governance_bundles::sync_bundle,
            );
            route.post(
                "/admin/governance-bundles/{governance_bundle}/rollback/{governance_bundle_sync_run}",
                governance_bundles::rollback,
            );

            // Product Discovery Hub & Customer Accounts (ARR)
            route.get("/customer-accounts", discovery::list_accounts);
            route.post("/customer-accounts", discovery::store_account);
            route.get("/projects/{project}/discovery", discovery::index);
            route.post("/projects/{project}/discovery", discovery::store_idea);
            route.patch("/projects/{project}/discovery/{discovery_idea}", discovery::update_idea);
            route.post(
                "/projects/{project}/discovery/{discovery_idea}/vote",
                discovery::vote_idea,
            );
            route.post(
                "/projects/{project}/discovery/{discovery_idea}/promote",
                discovery::promote_idea,
            );
            route.post("/projects/{project}/discovery/requests", discovery::store_request);
            route.get("/projects/{project}/discovery/close-loop", discovery::close_loop_log);

            // Project Health Pulse, Shape Up Hill Charts, Async Check-ins & Mission Control
            route.get("/mission-control", health_pulse::mission_control);
            route.get("/projects/{project}/health", health_pulse::index);
            route.post("/projects/{project}/health", health_pulse::store_update);
            route.post("/projects/{project}/hill-chart/scopes", health_pulse::store_hill_scope);
            route.patch(
                "/projects/{project}/hill-chart/scopes/{hill_chart_scope}",
                health_pulse::update_hill_scope,
            );
            route.post(
                "/projects/{project}/hill-chart/snapshots",
                health_pulse::store_hill_snapshot,
            );
            route.post("/projects/{project}/checkins", health_pulse::store_checkin);
            route.post(
                "/projects/{project}/checkins/{async_checkin}/responses",
                health_pulse::store_checkin_response,
            );

            // Public Roadmaps / DeployBoards Admin
            route.get("/projects/{project}/public-boards", public_boards::project_index);
            route.post("/projects/{project}/public-boards", public_boards::store);
            route.patch(
                "/projects/{project}/public-boards/{public_board}",
                public_boards::update_board,
            );
            route.post(
                "/projects/{project}/public-boards/{public_board}/comments/{public_board_interaction}/approve",
                public_boards::approve_comment,
            );
        });
    });

    route.fallback(async || laravel::abort(404));
}
