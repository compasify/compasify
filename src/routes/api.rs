use laravel::auth::Authenticate;
use laravel::http::middleware::LimitBody;
use laravel::prelude::*;
use serde_json::json;

use crate::http::guards::{ApiTokens, require_oauth_scope};
use crate::http::handlers::{api_v1, automation_webhooks, openapi, project_memories};
use crate::http::middleware::{
    attach_api_provenance, attach_authenticated_provenance, attach_correlation, block_guest_workspace_routes,
    enforce_api_rate_limit, enforce_idempotency, limit_bearer_denials,
};

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
    route.get("/openapi.json", openapi::spec);
    route.get("/docs", openapi::docs);
    route
        .post("/automation/webhooks/{token}", automation_webhooks::trigger)
        .middleware((
            attach_api_provenance,
            crate::http::middleware::api_rate_limit::limit_incoming_webhook,
        ));

    route
        .middleware((
            attach_correlation,
            limit_bearer_denials,
            Authenticate::via::<ApiTokens>(),
            enforce_api_rate_limit,
            attach_authenticated_provenance,
        ))
        .group(|route| {
            // Package uploads have their own digest receipts. Never replay an
            // old authorization decision or cache a development upload.
            {
                use crate::http::handlers::system_apps;
                route
                    .post("/system/apps/dev/forget", system_apps::forget)
                    .middleware(laravel::http::middleware::LimitBody::bytes(1024));
                let max = integration_sdk::app_package::MAX_BYTES.div_ceil(3) * 4 + 1024;
                route
                    .post("/system/apps/dev", system_apps::development)
                    .middleware(laravel::http::middleware::LimitBody::bytes(max));
                route
                    .post("/system/apps/publish", system_apps::publish)
                    .middleware(laravel::http::middleware::LimitBody::bytes(max));
            }
            // Claims and receipts have their own retry semantics. Never replay a
            // cached response after issue visibility or assignment has changed.
            route.middleware(require_oauth_scope("read:issues")).group(|route| {
                route.get("/agent-events/subscriptions", api_v1::agent_events::subscriptions);
                route.post("/agent-events/subscriptions", api_v1::agent_events::subscribe);
                route.get("/agent-events/ready", api_v1::agent_events::index);
                route.post("/agent-events/claim", api_v1::agent_events::claim);
                route.post("/agent-events/settle", api_v1::agent_events::settle);
            });
            // Revalidate execution authority and operation receipts inside the transaction.
            // The generic idempotency middleware must not short-circuit these requests.
            #[cfg(feature = "agent-runtime")]
            route.middleware(require_oauth_scope("work:runs")).group(|route| {
                route
                    .post("/agent-runs", api_v1::agent_runs::store)
                    .middleware(LimitBody::bytes(4 * 1024));
                route.get("/agent-runs/continuations", api_v1::agent_runs::continuations);
                route
                    .post(
                        "/agent-runs/{run_id}/continuation",
                        api_v1::agent_runs::claim_continuation,
                    )
                    .middleware(LimitBody::bytes(4 * 1024));
                route.get("/agent-runs/{run_id}", api_v1::agent_runs::show);
                route.get("/agent-runs/{run_id}/docs/{doc_id}", api_v1::agent_runs::read_doc);
                route.get(
                    "/agent-runs/{run_id}/memories/{memory_id}",
                    api_v1::agent_runs::read_memory,
                );
                route
                    .post("/agent-runs/{run_id}/commands", api_v1::agent_runs::command)
                    .middleware(LimitBody::bytes(64 * 1024));
            });
            route
                .middleware((
                    require_oauth_scope("write:issues"),
                    api_v1::work_leases::authorize_work,
                    enforce_idempotency,
                ))
                .group(|route| {
                    route.post("/issues/{key}/lease", api_v1::work_leases::store);
                    route.patch("/issues/{key}/lease", api_v1::work_leases::update);
                });
            route
                .post("/projects/{project}/memories", project_memories::store)
                .middleware((
                    require_oauth_scope("write:projects"),
                    project_memories::authorize_proposal,
                    enforce_idempotency,
                ));
        });

    route
        .middleware((
            attach_correlation,
            limit_bearer_denials,
            Authenticate::via::<ApiTokens>(),
            enforce_api_rate_limit,
            attach_authenticated_provenance,
            enforce_idempotency,
        ))
        .group(|route| {
            route.middleware(require_oauth_scope("read:user")).group(|route| {
                route.get("/me", api_v1::workspace::me);
                route.get("/users", api_v1::workspace::users_index);
            });

            route.middleware(block_guest_workspace_routes).group(|route| {
                route.middleware(require_oauth_scope("read:projects")).group(|route| {
                    route.get("/projects", api_v1::projects::index);
                    route.get("/projects/{project}", api_v1::projects::show);
                    route.get("/projects/{project}/sprints", api_v1::agile::sprints_index);
                    route.get("/boards/{board}", api_v1::agile::boards_show);
                    route.get("/webhooks", api_v1::workspace::webhooks_index);

                    route.get("/projects/{project}/docs", api_v1::docs::project_index);
                    route.get("/projects/{project}/memories", project_memories::published);
                    route.get("/projects/{project}/context", project_memories::context);
                    route.get("/projects/{project}/forms", api_v1::forms::index);
                    route.get("/projects/{project}/calendar", api_v1::forms::calendar_show);

                    route.get("/projects/{project}/timeline", api_v1::planning::timeline_show);
                    route.get("/projects/{project}/plans", api_v1::planning::plans_index);
                    route.get(
                        "/projects/{project}/plans/{portfolio_plan}",
                        api_v1::planning::plans_show,
                    );
                    route.get("/projects/{project}/baselines", api_v1::planning::baselines_index);
                    route.get("/projects/{project}/capacity", api_v1::planning::capacity_show);
                    route.post(
                        "/projects/{project}/schedule/what-if",
                        api_v1::planning::schedule_what_if,
                    );
                    route.post(
                        "/projects/{project}/schedule/explain-date",
                        api_v1::planning::schedule_explain_date,
                    );
                    route.post(
                        "/projects/{project}/schedule/preview",
                        api_v1::planning::schedule_preview,
                    );
                    route.get("/projects/{project}/schedule/evm", api_v1::planning::schedule_evm_show);
                    route.post("/projects/{project}/schedule/evm", api_v1::planning::schedule_evm);
                });

                route.middleware(require_oauth_scope("write:projects")).group(|route| {
                    route.post("/projects", api_v1::projects::store);
                    route.patch("/projects/{project}", api_v1::projects::update);
                    route.delete("/projects/{project}", api_v1::projects::destroy);
                    route.post("/projects/{project}/sprints", api_v1::agile::sprints_store);
                    route.post("/webhooks", api_v1::workspace::webhooks_store);
                    route.delete("/webhooks/{webhook}", api_v1::workspace::webhooks_destroy);

                    route.post("/projects/{project}/docs", api_v1::docs::project_store);
                    route
                        .post(
                            "/projects/{project}/docs/import/preview",
                            api_v1::docs::import_preview_project,
                        )
                        .middleware(LimitBody::bytes(105 * 1024 * 1024));
                    route
                        .post("/projects/{project}/docs/import", api_v1::docs::import_project)
                        .middleware(LimitBody::bytes(105 * 1024 * 1024));
                    route.post("/projects/{project}/forms", api_v1::forms::store);
                    route.patch("/projects/{project}/forms/{project_form}", api_v1::forms::update_form);
                    route.delete("/projects/{project}/forms/{project_form}", api_v1::forms::destroy);

                    route.post("/projects/{project}/plans", api_v1::planning::plans_store);
                    route.patch(
                        "/projects/{project}/plans/{portfolio_plan}",
                        api_v1::planning::plans_update,
                    );
                    route.delete(
                        "/projects/{project}/plans/{portfolio_plan}",
                        api_v1::planning::plans_destroy,
                    );
                    route.post("/projects/{project}/baselines", api_v1::planning::baselines_store);
                    route.post(
                        "/projects/{project}/capacity/rates",
                        api_v1::planning::capacity_rates_store,
                    );
                });

                route.middleware(require_oauth_scope("read:issues")).group(|route| {
                    route.get("/issues/search", api_v1::issues::search);
                    route.get("/issues/work-queue", api_v1::issues::work_queue);
                    route.get("/issues/{key}", api_v1::issues::show);
                    route.get("/issues/{key}/transitions", api_v1::issues::transitions_index);
                    route.get("/issues/{key}/comments", api_v1::issues::comments_index);
                    route.get("/issues/{key}/worklogs", api_v1::issues::worklogs_index);
                    route.get("/issues/{key}/attachments", api_v1::issues::attachments_index);
                    route.get(
                        "/issues/{key}/attachments/{attachment}",
                        api_v1::issues::attachments_show,
                    );
                    route.get("/issues/{key}/links", api_v1::issues::links_index);
                    route.get("/issues/{key}/watchers", api_v1::issues::watchers_index);
                    route.get("/issues/{key}/subtasks", api_v1::issues::subtasks_index);
                    route.get("/filters", api_v1::workspace::filters_index);
                    route.get("/dashboards", api_v1::workspace::dashboards_index);
                });

                route.middleware(require_oauth_scope("write:issues")).group(|route| {
                    route.post("/issues", api_v1::issues::store);
                    route.patch("/issues/{key}", api_v1::issues::update_handler);
                    route.delete("/issues/{key}", api_v1::issues::destroy);
                    route.post("/issues/{key}/transitions", api_v1::issues::transitions);
                    route.post("/issues/{key}/comments", api_v1::issues::comments_store);
                    route.post("/issues/{key}/worklogs", api_v1::issues::worklogs_store);
                    route.post("/issues/{key}/attachments", api_v1::issues::attachments_store);
                    route.delete(
                        "/issues/{key}/attachments/{attachment}",
                        api_v1::issues::attachments_destroy,
                    );
                    route.post("/issues/{key}/links", api_v1::issues::links_store);
                    route.delete("/issues/{key}/links/{issue_link}", api_v1::issues::links_destroy);
                    route.post("/issues/{key}/watchers", api_v1::issues::watchers_store);
                    route.delete("/issues/{key}/watchers", api_v1::issues::watchers_destroy);
                    route.post("/issues/{key}/subtasks", api_v1::issues::subtasks_store);
                    route.post("/projects/{project}/forms/{project_form}/submit", api_v1::forms::submit);
                    route.post("/filters", api_v1::workspace::filters_store);
                    route.post("/dashboards", api_v1::workspace::dashboards_store);
                });
            });

            route.middleware(require_oauth_scope("read:docs")).group(|route| {
                route.middleware(block_guest_workspace_routes).group(|route| {
                    route.get("/pages", api_v1::docs::workspace_index);
                    route.get("/docs/labels", api_v1::docs::labels_index);
                    route.get("/docs/templates", api_v1::docs::templates_index);
                    route.get("/docs/import/{page_import_batch}", api_v1::docs::import_show);
                });
                route.get("/docs/pages", api_v1::docs::workspace_index);
                route.get("/docs/search", api_v1::docs::search);
                route.get("/docs/spaces", api_v1::docs::spaces_index);
                route.get("/docs/spaces/{space}", api_v1::docs::spaces_show);
            });

            route.middleware(require_oauth_scope("write:docs")).group(|route| {
                route.middleware(block_guest_workspace_routes).group(|route| {
                    route.post("/pages", api_v1::docs::workspace_store);
                    route
                        .post("/docs/import/preview", api_v1::docs::import_preview_workspace)
                        .middleware(LimitBody::bytes(105 * 1024 * 1024));
                    route
                        .post("/docs/import", api_v1::docs::import_workspace)
                        .middleware(LimitBody::bytes(105 * 1024 * 1024));
                });
                route.post("/docs/pages", api_v1::docs::workspace_store);
                route.post("/docs/spaces", api_v1::docs::spaces_store);
                route.patch("/docs/spaces/{space}", api_v1::docs::spaces_update);
                route.delete("/docs/spaces/{space}", api_v1::docs::spaces_destroy);
            });

            route.middleware(require_oauth_scope("read:docs")).group(|route| {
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
            });

            route.middleware(require_oauth_scope("write:docs")).group(|route| {
                route.patch("/docs/{page}", api_v1::docs::update_page);
                route.delete("/docs/{page}", api_v1::docs::destroy);
                route.post("/docs/{page}/duplicate", api_v1::docs::duplicate);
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
                route.post("/docs/{page}/verify", api_v1::docs::verify);
                route.delete("/docs/{page}/verify", api_v1::docs::unverify);
                route.post("/docs/{page}/public-links", api_v1::docs::public_links_store);
                route.delete(
                    "/docs/{page}/public-links/{page_public_link}",
                    api_v1::docs::public_links_destroy,
                );
            });

            route.middleware(block_guest_workspace_routes).group(|route| {
                route.middleware(require_oauth_scope("read:goals")).group(|route| {
                    route.get("/goals", api_v1::goals::index);
                    route.get("/goals/{goal}", api_v1::goals::show);
                    route.get("/goals/{goal}/key-results", api_v1::goals::key_results_index);
                });

                route.middleware(require_oauth_scope("write:goals")).group(|route| {
                    route.post("/goals", api_v1::goals::store);
                    route.patch("/goals/{goal}", api_v1::goals::update_goal);
                    route.delete("/goals/{goal}", api_v1::goals::destroy);
                    route.post("/goals/{goal}/recalculate", api_v1::goals::recalculate);
                    route.post("/goals/{goal}/key-results", api_v1::goals::key_results_store);
                    route.patch(
                        "/goals/{goal}/key-results/{key_result}",
                        api_v1::goals::key_results_update,
                    );
                    route.delete(
                        "/goals/{goal}/key-results/{key_result}",
                        api_v1::goals::key_results_destroy,
                    );
                });
            });
        });
}
