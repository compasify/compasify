//! API routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::prelude::*;

use crate::http::handlers::{
    api_v1, components, hierarchy_levels, planning, project_boards, sprint_completions, sprint_starts,
};

/// Needs the `read:projects` scope.
pub fn read_projects(route: &mut Router) {
    route.get("/projects", api_v1::projects::index);
    route.get("/projects/{project}", api_v1::projects::show);
    route.get("/projects/{project}/sprints", api_v1::agile::sprints_index);
    route.get("/boards/{board}", api_v1::agile::boards_show);
    route.get("/projects/{project}/workflows", api_v1::projects::workflows_index);
    route.get("/projects/{project}/apps/tools", api_v1::projects::app_tools_index);
    route.get("/projects/{project}/forms", api_v1::forms::index);
    route.get("/projects/{project}/calendar", api_v1::forms::calendar_show);

    route.get("/projects/{project}/timeline", api_v1::planning::timeline_show);
    route.get(
        "/projects/{project}/timeline/journal-snapshot",
        planning::commits::journal_snapshot,
    );
    route.get("/projects/{project}/boards", project_boards::index);
    route.get("/boards", project_boards::org_index);
    route.get("/organizations/hierarchy-levels", hierarchy_levels::index);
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
}

/// Needs the `write:projects` scope.
pub fn write_projects(route: &mut Router) {
    route.post("/projects", api_v1::projects::store);
    route.patch("/projects/{project}", api_v1::projects::update);
    route.delete("/projects/{project}", api_v1::projects::destroy);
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
    route.patch("/projects/{project}/scheduling-config", planning::config::update);
    route.post("/projects/{project}/schedule-commits", planning::commits::store);
    route.post(
        "/projects/{project}/schedule-commits/{undo_token}/undo",
        planning::commits::undo,
    );
    route.post("/projects/{project}/schedule-imports", planning::imports::store);
    route.post("/projects/{project}/boards", project_boards::store);
    route.patch("/projects/{project}/boards/{board}", project_boards::update_board);
    route.delete("/projects/{project}/boards/{board}", project_boards::destroy);
    route.post("/boards", project_boards::org_store);
    route.post("/boards/{board}/cards/{issue}/axis-move", project_boards::axis_move);
    route.post("/organizations/hierarchy-levels", hierarchy_levels::store);
    route.post(
        "/projects/{project}/capacity/rates",
        api_v1::planning::capacity_rates_store,
    );
}

/// Needs the `write:projects` scope. Mount behind the middleware that turns redirects into JSON.
pub fn write_projects_json(route: &mut Router) {
    route.post("/projects/{project}/components", components::store);
    route.patch("/projects/{project}/components/{component}", components::update);
}

/// Needs the `write:sprints` scope.
pub fn write_sprints(route: &mut Router) {
    route.post("/projects/{project}/sprints", api_v1::agile::sprints_store);
}

/// Needs the `write:sprints` scope. Mount behind the middleware that turns redirects into JSON.
pub fn write_sprints_json(route: &mut Router) {
    route.post("/sprints/{sprint}/start", sprint_starts::store);
    route.post("/sprints/{sprint}/complete", sprint_completions::store);
}

/// Needs the `write:issues` scope.
pub fn write_issues(route: &mut Router) {
    route.post("/projects/{project}/forms/{project_form}/submit", api_v1::forms::submit);
}

/// Needs the `read:goals` scope.
pub fn read_goals(route: &mut Router) {
    route.get("/goals", api_v1::goals::index);
    route.get("/goals/{goal}", api_v1::goals::show);
    route.get("/goals/{goal}/key-results", api_v1::goals::key_results_index);
}

/// Needs the `write:goals` scope.
pub fn write_goals(route: &mut Router) {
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
}
