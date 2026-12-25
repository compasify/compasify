//! Web routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::http::middleware::{LimitBody, Throttle};
use laravel::prelude::*;

use crate::http::handlers::{extensions, managed_apps, system_apps, wasm_apps};

/// Calls from app panels of signed-in people.
pub fn panels(route: &mut Router) {
    route.post("/apps/http-probe/invoke", wasm_apps::probe).middleware((
        LimitBody::bytes(1024),
        Throttle::per_minute(10).bucket("app-http-probe"),
    ));
    route
        .post("/apps/test-cases/session", wasm_apps::open)
        .middleware((LimitBody::bytes(1024), Throttle::per_minute(30).bucket("app-frame")));
    route
        .post("/apps/test-cases/invoke", wasm_apps::invoke)
        .middleware((LimitBody::bytes(8192), Throttle::per_minute(60).bucket("app-call")));
    route
        .post("/apps/test-cases/retention", wasm_apps::retention)
        .middleware((LimitBody::bytes(1024), Throttle::per_minute(10).bucket("app-retention")));
}

/// App administration, companion apps and app tools. Mount inside the group that blocks guests.
pub fn workspace(route: &mut Router) {
    route.get("/admin/system-apps", managed_apps::system);
    route.post("/admin/system-apps", managed_apps::publish);
    route
        .post("/admin/system-apps/packages", system_apps::review)
        .middleware(LimitBody::bytes(
            integration_sdk::app_package::MAX_BYTES.div_ceil(3) * 4 + 1024,
        ));
    route
        .post("/admin/development-apps", managed_apps::development)
        .middleware(LimitBody::bytes(1024));
    route
        .post("/admin/development-apps/preview", managed_apps::preview)
        .middleware((LimitBody::bytes(1024), Throttle::per_minute(20).bucket("dev-preview")));
    route.get("/admin/managed-apps", managed_apps::index);
    route.post("/admin/managed-apps", managed_apps::change);

    route.get("/admin/companion-apps", extensions::list_companions);
    route.post("/admin/companion-apps", extensions::register_companion);
    route.patch(
        "/admin/companion-apps/{app_id}/status",
        extensions::transition_companion,
    );
    route.delete("/admin/companion-apps/{app_id}", extensions::destroy_companion);
    route.get("/admin/managed-apps/policy", extensions::get_org_policy);
    route.put("/admin/managed-apps/policy", extensions::update_org_policy);
    route.get("/admin/managed-apps/observability", extensions::observability);

    route
        .post("/projects/{project}/apps/tools/invoke", extensions::invoke_project_tool)
        .middleware(Throttle::per_minute(60).bucket("app-tool-invoke"));
}
