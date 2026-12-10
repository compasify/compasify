use laravel::prelude::*;

use crate::http::handlers::oauth_server;

pub fn routes(route: &mut Router) {
    route.post("/oauth/token", oauth_server::token);
}
