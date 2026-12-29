use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::{PreventRequestForgery, Throttle, Timeout};
use laravel::prelude::*;
use laravel::time::ToSpan;

use crate::http::handlers::{
    admin_overview, admin_user_suspensions, ai_ubiquity, api_token_suspensions, api_tokens, approval_inbox,
    approval_previews, audit_logs, auth, backlog, boards, enterprise_compliance, groups, guest_sandbox,
    invitation_accepts, invitations, issue_attachments, issue_designs, issue_drafts, issue_previews, issues,
    itsm_portal, mentions, onboarding_checklists, organization_deletions, organization_disablements,
    organization_logos, organization_switches, organizations, page_issue_links, pages, permission_schemes, profile,
    profile_locales, project_templates, project_views, projects, quick_search, releases, setup, sprints,
    system_branding_assets, system_settings, system_test_mail, teams, trash, welcome, whiteboard_rooms, whiteboards,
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

    compasify_work::http::routes::public(route);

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

    compasify_docs::http::routes::public(route);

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
        compasify_apps::http::routes::panels(route);

        route.get("/verify-email", auth::verification::notice);
        route
            .post("/verify-email", auth::verification::resend)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", auth::verification::verify)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));

        route.middleware(block_guest_workspace_routes).group(|route| {
            compasify_work::http::routes::your_work(route);
            route.get("/admin/system/overview", admin_overview::system_index);
            route.get("/admin/overview", admin_overview::org_index);
            route.get("/admin/system-settings", system_settings::show);
            compasify_apps::http::routes::workspace(route);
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
            compasify_docs::http::routes::system_settings(route);

            route.post("/setup/organization", setup::store_organization);
            route.post("/setup/project", setup::store_project);
            route.post("/setup/invite", setup::store_invite);

            route.patch("/onboarding/checklist", onboarding_checklists::update);
        });

        route.get("/profile", profile::show);
        route.patch("/profile", profile::update);
        compasify_agents::http::routes::profile_settings(route);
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
        // Outside the guest group: an owner whose only other organization has them as a guest still
        // needs these to get a disabled organization back.
        route.get("/organizations/disabled", organization_disablements::index);
        route.post(
            "/organizations/{organization}/disablement",
            organization_disablements::store,
        );
        route.delete(
            "/organizations/{organization}/disablement",
            organization_disablements::destroy,
        );
        route.post("/organizations/{organization}/deletion", organization_deletions::store);
        route.middleware(block_guest_workspace_routes).group(|route| {
            route.get("/organizations/settings", organizations::settings);
            route.patch("/organizations/settings", organizations::update);
            compasify_docs::http::routes::organization_settings(route);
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

            compasify_work::http::routes::projects_and_issues(route);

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
            compasify_agents::http::routes::workspace(route);
            #[cfg(feature = "agent-runtime")]
            compasify_agents::http::routes::runner_settings(route);

            route.post("/projects/{project}/templates", project_templates::store);

            // M5.1-B: Project header, actions, views config & deletion
            route.delete("/projects/{project}", projects::destroy);
            compasify_automation::http::routes::project_settings(route);

            // M5.1-C: Project views & issue archiving
            route.get("/projects/{project}/summary", project_views::summary);
            route.get("/projects/{project}/attachments", project_views::attachments);
            route.get("/projects/{project}/development", project_views::development);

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

            route.get("/mentions/search", mentions::index);

            route.get("/issues/{issue}/designs", issue_designs::index);
            route.post("/issues/{issue}/designs", issue_designs::store);
            route.delete("/issues/{issue}/designs/{page}", issue_designs::destroy);

            route.post("/issues/{issue}/attachments", issue_attachments::store);
            route.get("/attachments/{attachment}", issue_attachments::show);
            route.delete("/attachments/{attachment}", issue_attachments::destroy);
        });

        compasify_work::http::routes::notifications(route);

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
            compasify_work::http::routes::workflows_and_boards(route);

            route.get("/projects/{project}/backlog", backlog::index);
            route.get("/projects/{project}/board", boards::show);
            route.get("/projects/{project}/boards/{board}", boards::show_for_board);
            route.get("/boards/{board}", boards::show_cross_project);

            route.post("/projects/{project}/sprints", sprints::store);
            route.patch("/sprints/{sprint}", sprints::update);
            route.delete("/sprints/{sprint}", sprints::destroy);

            route.patch("/issues/{issue}/rank", backlog::rank);

            route.get("/projects/{project}/releases", releases::index);
            route.get("/projects/{project}/releases/shared", releases::list_shared);
            route.post("/projects/{project}/releases", releases::store);
            route.get("/projects/{project}/releases/{version}", releases::show);
            route.patch("/projects/{project}/releases/{version}", releases::update);
            route.delete("/projects/{project}/releases/{version}", releases::destroy);
        });

        route.get("/search/quick", quick_search::index);

        // M3: Issue Navigator, CQL, Saved Filters, Bulk Ops, Dashboards, Custom Fields, Screens & Security
        route.middleware(block_guest_workspace_routes).group(|route| {
            compasify_work::http::routes::search_and_governance(route);

            route.get("/projects/tree", projects::tree);

            route.get("/approvals/inbox", approval_inbox::index);
            route.get("/approvals/inbox/count", approval_inbox::count);

            compasify_crm::http::routes::workspace(route);
            compasify_chat::http::routes::workspace(route);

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

            // Workspace Semantic AI, AI Studio Guardrails, Agent Fleet v2 & PWA Offline Sync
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
            route.post("/offline/sync", ai_ubiquity::replay_offline_sync);

            route.put("/profile/availability", profile::update_availability);

            compasify_automation::http::routes::workspace(route);
            compasify_automation::http::routes::rule_previews(route);

            compasify_integrations::http::routes::workspace(route);

            route.post("/admin/users/{user}/suspend", admin_user_suspensions::store);
            route.delete("/admin/users/{user}/suspend", admin_user_suspensions::destroy);

            route.get("/admin/audit-log", audit_logs::index);

            route.post(
                "/sprints/{sprint}/confluence/retro-page",
                sprints::create_confluence_retro_page,
            );
            route.post(
                "/projects/{project}/releases/{version}/confluence/release-notes",
                releases::publish_confluence_release_notes,
            );
        });

        compasify_docs::http::routes::pages(route);
        compasify_docs::http::routes::authenticated(route);
        route.get("/docs/macros/cql-issues", page_issue_links::cql_issues);
        route.get("/docs/macros/saved-filters", page_issue_links::saved_filters);
        route.middleware(block_guest_workspace_routes).group(|route| {
            compasify_docs::http::routes::workspace_pages(route);
            route.get("/docs/issue-search", page_issue_links::search_issues);
            compasify_docs::http::routes::workspace(route);
        });
        route
            .post("/docs/{page}/ai/issue-drafts", issue_drafts::from_page)
            .middleware((
                Throttle::per_minute(10).bucket("ai-issue-draft"),
                Timeout::after(90.seconds()),
            ));
        route.post("/docs/{page}/convert-to-issue", page_issue_links::convert_to_issue);
        route.get("/docs/{page}/whiteboard", whiteboards::show);
        route.patch("/docs/{page}/whiteboard", whiteboards::update);
        route.post("/docs/{page}/whiteboard/sticky-to-issue", whiteboards::sticky_to_issue);
        route.get("/whiteboard-rooms/{whiteboard_room}", whiteboard_rooms::show);
        route.post(
            "/whiteboard-rooms/{whiteboard_room}/comments",
            whiteboard_rooms::store_comment,
        );
        route.patch(
            "/whiteboard-rooms/{whiteboard_room}/comments/{whiteboard_comment}",
            whiteboard_rooms::update_comment,
        );
        route.delete(
            "/whiteboard-rooms/{whiteboard_room}/comments/{whiteboard_comment}",
            whiteboard_rooms::destroy_comment,
        );
        route.put(
            "/whiteboard-rooms/{whiteboard_room}/timer",
            whiteboard_rooms::update_timer,
        );
        route.put(
            "/whiteboard-rooms/{whiteboard_room}/private",
            whiteboard_rooms::update_private,
        );
        route.post(
            "/whiteboard-rooms/{whiteboard_room}/votings",
            whiteboard_rooms::store_voting,
        );
        route.put(
            "/whiteboard-rooms/{whiteboard_room}/votings/{whiteboard_voting}/votes",
            whiteboard_rooms::vote,
        );
        route.post(
            "/whiteboard-rooms/{whiteboard_room}/votings/{whiteboard_voting}/end",
            whiteboard_rooms::end_voting,
        );
        route.get(
            "/whiteboard-rooms/{whiteboard_room}/versions",
            whiteboard_rooms::versions,
        );
        route.get(
            "/whiteboard-rooms/{whiteboard_room}/versions/{whiteboard_version}",
            whiteboard_rooms::version,
        );
        route.post(
            "/whiteboard-rooms/{whiteboard_room}/versions/{whiteboard_version}/restore",
            whiteboard_rooms::restore_version,
        );
        route.post("/approvals/preview", approval_previews::store);
        route.get("/docs/{page}/preview", page_issue_links::page_preview);

        route.middleware(block_guest_workspace_routes).group(|route| {
            compasify_docs::http::routes::project_pages(route);
            route.post(
                "/projects/{project}/confluence/drafts/{imported_doc_draft}/promote",
                pages::promote_confluence_draft,
            );
            route.post(
                "/projects/{project}/confluence/batches/{confluence_import_batch}/promote",
                pages::promote_confluence_batch,
            );
            #[cfg(feature = "agent-runtime")]
            compasify_agents::http::routes::agent_runs(route);
            compasify_docs::http::routes::project_imports(route);

            // M9: Dynamic Table Lens, Calendar, My Tasks, Goals / OKRs & Project Forms
            route.get("/projects/{project}/issues/table-data", issues::table_data);
            compasify_work::http::routes::planning_and_goals(route);

            compasify_work::http::routes::scheduling(route);

            compasify_automation::http::routes::manual_triggers(route);
        });
    });

    route.fallback(async || laravel::abort(404));
}
