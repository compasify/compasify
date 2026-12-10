use laravel::prelude::*;

use crate::http::handlers::dev_webhooks;

pub fn routes(route: &mut Router) {
    route.post("/webhooks/github/{dev_integration}", dev_webhooks::github);
    route.post("/webhooks/gitlab/{dev_integration}", dev_webhooks::gitlab);
}
