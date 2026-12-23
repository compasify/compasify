mod api_provenance;
pub(crate) mod api_rate_limit;
pub mod ensure_active_user;
mod handle_inertia_requests;
mod idempotency;
mod input_normalization;
pub mod maintenance_mode;
mod optional_modules;

use laravel::http::{Next, middleware};
use laravel::prelude::*;

pub use api_provenance::{attach_api_provenance, attach_authenticated_provenance, attach_correlation};
pub use api_rate_limit::{enforce_api_rate_limit, limit_bearer_denials};
pub use compasify_docs::http::middleware::block_guest_workspace_routes;
pub use handle_inertia_requests::HandleInertiaRequests;
pub use idempotency::enforce_idempotency;
pub use input_normalization::normalize_input;
pub use optional_modules::hide_disabled_modules;

#[middleware]
pub async fn example_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}
