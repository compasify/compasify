use laravel::auth::{Auth, TwoFactor, TwoFactorAuthenticatable};
use laravel::hash::Password;
use laravel::inertia::{self, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{ValidRequest, invalid};
use serde::Serialize;
use serde_json::json;

use crate::actions::organizations::bootstrap::sync_active_organization;
use crate::http::handlers::auth::sessions;
use crate::http::handlers::your_work;
use crate::models::{User, UserSession};
use crate::services::two_factor::{self, normalize_code};

#[derive(Clone, Debug, Serialize)]
pub struct TwoFactorStatusDto {
    pub enabled: bool,
    pub pending_confirmation: bool,
    pub confirmed_at: Option<Timestamp>,
    pub recovery_codes_remaining: usize,
    pub required_by_org: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmTwoFactorInput {
    #[validate(required)]
    pub code: Password,
}

/// Proves who is asking: the password, or a code for accounts that have no password.
#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmIdentityInput {
    pub password: Option<Password>,
    pub code: Option<Password>,
}

#[laravel::input]
#[validate(anyone)]
pub struct TwoFactorChallengeInput {
    #[validate(required)]
    pub code: Password,
}

pub async fn status_for_user(user: &User, two_factor: &TwoFactor<User>) -> laravel::Result<TwoFactorStatusDto> {
    Ok(TwoFactorStatusDto {
        enabled: user.has_two_factor(),
        pending_confirmation: two_factor.pending()?.is_some(),
        confirmed_at: user.two_factor_confirmed_at(),
        recovery_codes_remaining: recovery_codes(user).len(),
        required_by_org: two_factor::user_org_requires_two_factor(user).await?,
    })
}

pub async fn status(
    Authenticated(user): Authenticated<User>,
    two_factor: TwoFactor<User>,
) -> laravel::Result<Json<TwoFactorStatusDto>> {
    Ok(Json(status_for_user(&user, &two_factor).await?))
}

pub async fn setup(
    Authenticated(user): Authenticated<User>,
    two_factor: TwoFactor<User>,
    request: Request,
) -> laravel::Result<Response> {
    if user.has_two_factor() {
        invalid!(code => "Two-factor authentication is already enabled. Disable it before setting up a new authenticator.");
    }

    two_factor.enable().await?;
    let pending = two_factor.pending()?.or_abort(500)?;
    let setup = json!({
        "secret": pending.secret(),
        "otpauth_uri": pending.otpauth_url(),
        "enabled": false,
        "pending_confirmation": true,
    });

    if request.wants_json() {
        return Ok(Json(setup).into_response());
    }

    inertia::flash("two_factor_setup", setup)?;
    Ok(Redirect::back().into_response())
}

pub async fn confirm(
    auth: Auth<User>,
    two_factor: TwoFactor<User>,
    session: Session,
    input: ValidRequest<ConfirmTwoFactorInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();

    two_factor.confirm(&normalize_code(&form.code)).await?;
    let user = auth.user().await?.or_abort(401)?;
    end_other_sessions(&user, &session, &request).await?;

    if request.wants_json() {
        return Ok(Json(json!({
            "enabled": true,
            "confirmed_at": user.two_factor_confirmed_at(),
            "recovery_codes": recovery_codes(&user),
        }))
        .into_response());
    }

    inertia::flash("two_factor_recovery_codes", recovery_codes(&user))?;
    inertia::flash("toast", "Two-factor authentication enabled.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    auth: Auth<User>,
    two_factor: TwoFactor<User>,
    session: Session,
    input: ValidRequest<ConfirmIdentityInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let user = auth.user().await?.or_abort(401)?;

    if user.has_two_factor() || user.password.is_some() {
        confirm_identity(&auth, &two_factor, &session, &user, &form).await?;
    }
    two_factor.disable().await?;
    if user.has_two_factor() {
        end_other_sessions(&user, &session, &request).await?;
    }

    if request.wants_json() {
        return Ok(Json(json!({ "enabled": false })).into_response());
    }

    inertia::flash("toast", "Two-factor authentication disabled.")?;
    Ok(Redirect::back().into_response())
}

pub async fn regenerate_recovery_codes(
    auth: Auth<User>,
    two_factor: TwoFactor<User>,
    session: Session,
    input: ValidRequest<ConfirmIdentityInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let user = auth.user().await?.or_abort(401)?;

    if !user.has_two_factor() {
        invalid!(password => "Two-factor authentication must be enabled before regenerating recovery codes.");
    }

    confirm_identity(&auth, &two_factor, &session, &user, &form).await?;
    two_factor.regenerate_recovery_codes().await?;
    let user = auth.user().await?.or_abort(401)?;
    let codes = recovery_codes(&user);

    if request.wants_json() {
        return Ok(Json(json!({
            "recovery_codes": codes,
            "recovery_codes_remaining": codes.len(),
        }))
        .into_response());
    }

    inertia::flash("two_factor_recovery_codes", codes)?;
    inertia::flash("toast", "Recovery codes regenerated.")?;
    Ok(Redirect::back().into_response())
}

#[laravel::auth::page(two_factor_challenge)]
pub async fn challenge_show(two_factor: TwoFactor<User>) -> laravel::Result<Response> {
    let Some(user) = two_factor.challenged_user().await? else {
        return Ok(Redirect::to("/login").into_response());
    };

    Ok(inertia::render(
        "Auth/TwoFactorChallenge",
        props! {
            "emailHint" => two_factor::mask_email(&user.email),
        },
    )
    .into_response())
}

pub async fn challenge_store(
    two_factor: TwoFactor<User>,
    session: Session,
    input: ValidRequest<TwoFactorChallengeInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();

    let Some(user) = two_factor.challenged_user().await? else {
        if request.wants_json() {
            return Err(laravel::abort_with(401, "No active two-factor challenge."));
        }
        return Ok(Redirect::to("/login").into_response());
    };
    if user.suspended_at.is_some() {
        invalid!(code => "This account has been suspended.");
    }

    let mut user = two_factor.challenge(&normalize_code(&form.code)).await?;
    sync_active_organization(&mut user).await?;
    record_current_session(&user, &session, &request).await;

    Ok(Redirect::intended(your_work::index, ()).into_response())
}

fn recovery_codes(user: &User) -> &[String] {
    user.two_factor
        .as_ref()
        .map_or(&[], |credentials| credentials.recovery_codes())
}

async fn confirm_identity(
    auth: &Auth<User>,
    two_factor: &TwoFactor<User>,
    session: &Session,
    user: &User,
    form: &ConfirmIdentityInput,
) -> laravel::Result<()> {
    if let Some(ref existing_hash) = user.password {
        let Some(ref provided) = form.password else {
            invalid!(password => "The current password field is required.");
        };
        if !laravel::hash::check(provided, existing_hash).await {
            invalid!(password => "The provided password does not match your current password.");
        }
        return Ok(());
    }

    let Some(ref code) = form.code else {
        invalid!(code => "An authenticator code is required.");
    };
    let verified = two_factor.verify(user, &normalize_code(code)).await?;

    // Using a code changes the stored credentials, and only a login replaces the user this request
    // already loaded. The login also gives the session a new ID, so its tracked row follows.
    let previous_id = session.id();
    auth.login(&verified).await?;
    if let Some(mut tracked) = UserSession::first_where(UserSession::session_id.eq(&previous_id)).await? {
        update!(tracked {
            session_id: session.id()
        })
        .await?;
    }
    Ok(())
}

/// Laravel signs other browsers out when two-factor authentication is turned on or off and gives
/// this session a new ID. The tracked sessions follow.
async fn end_other_sessions(user: &User, session: &Session, request: &Request) -> laravel::Result<()> {
    record_current_session(user, session, request).await;
    sessions::revoke_other_sessions_for_user(user.id, &session.id()).await?;
    Ok(())
}

async fn record_current_session(user: &User, session: &Session, request: &Request) {
    let ip = request.ip().to_string();
    let _ = sessions::record_session(user.id, &session.id(), Some(&ip), request.header("user-agent")).await;
}
