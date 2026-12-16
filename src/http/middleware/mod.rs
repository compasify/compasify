mod api_provenance;
pub(crate) mod api_rate_limit;
pub mod ensure_active_user;
#[path = "block_guest_workspace_routes.rs"]
mod guest_workspace_routes;
mod handle_inertia_requests;
mod idempotency;

use laravel::http::{Next, middleware};
use laravel::prelude::*;

pub use api_provenance::{attach_api_provenance, attach_authenticated_provenance, attach_correlation};
pub use api_rate_limit::{enforce_api_rate_limit, limit_bearer_denials};
pub use guest_workspace_routes::block_guest_workspace_routes;
pub use handle_inertia_requests::HandleInertiaRequests;
pub use idempotency::enforce_idempotency;

#[middleware]
pub async fn example_middleware(request: Request, next: Next) -> Response {
    next.run(request).await
}
