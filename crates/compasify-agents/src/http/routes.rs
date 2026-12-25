//! Web routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

#[cfg(feature = "agent-runtime")]
use laravel::http::middleware::LimitBody;
use laravel::prelude::*;

#[cfg(feature = "agent-runtime")]
use crate::http::handlers::agent_approvals;
use crate::http::handlers::{agent_accounts, agent_runtime_settings, project_memories};

/// Agent settings in a person's own profile.
pub fn profile_settings(route: &mut Router) {
    route.patch("/profile/agent-runtime", agent_runtime_settings::update_user);
}

/// Agent accounts, agent settings and project memory. Mount inside the group that blocks guests.
pub fn workspace(route: &mut Router) {
    route.patch(
        "/projects/{project}/settings/agent-runtime",
        agent_runtime_settings::update_project,
    );
    route.get("/projects/{project}/memory", project_memories::index);
    route.get(
        "/projects/{project}/memory/issues/{issue}",
        project_memories::show_source_issue,
    );
    route.post("/projects/{project}/memory", project_memories::store_decision);
    route.get(
        "/projects/{project}/memory/sprints/{sprint}",
        project_memories::assistant::sprint_summary,
    );
    route.get("/projects/{project}/agents", agent_accounts::index);
    route.post("/projects/{project}/agents", agent_accounts::store);
    route.delete("/projects/{project}/agents/{agent_account}", agent_accounts::destroy);
    route.patch("/projects/{project}/memory", project_memories::update);
}

/// Agent runner of a project. Mount inside the group that blocks guests.
#[cfg(feature = "agent-runtime")]
pub fn runner_settings(route: &mut Router) {
    route
        .patch(
            "/projects/{project}/settings/agent-runtime/runner",
            agent_runtime_settings::update_runner,
        )
        .middleware(LimitBody::bytes(8192));
}

/// Agent runs, approvals and their controls. Mount inside the group that blocks guests.
#[cfg(feature = "agent-runtime")]
pub fn agent_runs(route: &mut Router) {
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
