use laravel::prelude::*;

/// Calls from other services. They carry no session, so CSRF protection does not apply.
pub fn routes(route: &mut Router) {
    compasify_integrations::http::routes::webhooks(route);
    compasify_docs::http::routes::webhooks(route);
    compasify_integrations::http::routes::oauth_token(route);
}
