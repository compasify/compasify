//! API routes owned by this crate. Registering them here compiles their handlers with the crate,
//! in parallel with the others, instead of all together in the application crate.

use laravel::prelude::*;

use crate::http::handlers::automation_webhooks;

/// Calls that start an automation rule. The token in the address is the only credential.
pub fn webhooks(route: &mut Router) {
    route.post("/automation/webhooks/{token}", automation_webhooks::trigger);
}
