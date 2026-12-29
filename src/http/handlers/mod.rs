pub mod admin_overview;
pub mod admin_user_suspensions;
pub mod ai_ubiquity;
pub mod api_token_suspensions;
pub mod api_tokens;
pub mod api_v1;
pub mod approval_inbox;
pub mod approval_previews;
pub mod audit_logs;
pub mod auth;
pub mod backlog;
pub mod boards;
pub use compasify_crm::http::handlers::crm;
pub mod enterprise_compliance;
pub mod guest_sandbox;
pub mod itsm_portal;
#[cfg(feature = "agent-runtime")]
pub use compasify_agents::http::handlers::agent_approvals;
pub use compasify_agents::http::handlers::{agent_accounts, agent_runtime_settings, project_memories};
pub use compasify_apps::http::handlers::{extensions as app_extensions, managed_apps, system_apps, wasm_apps};
pub use compasify_automation::http::handlers::{automation_rules, automation_webhooks};
pub use compasify_docs::http::handlers::{
    page_ai, page_analytics, page_approval_reviewers, page_approvals, page_assets, page_change_requests, page_collab,
    page_comments, page_databases, page_exports, page_freshness, page_imports, page_labels, page_macros, page_openapi,
    page_public_links, page_spaces, page_synced_blocks, page_template_content, page_tree, page_versions, page_watchers,
    space_approval_flow, space_git_sync, space_guests, workspace_trash,
};
pub use compasify_integrations::http::handlers::{
    admin_apps, admin_directories, admin_oauth_apps, admin_oidc_providers, admin_org_domains, collaboration_sync,
    dev_integrations, dev_webhooks, enterprise_integrations, enterprise_webhooks, importer, jira_sync, oauth_server,
    project_apps, redmine_sync, sync_wizard, webhooks,
};
pub use compasify_work::http::handlers::{
    approval_reviewers, approvals, board_columns, board_settings, bulk_issues, calendar_sync, checklist_templates,
    comment_reactions, components, cql_autocomplete, custom_fields, cycle_cadences, dashboard_gadgets, dashboards,
    discovery, editor_uploads, field_screens, filter_subscriptions, financials, goal_key_results, goal_links, goals,
    governance_bundles, health_pulse, hierarchy_levels, issue_archives, issue_checklists, issue_clones, issue_commands,
    issue_comments, issue_descriptions, issue_flags, issue_links, issue_moves, issue_navigator, issue_placements,
    issue_security_schemes, issue_templates, issue_transitions, issue_votes, issue_watchers, issue_web_links,
    issue_worklogs, my_tasks, notification_preferences, notification_schemes, notifications, option_bundles, planning,
    pmo_governance, project_access_requests, project_approval_flow, project_archived_issues, project_archives,
    project_blueprints, project_boards, project_calendar, project_custom_filters, project_favorites, project_feedback,
    project_fields, project_forms, project_inbox, project_preferences, project_roles, project_settings, project_shares,
    project_shortcuts, project_teams, project_view_configs, proofing_approvals, public_boards, public_forms,
    recurring_tasks, reports, resource_planner, saved_filters, sprint_completions, sprint_starts, table_views,
    timesheets, workflow_field_rules, workflow_schemes, workflows, your_work,
};
pub mod dev_mailbox;
pub mod groups;
pub mod invitation_accepts;
pub mod invitations;
pub mod issue_attachments;
pub mod issue_designs;
pub mod issue_drafts;
pub mod issue_previews;
pub mod issues;
pub mod mentions;
pub mod onboarding_checklists;
pub mod openapi;
pub mod organization_deletions;
pub mod organization_disablements;
pub mod organization_logos;
pub mod organization_switches;
pub mod organizations;
pub mod page_issue_links;
pub mod pages;
pub mod permission_schemes;
pub mod profile;
pub mod profile_locales;
pub mod project_issue_previews;
pub mod project_templates;
pub mod project_views;
pub mod projects;
pub mod quick_search;
pub mod releases;
pub mod setup;
pub mod sprints;
pub mod system_branding_assets;
pub mod system_settings;
pub mod system_test_mail;
pub mod teams;
pub mod trash;
pub mod welcome;

#[cfg(feature = "agent-runtime")]
pub(crate) mod mcp;
pub mod whiteboard_rooms;
pub mod whiteboards;
