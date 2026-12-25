//! API routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

#[cfg(feature = "agent-runtime")]
use laravel::http::middleware::LimitBody;
use laravel::prelude::*;

use crate::http::handlers::{api_v1, project_memories};

/// Needs the `read:issues` scope. Claims have their own retry rules, so mount without idempotency.
pub fn agent_read_issues(route: &mut Router) {
    route.get("/agent-events/subscriptions", api_v1::agent_events::subscriptions);
    route.post("/agent-events/subscriptions", api_v1::agent_events::subscribe);
    route.get("/agent-events/ready", api_v1::agent_events::index);
    route.get("/agent-events/stream", api_v1::agent_events::stream);
    route.post("/agent-events/claim", api_v1::agent_events::claim);
    route.post("/agent-events/settle", api_v1::agent_events::settle);
    route.get("/agent-events/webhook", api_v1::agent_events::webhook_show);
    route.put("/agent-events/webhook", api_v1::agent_events::webhook_upsert);
    route.delete("/agent-events/webhook", api_v1::agent_events::webhook_destroy);
    route.post("/agent-events/webhook/test", api_v1::agent_events::webhook_test);
}

/// Needs the `work:runs` scope. Claims have their own retry rules, so mount without idempotency.
#[cfg(feature = "agent-runtime")]
pub fn agent_work_runs(route: &mut Router) {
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
}

/// Claims of issues by agents. Mount behind `authorize_work`.
pub fn work_leases(route: &mut Router) {
    route.post("/issues/{key}/lease", api_v1::work_leases::store);
    route.patch("/issues/{key}/lease", api_v1::work_leases::update);
}

/// Needs the `read:projects` scope.
pub fn read_projects(route: &mut Router) {
    route.get("/projects/{project}/memories", project_memories::published);
    route.get("/projects/{project}/context", project_memories::context);
}

/// Needs the `write:projects` scope.
pub fn write_projects(route: &mut Router) {
    route.patch(
        "/projects/{project}/memories/{project_memory}",
        project_memories::update_entry,
    );
    route.delete(
        "/projects/{project}/memories/{project_memory}",
        project_memories::destroy_entry,
    );
    route.post(
        "/projects/{project}/memories/{project_memory}/approval",
        project_memories::approve_entry,
    );
}

/// Needs the `write:docs` scope.
#[cfg(feature = "agent-runtime")]
pub fn write_docs(route: &mut Router) {
    route.post("/docs/{page}/sections", api_v1::agent_docs::update_section);
}

/// Memory entries proposed by agents. Mount behind `authorize_proposal`.
pub fn memory_proposals(route: &mut Router) {
    route.post("/projects/{project}/memories", project_memories::store);
}
