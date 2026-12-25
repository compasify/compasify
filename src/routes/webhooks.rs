use laravel::prelude::*;

/// Calls from other services. They carry no session, so CSRF protection does not apply.
pub fn routes(route: &mut Router) {
    compasify_enterprise::http::routes::webhooks(route);
    compasify_docs::http::routes::webhooks(route);
    compasify_enterprise::http::routes::oauth_token(route);
}
