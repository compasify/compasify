use laravel::auth::Auth;
use laravel::db::{self, col};
use laravel::hash::Password;
use laravel::prelude::*;

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct LogoutOtherDevicesInput {
    #[validate(required, current_password)]
    pub password: Password,
}

pub async fn destroy(user: Authenticated<User>, Params(session_id): Params<String>) -> laravel::Result<Redirect> {
    let uid = user.id as i64;

    db::table("sessions")
        .filter(col("id").eq(session_id) & col("user_id").eq(uid))
        .delete()
        .await?;

    Ok(Redirect::back().with("status", "Session revoked."))
}

pub async fn logout_other_devices(
    auth: Auth<User>,
    Valid(input): Valid<LogoutOtherDevicesInput>,
) -> laravel::Result<Redirect> {
    auth.update_password(&input.password).await?;

    Ok(Redirect::back().with("status", "Logged out of other devices."))
}
