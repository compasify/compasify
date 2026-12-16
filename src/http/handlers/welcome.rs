use laravel::auth::Auth;
use laravel::inertia::{self, props};
use laravel::prelude::*;

use crate::models::{SystemSetting, User};

pub async fn root(auth: Auth<User>) -> laravel::Result<Response> {
    if !User::query().exists().await? {
        return Ok(Redirect::to("/setup").into_response());
    }

    if auth.user().await?.is_some() {
        return Ok(Redirect::to("/your-work").into_response());
    }

    let settings = SystemSetting::current().await?;
    if !settings.show_public_home_page {
        return Ok(Redirect::to("/login").into_response());
    }

    Ok(render_home(&settings).into_response())
}

pub async fn home() -> laravel::Result<Response> {
    if !User::query().exists().await? {
        return Ok(Redirect::to("/setup").into_response());
    }

    let settings = SystemSetting::current().await?;
    Ok(render_home(&settings).into_response())
}

fn render_home(settings: &SystemSetting) -> inertia::Page {
    inertia::render(
        "Home/Index",
        props! {
            "showPublicHomePage" => settings.show_public_home_page,
            "allowSelfServiceOrganizations" => settings.allow_self_service_organizations,
        },
    )
}
