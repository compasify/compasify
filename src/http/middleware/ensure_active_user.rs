use laravel::auth::Auth;
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;

use crate::models::User;

#[middleware]
pub async fn ensure_active_user(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(user) = auth.user().await?
        && user.suspended_at.is_some()
    {
        auth.logout().await?;
        if let Ok(session) = request.session() {
            session.flush();
        }

        if request.wants_json() {
            return Ok((
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "message": "This account has been suspended." })),
            )
                .into_response());
        }

        return Ok(Redirect::to("/login").into_response());
    }

    Ok(next.run(request).await)
}
