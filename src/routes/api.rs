use laravel::auth::Authenticate;
use laravel::prelude::*;
use serde_json::json;

use crate::http::guards::{ApiTokens, require_oauth_scope};
use crate::http::handlers::api_v1::issue_operations as operations;
use crate::http::handlers::{api_v1, approval_inbox, issue_designs, openapi, project_memories};
use crate::http::middleware::{
    attach_api_provenance, attach_authenticated_provenance, attach_correlation, block_guest_workspace_routes,
    enforce_api_rate_limit, enforce_idempotency, limit_bearer_denials,
};

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
    route.get("/openapi.json", openapi::spec);
    route.get("/docs", openapi::docs);
    route
        .middleware((
            attach_api_provenance,
            crate::http::middleware::api_rate_limit::limit_incoming_webhook,
        ))
        .group(compasify_automation::http::api_routes::webhooks);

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
            compasify_apps::http::api_routes::system_packages(route);
            // Claims and receipts have their own retry semantics. Never replay a
            // cached response after issue visibility or assignment has changed.
            route.middleware(require_oauth_scope("read:issues")).group(|route| {
                compasify_agents::http::api_routes::agent_read_issues(route);
            });
            // Revalidate execution authority and operation receipts inside the transaction.
            // The generic idempotency middleware must not short-circuit these requests.
            #[cfg(feature = "agent-runtime")]
            route.middleware(require_oauth_scope("work:runs")).group(|route| {
                compasify_agents::http::api_routes::agent_work_runs(route);
            });
            route
                .middleware((
                    require_oauth_scope("write:issues"),
                    api_v1::work_leases::authorize_work,
                    enforce_idempotency,
                ))
                .group(|route| {
                    compasify_agents::http::api_routes::work_leases(route);
                });
            route
                .middleware((
                    require_oauth_scope("write:projects"),
                    project_memories::authorize_proposal,
                    enforce_idempotency,
                ))
                .group(compasify_agents::http::api_routes::memory_proposals);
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
                    compasify_work::http::api_routes::read_projects(route);
                    route.get("/projects/{project}/components", operations::components_index);
                    route.get("/projects/{project}/releases", operations::releases_index);
                    route.get("/webhooks", api_v1::workspace::webhooks_index);

                    compasify_docs::http::api_routes::read_projects(route);
                    compasify_apps::http::api_routes::read_projects(route);
                    compasify_agents::http::api_routes::read_projects(route);

                    route.post(
                        "/projects/{project}/schedule/compute",
                        crate::http::handlers::ai_ubiquity::api_schedule_compute,
                    );
                    route.post(
                        "/projects/{project}/schedule/level",
                        crate::http::handlers::ai_ubiquity::api_schedule_level,
                    );
                    route.get(
                        "/projects/{project}/schedule/monte-carlo",
                        crate::http::handlers::ai_ubiquity::api_schedule_monte_carlo,
                    );
                });

                route.middleware(require_oauth_scope("write:projects")).group(|route| {
                    compasify_work::http::api_routes::write_projects(route);
                    route.post("/webhooks", api_v1::workspace::webhooks_store);
                    route.delete("/webhooks/{webhook}", api_v1::workspace::webhooks_destroy);

                    compasify_docs::http::api_routes::write_projects(route);
                    compasify_agents::http::api_routes::write_projects(route);

                    route.middleware(operations::require_json_response).group(|route| {
                        use crate::http::handlers::releases;
                        compasify_work::http::api_routes::write_projects_json(route);
                        route.post("/projects/{project}/releases", releases::store);
                        route.patch("/projects/{project}/releases/{version}", releases::update);
                    });
                    route.delete(
                        "/projects/{project}/components/{component}",
                        operations::components_destroy,
                    );
                    route.delete("/projects/{project}/releases/{version}", operations::releases_destroy);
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
                    route.get("/issues/{key}/designs", issue_designs::api_index);
                    route.get("/issues/{key}/links", api_v1::issues::links_index);
                    route.get("/issues/{key}/dev-links", api_v1::issues::dev_links_index);
                    route.get("/issues/{key}/watchers", api_v1::issues::watchers_index);
                    route.get("/issues/{key}/subtasks", api_v1::issues::subtasks_index);
                    route.get("/issues/{key}/activity", operations::activity);
                    route.get("/issues/{key}/checklists", operations::checklists_index);
                    route.get("/issues/{key}/web-links", operations::web_links_index);
                    route.get("/filters", api_v1::workspace::filters_index);
                    route.get("/dashboards", api_v1::workspace::dashboards_index);
                });

                route.middleware(require_oauth_scope("write:sprints")).group(|route| {
                    use crate::http::handlers::sprints;
                    compasify_work::http::api_routes::write_sprints(route);
                    route.middleware(operations::require_json_response).group(|route| {
                        route.patch("/sprints/{sprint}", sprints::update);
                        route.delete("/sprints/{sprint}", sprints::destroy);
                        compasify_work::http::api_routes::write_sprints_json(route);
                    });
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
                    route.post("/issues/{key}/designs", issue_designs::api_store);
                    route.delete("/issues/{key}/designs/{design}", issue_designs::api_destroy);
                    route.post("/issues/{key}/links", api_v1::issues::links_store);
                    route.delete("/issues/{key}/links/{issue_link}", api_v1::issues::links_destroy);
                    route.post("/issues/{key}/watchers", api_v1::issues::watchers_store);
                    route.delete("/issues/{key}/watchers", api_v1::issues::watchers_destroy);
                    route.post("/issues/{key}/subtasks", api_v1::issues::subtasks_store);
                    route.middleware(operations::require_json_response).group(|route| {
                        route.patch("/issues/{key}/comments/{comment}", operations::comments_update);
                        route.delete("/issues/{key}/comments/{comment}", operations::comments_destroy);
                        route.post("/issues/{key}/comments/{comment}/resolve", operations::comments_resolve);
                        route.delete("/issues/{key}/comments/{comment}/resolve", operations::comments_reopen);
                        route.delete("/issues/{key}/worklogs/{worklog}", operations::worklogs_destroy);
                        route.post("/issues/{key}/checklists", operations::checklists_store);
                        route.patch(
                            "/issues/{key}/checklists/{checklist_item}",
                            operations::checklists_update,
                        );
                        route.delete(
                            "/issues/{key}/checklists/{checklist_item}",
                            operations::checklists_destroy,
                        );
                        route.post(
                            "/issues/{key}/checklists/{checklist_item}/convert",
                            operations::checklists_convert,
                        );
                        route.post("/issues/{key}/clone", operations::clone);
                        route.post("/issues/{key}/move", operations::move_to_project);
                        route.post("/issues/{key}/archive", operations::archive);
                        route.delete("/issues/{key}/archive", operations::unarchive);
                        route.post("/issues/{key}/flag", operations::flag);
                        route.delete("/issues/{key}/flag", operations::unflag);
                        route.post("/issues/{key}/web-links", operations::web_links_store);
                        route.delete(
                            "/issues/{key}/web-links/{issue_web_link}",
                            operations::web_links_destroy,
                        );
                    });
                    compasify_work::http::api_routes::write_issues(route);
                    route.post("/filters", api_v1::workspace::filters_store);
                    route.post("/dashboards", api_v1::workspace::dashboards_store);
                });
            });

            route.middleware(require_oauth_scope("read:docs")).group(|route| {
                route.middleware(block_guest_workspace_routes).group(|route| {
                    // It lists pages and project items together, so a token needs both scopes.
                    route.middleware(require_oauth_scope("read:issues")).group(|route| {
                        route.get("/approvals/inbox", approval_inbox::api_index);
                    });
                    compasify_docs::http::api_routes::read_docs_workspace(route);
                });
                compasify_docs::http::api_routes::read_docs(route);
            });

            route.middleware(require_oauth_scope("write:docs")).group(|route| {
                route.middleware(block_guest_workspace_routes).group(|route| {
                    compasify_docs::http::api_routes::write_docs_workspace(route);
                });
                compasify_docs::http::api_routes::write_docs(route);
                #[cfg(feature = "agent-runtime")]
                compasify_agents::http::api_routes::write_docs(route);
            });

            route.middleware(block_guest_workspace_routes).group(|route| {
                route.middleware(require_oauth_scope("read:goals")).group(|route| {
                    compasify_work::http::api_routes::read_goals(route);
                });

                route.middleware(require_oauth_scope("write:goals")).group(|route| {
                    compasify_work::http::api_routes::write_goals(route);
                });
            });
        });
}
