use laravel::auth::Auth;
use laravel::http::{Next, Request, Response, middleware};
use laravel::inertia::{self, props};
use laravel::prelude::*;

use crate::models::{SystemSetting, User};

fn is_allowed_during_maintenance(path: &str) -> bool {
    path == "/up"
        || path == "/login"
        || path.starts_with("/login/")
        || path == "/logout"
        || path.starts_with("/auth/")
        || path == "/two-factor-challenge"
        || path == "/forgot-password"
        || path == "/reset-password"
        || path.starts_with("/reset-password/")
        || path == "/setup"
        || path.starts_with("/setup/")
        || path.starts_with("/system/branding/")
        || path == "/profile/locale"
        || path == "/profile/theme"
        || path == "/profile/density"
}

#[middleware]
pub async fn enforce_maintenance_mode(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if is_allowed_during_maintenance(request.path()) {
        return Ok(next.run(request).await);
    }

    let settings = match SystemSetting::find(1).await? {
        Some(s) if s.maintenance_mode => s,
        _ => return Ok(next.run(request).await),
    };

    if let Some(user) = auth.user().await?
        && user.is_super_admin
    {
        return Ok(next.run(request).await);
    }

    let message = settings
        .maintenance_message
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "message": message.unwrap_or_else(|| "System is currently under maintenance. Please try again later.".to_owned()),
                "maintenance_mode": true,
            })),
        )
            .into_response());
    }

    let page = inertia::render(
        "Maintenance",
        props! {
            "maintenanceMessage" => message,
        },
    )
    .with_status(StatusCode::SERVICE_UNAVAILABLE);

    Ok(page.into_response())
}
