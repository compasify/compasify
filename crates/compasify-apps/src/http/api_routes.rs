//! API routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::http::middleware::LimitBody;
use laravel::prelude::*;

use crate::http::handlers::{extensions, system_apps};

/// Uploads of system app packages. They keep their own receipts, so mount without idempotency.
pub fn system_packages(route: &mut Router) {
    let max = integration_sdk::app_package::MAX_BYTES.div_ceil(3) * 4 + 1024;
    route
        .post("/system/apps/dev/forget", system_apps::forget)
        .middleware(LimitBody::bytes(1024));
    route
        .post("/system/apps/dev", system_apps::development)
        .middleware(LimitBody::bytes(max));
    route
        .post("/system/apps/publish", system_apps::publish)
        .middleware(LimitBody::bytes(max));
}

/// Needs the `read:projects` scope.
pub fn read_projects(route: &mut Router) {
    route.post("/projects/{project}/apps/tools/invoke", extensions::invoke_project_tool);
}
