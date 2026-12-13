use laravel::auth::Auth;
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;

use crate::http::handlers::auth::sessions;
use crate::models::User;
use crate::services::two_factor;

fn is_two_factor_setup_allowed_path(path: &str) -> bool {
    path == "/profile"
        || path.starts_with("/profile/")
        || path == "/logout"
        || path == "/verify-email"
        || path.starts_with("/verify-email/")
        || path == "/two-factor-challenge"
        || path == "/up"
}

#[middleware]
pub async fn ensure_active_user(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(user) = auth.user().await? {
        if user.suspended_at.is_some() || user.is_agent() {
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

        if let Ok(session) = request.session() {
            let sid = session.id();
            if sessions::is_session_revoked(&sid).await? {
                auth.logout().await?;
                session.flush();

                if request.wants_json() {
                    return Ok((
                        StatusCode::UNAUTHORIZED,
                        Json(serde_json::json!({ "message": "This session has been revoked." })),
                    )
                        .into_response());
                }

                return Ok(Redirect::to("/login")
                    .with("status", "Your session was revoked. Please sign in again.")
                    .into_response());
            }

            let ip = request.ip().to_string();
            let ua = request.header("user-agent").map(str::to_owned);
            let _ = sessions::record_session(user.id, &sid, Some(&ip), ua.as_deref()).await;
        }

        if !is_two_factor_setup_allowed_path(request.path())
            && two_factor::user_requires_two_factor_setup(&user).await?
        {
            if request.wants_json() {
                return Ok((
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({
                        "message": "Two-factor authentication is required by your organization.",
                        "requires_two_factor_setup": true,
                        "setup_url": "/profile",
                    })),
                )
                    .into_response());
            }

            return Ok(Redirect::to("/profile")
                .with(
                    "status",
                    "Your organization requires two-factor authentication. Please enable 2FA to continue.",
                )
                .into_response());
        }
    }

    Ok(next.run(request).await)
}
