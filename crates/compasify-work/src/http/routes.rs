//! Web routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::http::middleware::{PreventRequestForgery, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{
    approval_reviewers, approvals, board_columns, board_settings, bulk_issues, calendar_sync, checklist_templates,
    comment_reactions, components, cql_autocomplete, custom_fields, cycle_cadences, dashboard_gadgets, dashboards,
    discovery, editor_uploads, field_screens, filter_subscriptions, financials, goal_key_results, goal_links, goals,
    governance_bundles, health_pulse, hierarchy_levels, issue_archives, issue_checklists, issue_clones, issue_commands,
    issue_comments, issue_descriptions, issue_flags, issue_links, issue_moves, issue_navigator, issue_placements,
    issue_security_schemes, issue_templates, issue_transitions, issue_votes, issue_watchers, issue_web_links,
    issue_worklogs, my_tasks, notification_preferences, notification_schemes, notifications, option_bundles, planning,
    pmo_governance, project_access_requests, project_approval_flow, project_archived_issues, project_archives,
    project_blueprints, project_boards, project_calendar, project_custom_filters, project_favorites, project_feedback,
    project_fields, project_forms, project_inbox, project_members, project_preferences, project_roles,
    project_settings, project_shares, project_shortcuts, project_teams, project_view_configs, proofing_approvals,
    public_boards, public_forms, recurring_tasks, reports, resource_planner, saved_filters, sprint_completions,
    sprint_starts, table_views, timesheets, workflow_field_rules, workflow_schemes, workflows, your_work,
};

/// Calendar feeds, intake forms and public boards that need no sign-in.
pub fn public(route: &mut Router) {
    // Public revocable iCalendar (.ics) feeds (token-authenticated)
    route.get("/feeds/ical/{token}", calendar_sync::serve_ical);

    // Unauthenticated public intake forms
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
}

/// Notifications of the signed-in person, guests included.
pub fn notifications(route: &mut Router) {
    route.get("/notifications", notifications::index);
    route.get("/notifications/inbox", notifications::inbox);
    route.get("/notifications/preferences", notification_preferences::show);
    route.patch("/notifications/preferences", notification_preferences::update);
    route.post("/notifications/read-all", notifications::read_all);
    route.post("/notifications/{notification}/read", notifications::mark_read);
    route.post("/notifications/{notification}/unread", notifications::mark_unread);
}

/// The "Your work" page. Mount inside the group that blocks guests.
pub fn your_work(route: &mut Router) {
    route.get("/your-work", your_work::index);
}

/// Project setup and everything done on a single issue. Mount inside the group that blocks guests.
pub fn projects_and_issues(route: &mut Router) {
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
    route.post("/projects/{project}/members", project_members::store);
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
    route.get("/projects/{project}/preferences", project_preferences::show);
    route.patch("/projects/{project}/preferences", project_preferences::update);
    route.patch("/projects/{project}/views", project_view_configs::update);
    route.get("/projects/{project}/teams", project_teams::index);
    route.post("/projects/{project}/teams", project_teams::store);
    route.delete("/projects/{project}/teams/{team}", project_teams::destroy);
    route.post("/projects/{project}/favorite", project_favorites::store);
    route.delete("/projects/{project}/favorite", project_favorites::destroy);
    route.get("/projects/{project}/share", project_shares::show);
    route.patch("/projects/{project}/share/access", project_shares::update_access);
    route.post("/projects/{project}/feedback", project_feedback::store);
    route.get("/projects/{project}/archived", project_archived_issues::index);
    route.post("/issues/{issue}/archive", issue_archives::store);
    route.delete("/issues/{issue}/archive", issue_archives::destroy);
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
    route.patch("/issues/{issue}/description", issue_descriptions::update);
    route.post("/issues/{issue}/move", issue_moves::store);
    route.post("/issues/{issue}/clone", issue_clones::store);
    route.get("/issues/{issue}/workflow", workflows::issue_workflow);
    route.post(
        "/issues/{issue}/workflow/statuses",
        workflows::attach_status_to_issue_workflow,
    );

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
}

/// Workflows, boards, sprints, components and reports. Mount inside the group that blocks guests.
pub fn workflows_and_boards(route: &mut Router) {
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
    route.get("/projects/{project}/boards", project_boards::index);
    route.post("/projects/{project}/boards", project_boards::store);
    route.patch("/projects/{project}/boards/{board}", project_boards::update_board);
    route.delete("/projects/{project}/boards/{board}", project_boards::destroy);
    route.get("/boards", project_boards::org_index);
    route.post("/boards", project_boards::org_store);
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
    route.post("/sprints/{sprint}/start", sprint_starts::store);
    route.post("/sprints/{sprint}/complete", sprint_completions::store);
    // Complete sprint summary
    route.get("/sprints/{sprint}/completion-summary", sprint_completions::summary);
    route.get("/issues/{issue}/transitions", issue_transitions::index);
    route.post("/issues/{issue}/transitions", issue_transitions::store);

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
}

/// Issue search, time, resources, finance, approvals and governance. Mount inside the group that blocks guests.
pub fn search_and_governance(route: &mut Router) {
    route.get("/issues", issue_navigator::index);
    route.get("/issues/export", issue_navigator::export);
    route.get("/cql/autocomplete", cql_autocomplete::index);
    route.post("/issues/bulk", bulk_issues::store);
    route.get("/issues/bulk/jobs/{bulk_operation_job}", bulk_issues::show_job);
    route.post("/issues/{issue}/commands", issue_commands::store);
    route.post("/issues/{issue}/comments/{comment}/resolve", issue_comments::resolve);
    route.delete("/issues/{issue}/comments/{comment}/resolve", issue_comments::reopen);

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
}

/// Calendar, timeline, goals, forms, intake, blueprints and discovery. Mount inside the group that blocks guests.
pub fn planning_and_goals(route: &mut Router) {
    route.get("/projects/{project}/table-views", table_views::index);
    route.post("/projects/{project}/table-views", table_views::store);
    route.patch("/projects/{project}/table-views/{table_view}", table_views::update);
    route.delete("/projects/{project}/table-views/{table_view}", table_views::destroy);

    route.get("/projects/{project}/calendar", project_calendar::show);
    route.get("/projects/{project}/timeline", planning::show);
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
}

/// Scheduling, baselines, capacity and portfolio plans. Mount inside the group that blocks guests.
pub fn scheduling(route: &mut Router) {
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
}
