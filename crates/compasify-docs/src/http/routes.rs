//! Web routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::http::middleware::{LimitBody, PreventRequestForgery, Throttle, Timeout};
use laravel::prelude::*;
use laravel::time::ToSpan;

use crate::http::handlers::{
    designs, page_ai, page_analytics, page_approval_reviewers, page_approvals, page_assets, page_change_requests,
    page_collab, page_comments, page_database_rows, page_databases, page_designs, page_exports, page_freshness,
    page_imports, page_interfaces, page_labels, page_macros, page_openapi, page_public_links, page_spaces,
    page_spreadsheets, page_synced_blocks, page_template_content, page_tree, page_versions, page_watchers, pages,
    space_approval_flow, space_git_sync, space_guests, workspace_trash,
};

/// Shared pages that anyone with the link can open.
pub fn public(route: &mut Router) {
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
    route.get(
        "/public/docs/{token}/design/{page}/{number}",
        page_public_links::show_design,
    );
    route.get(
        "/public/docs/{token}/interface/{page}/file",
        page_public_links::show_interface,
    );
    route.get(
        "/public/docs/{token}/interface/{page}/fonts/{file}",
        page_public_links::show_interface_font,
    );
}

/// Spaces, pages and their tools for signed-in people, guests included.
pub fn authenticated(route: &mut Router) {
    route.get("/docs/projects", page_spaces::index);
    route.get("/docs/projects/{docs_project}", page_spaces::show);
    route.patch("/docs/projects/{docs_project}", page_spaces::update);
    route.get("/docs/projects/{docs_project}/blog", page_spaces::blog_index);
    route.get(
        "/docs/projects/{docs_project}/permissions",
        page_spaces::permissions_index,
    );
    route.put(
        "/docs/projects/{docs_project}/permissions",
        page_spaces::permissions_update,
    );
    route.get(
        "/docs/projects/{docs_project}/publishing-impact",
        page_spaces::publishing_impact,
    );
    route.get("/docs/projects/{docs_project}/approval-flow", space_approval_flow::show);
    route.put(
        "/docs/projects/{docs_project}/approval-flow",
        space_approval_flow::update,
    );
    route.delete(
        "/docs/projects/{docs_project}/approval-flow",
        space_approval_flow::destroy,
    );
    route.get("/docs/projects/{docs_project}/guests", space_guests::index);
    route.post("/docs/projects/{docs_project}/guests", space_guests::store);
    route.delete(
        "/docs/projects/{docs_project}/guests/{space_guest_membership}",
        space_guests::destroy,
    );
    route.get(
        "/docs/projects/{docs_project}/retention",
        page_analytics::show_retention,
    );
    route.put(
        "/docs/projects/{docs_project}/retention",
        page_analytics::update_retention,
    );
    route.post(
        "/docs/comments/{page_comment}/reactions",
        page_comments::toggle_reaction,
    );
    route.get("/docs/macros/excerpt", page_macros::excerpt);
    route.get("/docs/macros/content-by-label", page_macros::content_by_label);
    route.get("/docs/macros/properties-report", page_macros::properties_report);
    route.get("/docs/projects/{docs_project}/databases", page_databases::index);
    route.post("/docs/projects/{docs_project}/databases", page_databases::store);
    route.get("/docs/databases/{page_database}", page_databases::show);
    route.patch("/docs/databases/{page_database}", page_databases::update);
    route.delete("/docs/databases/{page_database}", page_databases::destroy);
    route.post("/docs/databases/{page_database}/views", page_databases::store_view);
    route.post("/docs/databases/{page_database}/rows", page_databases::store_row);
    route.post("/docs/databases/{page_database}/rows/batch", page_database_rows::batch);
    route.patch("/docs/database-views/{page_database_view}", page_databases::update_view);
    route.delete(
        "/docs/database-views/{page_database_view}",
        page_databases::destroy_view,
    );
    route.patch("/docs/database-rows/{page_database_row}", page_databases::update_row);
    route.delete("/docs/database-rows/{page_database_row}", page_databases::destroy_row);
    route.post(
        "/docs/database-rows/{page_database_row}/expand",
        page_databases::expand_row,
    );
    route.get("/docs/synced-blocks/{sync_group_id}", page_synced_blocks::show);
    route.patch("/docs/synced-blocks/{sync_group_id}", page_synced_blocks::update);
    route.get("/docs/projects/{docs_project}/git-sync", space_git_sync::show);
    route.put("/docs/projects/{docs_project}/git-sync", space_git_sync::upsert);
    route.delete("/docs/projects/{docs_project}/git-sync", space_git_sync::destroy);
    route.post("/docs/projects/{docs_project}/git-sync/pull", space_git_sync::pull);
    route.post("/docs/projects/{docs_project}/git-sync/push", space_git_sync::push);
    route.get("/docs/projects/{docs_project}/git-sync/runs", space_git_sync::runs);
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
        .post("/docs/{page}/ai/summarize-diff", page_ai::summarize_diff)
        .middleware((Throttle::per_minute(30).bucket("ai-docs"), Timeout::after(90.seconds())));
    route
        .post("/docs/{page}/ai/context-pack", page_ai::context_pack)
        .middleware((Throttle::per_minute(30).bucket("ai-docs"), Timeout::after(90.seconds())));
    route.post("/docs/{page}/template-content", page_template_content::store);
    route.get("/docs/{page}/freshness", page_freshness::show);
    route.post("/docs/{page}/freshness", page_freshness::store);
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
    route.get("/docs/{page}/spreadsheet", page_spreadsheets::show);
    route
        .patch("/docs/{page}/spreadsheet", page_spreadsheets::update)
        .middleware(LimitBody::bytes(20 * 1024 * 1024));
    route.get("/design/brand", page_designs::brand);
    route.put("/design/brand", page_designs::update_brand);
    route
        .post("/design/brand/files", page_designs::store_brand_file)
        .middleware(LimitBody::bytes(25 * 1024 * 1024));
    route.get("/design/brand/files/{file}", page_designs::show_brand_file);
    route.delete("/design/brand/files/{file}", page_designs::destroy_brand_file);
    route.get("/design/icons", page_designs::icons);
    route
        .get("/design/photos", page_designs::photos)
        .middleware(Throttle::per_minute(40).bucket("design-photos"));
    route.get("/docs/{page}/design", page_designs::show);
    route
        .post("/docs/{page}/design", page_designs::update)
        .middleware(LimitBody::bytes(20 * 1024 * 1024));
    route.get("/docs/{page}/design/preview", page_designs::preview);
    route
        .get("/docs/{page}/design/export", page_designs::export)
        .middleware(Timeout::after(180.seconds()));
    route
        .post("/docs/{page}/design/import", page_designs::import)
        .middleware((LimitBody::bytes(100 * 1024 * 1024), Timeout::after(180.seconds())));
    route.post("/docs/{page}/design/images", page_designs::add_image);
    route
        .post("/docs/{page}/design/assist", page_designs::assist)
        .middleware((
            Throttle::per_minute(10).bucket("ai-design"),
            Timeout::after(400.seconds()),
        ));
    route.get("/docs/{page}/design/versions", page_designs::versions);
    route.post("/docs/{page}/design/versions", page_designs::keep_version);
    route.get("/docs/{page}/design/versions/{version}", page_designs::show_version);
    route.post(
        "/docs/{page}/design/versions/{version}/restore",
        page_designs::restore_version,
    );
    route.get("/docs/{page}/interface", page_interfaces::show);
    route
        .post("/docs/{page}/interface", page_interfaces::update)
        .middleware((LimitBody::bytes(520 * 1024 * 1024), Timeout::after(300.seconds())));
    route.post("/docs/{page}/interface/room", page_interfaces::join_room);
    route
        .get("/docs/{page}/interface/room/messages", page_interfaces::read_room)
        .middleware(Timeout::after(300.seconds()));
    route
        .post("/docs/{page}/interface/room/messages", page_interfaces::send_to_room)
        .middleware((LimitBody::bytes(256 * 1024 * 1024), Timeout::after(300.seconds())));
    route.get("/docs/{page}/interface/thumbnail", page_interfaces::thumbnail);
    route.get("/docs/{page}/interface/versions", page_interfaces::versions);
    route
        .get("/docs/{page}/interface/versions/{version}/file", page_interfaces::file)
        .middleware(Timeout::after(300.seconds()));
    route.patch(
        "/docs/{page}/interface/versions/{version}",
        page_interfaces::name_version,
    );
    route.post(
        "/docs/{page}/interface/versions/{version}/restore",
        page_interfaces::restore_version,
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
    route.get("/docs/{page}/approvals", page_approvals::index);
    route.post("/docs/{page}/approvals", page_approvals::store);
    route.post("/docs/{page}/approvals/decide", page_approvals::decide);
    route.delete("/docs/{page}/approvals", page_approvals::destroy);
    route.patch("/docs/{page}/approvals/approvers", page_approvals::update);
    route.post("/docs/{page}/approvals/hand-over", page_approvals::hand_over);
    route.get("/docs/{page}/approvals/reviewers", page_approval_reviewers::index);
    route.post("/docs/{page}/verify", page_approvals::verify);
    route.delete("/docs/{page}/verify", page_approvals::unverify);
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
}

/// AI settings of the whole system. Mount inside the group that blocks guests.
pub fn system_settings(route: &mut Router) {
    route.get("/admin/settings/ai", page_ai::system_show);
    route.patch("/admin/settings/ai", page_ai::system_update);
    route.post("/admin/settings/ai/test", page_ai::system_test);
    route.post("/admin/settings/ai/models", page_ai::system_models);
}

/// AI settings of one organization. Mount inside the group that blocks guests.
pub fn organization_settings(route: &mut Router) {
    route.get("/organizations/settings/ai", page_ai::org_show);
    route.patch("/organizations/settings/ai", page_ai::org_update);
    route.post("/organizations/settings/ai/test", page_ai::org_test);
    route.post("/organizations/settings/ai/models", page_ai::org_models);
}

/// Imports, trash, bulk actions, labels and analytics across projects. Mount inside the group that blocks guests.
pub fn workspace(route: &mut Router) {
    route
        .post("/docs/import/preview", page_imports::preview_workspace)
        .middleware(LimitBody::bytes(105 * 1024 * 1024));
    route
        .post("/docs/import", page_imports::store_workspace)
        .middleware(LimitBody::bytes(105 * 1024 * 1024));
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
    route.get("/docs/projects/{docs_project}/analytics", page_analytics::space_index);
}

/// Page imports into a project. Mount inside the group that blocks guests.
pub fn project_imports(route: &mut Router) {
    route
        .post("/projects/{project}/docs/import/preview", page_imports::preview_project)
        .middleware(LimitBody::bytes(105 * 1024 * 1024));
    route
        .post("/projects/{project}/docs/import", page_imports::store_project)
        .middleware(LimitBody::bytes(105 * 1024 * 1024));
}

/// Reading, writing and organizing pages, guests included.
pub fn pages(route: &mut Router) {
    route.get("/designs", designs::index);
    route.post("/designs", page_designs::store);
    route.get("/designs/{page}", pages::show);
    route.get("/docs", pages::workspace_index);
    route.post("/docs", pages::store_workspace);
    route.get("/docs/page-search", pages::search_pages);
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
}

/// Page templates, home and archive. Mount inside the group that blocks guests.
pub fn workspace_pages(route: &mut Router) {
    route.get("/docs/templates", pages::templates_index);
    route.delete("/docs/templates/{page_template}", pages::destroy_template);
}

/// Pages of a project. Mount inside the group that blocks guests.
pub fn project_pages(route: &mut Router) {
    route.get("/projects/{project}/designs", designs::project_index);
    route.get("/projects/{project}/designs/{page}", pages::project_show);
    route.get("/projects/{project}/docs", pages::project_index);
    route.post("/projects/{project}/docs", pages::store_project);
    route.get("/projects/{project}/docs/{page}", pages::project_show);
}

/// Incoming pushes from the Git repositories that docs sync with.
pub fn webhooks(route: &mut Router) {
    route.post("/webhooks/docs-git/{space_git_sync_config}", space_git_sync::webhook);
    route.post(
        "/webhooks/docs-git-sync/{space_git_sync_config}",
        space_git_sync::webhook,
    );
}
