use laravel::auth::Auth;
use laravel::cookie::Cookie;
use laravel::model::update;
use laravel::prelude::*;

use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct UpdateLocaleInput {
    #[validate(required, one_of(["en", "vi"]))]
    pub locale: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateThemeInput {
    #[validate(required, one_of(["light", "dark", "system"]))]
    pub theme: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct UpdateDensityInput {
    #[validate(required, one_of(["comfortable", "compact"]))]
    pub density: String,
}

pub async fn update_locale(auth: Auth<User>, Valid(input): Valid<UpdateLocaleInput>) -> laravel::Result<Redirect> {
    if let Some(mut user) = auth.user().await? {
        update!(user { locale: &input.locale }).await?;
    }

    let cookie = Cookie::new("locale", &input.locale).http_only(false).forever();

    Ok(Redirect::back().with_cookie(cookie))
}

pub async fn update_theme(auth: Auth<User>, Valid(input): Valid<UpdateThemeInput>) -> laravel::Result<Redirect> {
    if let Some(mut user) = auth.user().await? {
        update!(user { theme: &input.theme }).await?;
    }

    let cookie = Cookie::new("theme", &input.theme).http_only(false).forever();

    Ok(Redirect::back().with_cookie(cookie))
}

pub async fn update_density(auth: Auth<User>, Valid(input): Valid<UpdateDensityInput>) -> laravel::Result<Redirect> {
    if let Some(mut user) = auth.user().await? {
        update!(user {
            ui_density: &input.density
        })
        .await?;
    }

    let cookie = Cookie::new("density", &input.density).http_only(false).forever();

    Ok(Redirect::back().with_cookie(cookie))
}
