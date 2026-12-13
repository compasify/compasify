use laravel::auth::Authenticate;
use laravel::http::middleware::LimitBody;
use laravel::prelude::*;

use crate::http::guards::{ApiTokens, require_oauth_scope};
use crate::http::handlers::mcp;
use crate::http::middleware::{
    attach_authenticated_provenance, attach_correlation, enforce_api_rate_limit, limit_bearer_denials,
};

pub fn routes(route: &mut Router) {
    route.get("/mcp", mcp::no_stream);
    route.post("/mcp", mcp::handle).middleware((
        (
            LimitBody::bytes(mcp::MAX_MESSAGE_BYTES),
            mcp::prepare,
            attach_correlation,
            limit_bearer_denials,
        ),
        (
            Authenticate::via::<ApiTokens>(),
            enforce_api_rate_limit,
            attach_authenticated_provenance,
            require_oauth_scope("work:runs"),
        ),
    ));
}
