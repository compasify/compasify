use laravel::auth::Auth;
use laravel::prelude::*;

use crate::models::User;

pub async fn root(auth: Auth<User>) -> laravel::Result<Redirect> {
    let has_users = User::query().exists().await?;
    if !has_users {
        return Ok(Redirect::to("/setup"));
    }

    if auth.user().await?.is_some() {
        return Ok(Redirect::to("/your-work"));
    }

    Ok(Redirect::to("/login"))
}
