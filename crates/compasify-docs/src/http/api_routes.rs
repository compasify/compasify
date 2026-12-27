//! API routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::http::middleware::{LimitBody, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{api_v1, designs, page_ai, page_designs, space_approval_flow};

/// Needs the `read:projects` scope.
pub fn read_projects(route: &mut Router) {
    route.get("/projects/{project}/docs", api_v1::docs::project_index);
}

/// Needs the `write:projects` scope.
pub fn write_projects(route: &mut Router) {
    route
        .post(
            "/projects/{project}/docs/import/preview",
            api_v1::docs::import_preview_project,
        )
        .middleware(LimitBody::bytes(105 * 1024 * 1024));
    route
        .post("/projects/{project}/docs/import", api_v1::docs::import_project)
        .middleware(LimitBody::bytes(105 * 1024 * 1024));
}

/// Needs the `read:docs` scope. Closed to guests.
pub fn read_docs_workspace(route: &mut Router) {
    route.get("/pages", api_v1::docs::workspace_index);
    route.get("/docs/labels", api_v1::docs::labels_index);
    route.get("/docs/templates", api_v1::docs::templates_index);
    route.get("/docs/templates/{page_template}", api_v1::docs_parity::templates_show);
    route.get("/docs/import/{page_import_batch}", api_v1::docs::import_show);
    route.get("/projects/{project}/docs/tree", api_v1::docs_parity::project_tree);
}

/// Needs the `read:docs` scope.
pub fn read_docs(route: &mut Router) {
    route.get("/docs/pages", api_v1::docs::workspace_index);
    route.get("/docs/search", api_v1::docs::search);
    route.post("/docs/ai/ask", page_ai::ask);
    route.post("/docs/ai/deflect", page_ai::kb_deflection);
    route.get("/docs/projects", api_v1::docs::spaces_index);
    route.get("/docs/projects/{docs_project}", api_v1::docs::spaces_show);
    route.get("/docs/projects/{docs_project}/tree", api_v1::docs_parity::space_tree);
    route.get("/docs/projects/{docs_project}/approval-flow", space_approval_flow::show);
    route.get("/docs/{page}", api_v1::docs::show);
    route.get("/docs/{page}/export", api_v1::docs::export);
    route.get("/docs/{page}/approvals", api_v1::docs::approvals_index);
    route.get("/docs/{page}/public-links", api_v1::docs::public_links_index);
    route.get("/docs/{page}/versions", api_v1::docs::versions_index);
    route.get("/docs/{page}/versions/diff", api_v1::docs::versions_diff);
    route.get("/docs/{page}/versions/{page_version}", api_v1::docs::versions_show);
    route.get("/docs/{page}/comments", api_v1::docs::comments_index);
    route.get("/docs/{page}/links", api_v1::docs::links_index);
    route.get("/docs/{page}/watchers", api_v1::docs::watchers_index);
    route.get("/docs/{page}/shares", api_v1::docs_parity::shares_index);
    route.get("/docs/{page}/labels", api_v1::docs_parity::labels_index);
    route.get("/docs/{page}/assets", api_v1::docs_parity::assets_index);
    route.get("/docs/{page}/assets/{page_asset}", api_v1::docs_parity::assets_show);
    route.get(
        "/docs/{page}/change-requests",
        api_v1::docs_parity::change_requests_index,
    );
    route.get(
        "/docs/{page}/change-requests/{page_change_request}",
        api_v1::docs_parity::change_requests_show,
    );
    route.get("/designs", designs::api_index);
    route.get("/design/guide", page_designs::guide);
    route.get("/design/icons", page_designs::icons);
    route
        .get("/design/photos", page_designs::photos)
        .middleware(Throttle::per_minute(40).bucket("design-photos"));
    route.get("/design/brand", page_designs::brand);
    route.get("/docs/{page}/design", page_designs::show);
    route.get("/docs/{page}/design/check", page_designs::problems);
    route.get("/docs/{page}/design/preview", page_designs::preview);
    route.get("/docs/{page}/design/export", page_designs::export);
    route.get("/docs/{page}/design/versions", page_designs::versions);
    route.post("/docs/{page}/ai/summarize", page_ai::summarize);
    route.post("/docs/{page}/ai/summarize-diff", page_ai::summarize_diff);
}

/// Needs the `write:docs` scope. Closed to guests.
pub fn write_docs_workspace(route: &mut Router) {
    route.post("/pages", api_v1::docs::workspace_store);
    route.post("/projects/{project}/docs", api_v1::docs::project_store);
    route.post("/docs/templates", api_v1::docs_parity::templates_store);
    route.delete(
        "/docs/templates/{page_template}",
        api_v1::docs_parity::templates_destroy,
    );
    route
        .post("/docs/import/preview", api_v1::docs::import_preview_workspace)
        .middleware(LimitBody::bytes(105 * 1024 * 1024));
    route
        .post("/docs/import", api_v1::docs::import_workspace)
        .middleware(LimitBody::bytes(105 * 1024 * 1024));
}

/// Needs the `write:docs` scope.
pub fn write_docs(route: &mut Router) {
    route.post("/docs/pages", api_v1::docs::workspace_store);
    route
        .post("/design", page_designs::store)
        .middleware(LimitBody::bytes(20 * 1024 * 1024));
    route
        .post("/docs/{page}/design", page_designs::update)
        .middleware(LimitBody::bytes(20 * 1024 * 1024));
    route
        .post("/docs/{page}/design/images", page_designs::add_image)
        .middleware(LimitBody::bytes(28 * 1024 * 1024));
    route.post("/docs/{page}/design/versions", page_designs::keep_version);
    route.post(
        "/docs/{page}/design/versions/{version}/restore",
        page_designs::restore_version,
    );
    route.patch("/docs/projects/{docs_project}", api_v1::docs::spaces_update);
    route.put(
        "/docs/projects/{docs_project}/approval-flow",
        space_approval_flow::update,
    );
    route.delete(
        "/docs/projects/{docs_project}/approval-flow",
        space_approval_flow::destroy,
    );
    route.patch("/docs/{page}", api_v1::docs::update_page);
    route.post("/docs/{page}/ai/context-pack", page_ai::context_pack);
    route.delete("/docs/{page}", api_v1::docs::destroy);
    route.post("/docs/{page}/duplicate", api_v1::docs::duplicate);
    route.post("/docs/{page}/move", api_v1::docs_parity::move_page);
    route.post("/docs/{page}/lock", api_v1::docs_parity::lock);
    route.post("/docs/{page}/unlock", api_v1::docs_parity::unlock);
    route.delete("/docs/{page}/lock", api_v1::docs_parity::unlock);
    route.post("/docs/{page}/archive", api_v1::docs_parity::archive);
    route.post("/docs/{page}/restore", api_v1::docs_parity::restore);
    route.delete("/docs/{page}/archive", api_v1::docs_parity::restore);
    route.post("/docs/{page}/shares", api_v1::docs_parity::shares_store);
    route.patch("/docs/{page}/access", api_v1::docs_parity::update_access);
    route.delete("/docs/{page}/shares/{page_share}", api_v1::docs_parity::shares_destroy);
    route.post("/docs/{page}/labels", api_v1::docs_parity::labels_store);
    route.delete("/docs/{page}/labels/{page_label}", api_v1::docs_parity::labels_destroy);
    route.post("/docs/{page}/assets", api_v1::docs_parity::assets_store);
    route.delete("/docs/{page}/assets/{page_asset}", api_v1::docs_parity::assets_destroy);
    route.post("/docs/{page}/save-as-template", api_v1::docs_parity::save_as_template);
    route.post(
        "/docs/{page}/change-requests",
        api_v1::docs_parity::change_requests_store,
    );
    route.post(
        "/docs/{page}/change-requests/{page_change_request}/approve",
        api_v1::docs_parity::change_requests_approve,
    );
    route.post(
        "/docs/{page}/change-requests/{page_change_request}/merge",
        api_v1::docs_parity::change_requests_merge,
    );
    route.post(
        "/docs/{page}/change-requests/{page_change_request}/close",
        api_v1::docs_parity::change_requests_close,
    );
    route.post("/docs/{page}/watchers", api_v1::docs::watchers_store);
    route.delete("/docs/{page}/watchers", api_v1::docs::watchers_destroy);
    route.post("/docs/{page}/versions", api_v1::docs::versions_store);
    route.post(
        "/docs/{page}/versions/{page_version}/restore",
        api_v1::docs::versions_restore,
    );
    route.post("/docs/{page}/comments", api_v1::docs::comments_store);
    route.patch("/docs/{page}/comments/{page_comment}", api_v1::docs::comments_update);
    route.delete("/docs/{page}/comments/{page_comment}", api_v1::docs::comments_destroy);
    route.post("/docs/{page}/convert-to-issue", api_v1::docs::convert_to_issue);
    route.post("/docs/{page}/approvals", api_v1::docs::approvals_store);
    route.post("/docs/{page}/approvals/decide", api_v1::docs::approvals_decide);
    route.delete("/docs/{page}/approvals", api_v1::docs::approvals_destroy);
    route.patch("/docs/{page}/approvals/approvers", api_v1::docs::approvals_update);
    route.post("/docs/{page}/approvals/hand-over", api_v1::docs::approvals_hand_over);
    route.post("/docs/{page}/verify", api_v1::docs::verify);
    route.delete("/docs/{page}/verify", api_v1::docs::unverify);
    route.post("/docs/{page}/public-links", api_v1::docs::public_links_store);
    route.delete(
        "/docs/{page}/public-links/{page_public_link}",
        api_v1::docs::public_links_destroy,
    );
}
