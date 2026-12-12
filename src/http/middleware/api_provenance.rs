use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::support::provenance::{self, ActorType};

#[middleware]
pub async fn attach_api_provenance(request: Request, next: Next) -> Response {
    let actor_type = request
        .header("x-actor-type")
        .and_then(ActorType::parse)
        .unwrap_or(ActorType::Human);

    let correlation_id = request
        .header("x-correlation-id")
        .and_then(provenance::sanitize_correlation_id)
        .unwrap_or_else(provenance::generate_correlation_id);

    provenance::set(actor_type, correlation_id.clone(), None);

    let response = next.run(request).await;
    response
        .with_header("x-correlation-id", correlation_id)
        .with_header("x-actor-type", actor_type.as_str())
}
