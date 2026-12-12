use laravel::auth::Auth;
use laravel::db::Json as DbJson;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::Timestamp;
use laravel::validation::{ValidRequest, invalid};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::actions::organizations::bootstrap::sync_active_organization;
use crate::http::handlers::auth::sessions;
use crate::http::handlers::your_work;
use crate::models::User;
use crate::services::two_factor;

pub const PENDING_CHALLENGE_SESSION_KEY: &str = "two_factor_login_challenge";
const CHALLENGE_TTL_SECS: u64 = 300;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingTwoFactorChallenge {
    pub user_id: u64,
    pub remember: bool,
    pub expires_at: u64,
}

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
    #[validate(required, max_length(32))]
    pub code: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DisableTwoFactorInput {
    pub password: Option<Password>,
    pub code: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RegenerateRecoveryCodesInput {
    pub password: Option<Password>,
    pub code: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct TwoFactorChallengeInput {
    pub code: Option<String>,
    pub recovery_code: Option<String>,
}

pub async fn status_for_user(user: &User) -> laravel::Result<TwoFactorStatusDto> {
    let required_by_org = two_factor::user_org_requires_two_factor(user).await?;
    let enabled = user.has_two_factor_enabled();
    let pending_confirmation = user.two_factor_secret.is_some() && user.two_factor_confirmed_at.is_none();
    let recovery_codes_remaining = user
        .two_factor_recovery_codes
        .as_ref()
        .map(|codes| codes.0.len())
        .unwrap_or(0);

    Ok(TwoFactorStatusDto {
        enabled,
        pending_confirmation,
        confirmed_at: user.two_factor_confirmed_at,
        recovery_codes_remaining,
        required_by_org,
    })
}

pub async fn status(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<TwoFactorStatusDto>> {
    Ok(Json(status_for_user(&user).await?))
}

pub async fn setup(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    if user.has_two_factor_enabled() {
        invalid!(code => "Two-factor authentication is already enabled. Disable it before setting up a new authenticator.");
    }

    let secret = two_factor::generate_secret();
    let encrypted = two_factor::encrypt_secret(user.id, &secret)?;
    let issuer = laravel::config().app.name.clone();
    let otpauth_uri = two_factor::build_otpauth_uri(&issuer, &user.email, &secret);

    update!(user {
        two_factor_secret: Some(encrypted),
        two_factor_confirmed_at: None,
        two_factor_recovery_codes: None,
    })
    .await?;

    if request.wants_json() {
        return Ok(Json(json!({
            "secret": secret,
            "otpauth_uri": otpauth_uri,
            "enabled": false,
            "pending_confirmation": true,
        }))
        .into_response());
    }

    inertia::flash(
        "two_factor_setup",
        json!({
            "secret": secret,
            "otpauth_uri": otpauth_uri,
        }),
    )?;
    Ok(Redirect::back().into_response())
}

pub async fn confirm(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<ConfirmTwoFactorInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();

    if user.has_two_factor_enabled() {
        invalid!(code => "Two-factor authentication is already confirmed.");
    }

    let Some(ref encrypted_secret) = user.two_factor_secret else {
        invalid!(code => "Start two-factor authentication setup before confirming.");
    };

    let secret = two_factor::decrypt_secret(user.id, encrypted_secret)?;
    let valid = two_factor::verify_totp_code(&secret, &form.code, two_factor::current_unix_secs())
        .map_err(|err| laravel::Error::msg(err.to_string()))?;
    if !valid {
        invalid!(code => "The provided two-factor authentication code is invalid.");
    }

    let (plaintext_codes, hashed_codes) = two_factor::generate_recovery_codes();
    let confirmed_at = laravel::now();

    update!(user {
        two_factor_confirmed_at: Some(confirmed_at),
        two_factor_recovery_codes: Some(DbJson(hashed_codes)),
    })
    .await?;

    if request.wants_json() {
        return Ok(Json(json!({
            "enabled": true,
            "confirmed_at": user.two_factor_confirmed_at,
            "recovery_codes": plaintext_codes,
        }))
        .into_response());
    }

    inertia::flash("two_factor_recovery_codes", plaintext_codes)?;
    inertia::flash("toast", "Two-factor authentication enabled.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<DisableTwoFactorInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();

    if let Some(ref existing_hash) = user.password {
        let Some(ref provided) = form.password else {
            invalid!(password => "The current password field is required to disable two-factor authentication.");
        };
        if !laravel::hash::check(provided, existing_hash).await {
            invalid!(password => "The provided password does not match your current password.");
        }
    } else if user.has_two_factor_enabled() {
        let Some(ref encrypted_secret) = user.two_factor_secret else {
            return Err(laravel::abort(422));
        };
        let Some(ref code) = form.code else {
            invalid!(code => "An authenticator code is required to disable two-factor authentication.");
        };
        let secret = two_factor::decrypt_secret(user.id, encrypted_secret)?;
        let valid = two_factor::verify_totp_code(&secret, code, two_factor::current_unix_secs())
            .map_err(|err| laravel::Error::msg(err.to_string()))?;
        if !valid {
            invalid!(code => "The provided two-factor authentication code is invalid.");
        }
    }

    update!(user {
        two_factor_secret: None,
        two_factor_confirmed_at: None,
        two_factor_recovery_codes: None,
    })
    .await?;

    if request.wants_json() {
        return Ok(Json(json!({ "enabled": false })).into_response());
    }

    inertia::flash("toast", "Two-factor authentication disabled.")?;
    Ok(Redirect::back().into_response())
}

pub async fn regenerate_recovery_codes(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<RegenerateRecoveryCodesInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();

    if !user.has_two_factor_enabled() {
        invalid!(password => "Two-factor authentication must be enabled before regenerating recovery codes.");
    }

    if let Some(ref existing_hash) = user.password {
        let Some(ref provided) = form.password else {
            invalid!(password => "The current password field is required.");
        };
        if !laravel::hash::check(provided, existing_hash).await {
            invalid!(password => "The provided password does not match your current password.");
        }
    } else {
        let Some(ref encrypted_secret) = user.two_factor_secret else {
            return Err(laravel::abort(422));
        };
        let Some(ref code) = form.code else {
            invalid!(code => "An authenticator code is required to regenerate recovery codes.");
        };
        let secret = two_factor::decrypt_secret(user.id, encrypted_secret)?;
        let valid = two_factor::verify_totp_code(&secret, code, two_factor::current_unix_secs())
            .map_err(|err| laravel::Error::msg(err.to_string()))?;
        if !valid {
            invalid!(code => "The provided two-factor authentication code is invalid.");
        }
    }

    let (plaintext_codes, hashed_codes) = two_factor::generate_recovery_codes();
    update!(user {
        two_factor_recovery_codes: Some(DbJson(hashed_codes)),
    })
    .await?;

    if request.wants_json() {
        return Ok(Json(json!({
            "recovery_codes": plaintext_codes,
            "recovery_codes_remaining": plaintext_codes.len(),
        }))
        .into_response());
    }

    inertia::flash("two_factor_recovery_codes", plaintext_codes)?;
    inertia::flash("toast", "Recovery codes regenerated.")?;
    Ok(Redirect::back().into_response())
}

pub fn start_login_challenge(session: &Session, user_id: u64, remember: bool) {
    let pending = PendingTwoFactorChallenge {
        user_id,
        remember,
        expires_at: two_factor::current_unix_secs().saturating_add(CHALLENGE_TTL_SECS),
    };
    session.put(PENDING_CHALLENGE_SESSION_KEY, pending);
}

pub async fn challenge_show(session: Session) -> laravel::Result<Response> {
    let Some(pending) = session.get::<PendingTwoFactorChallenge>(PENDING_CHALLENGE_SESSION_KEY) else {
        return Ok(Redirect::to("/login").into_response());
    };

    if pending.expires_at < two_factor::current_unix_secs() {
        session.forget(PENDING_CHALLENGE_SESSION_KEY);
        return Ok(Redirect::to("/login")
            .with("status", "Your verification challenge expired. Please sign in again.")
            .into_response());
    }

    let Some(user) = User::find(pending.user_id).await? else {
        session.forget(PENDING_CHALLENGE_SESSION_KEY);
        return Ok(Redirect::to("/login").into_response());
    };

    let page: Page = inertia::render(
        "Auth/TwoFactorChallenge",
        props! {
            "emailHint" => two_factor::mask_email(&user.email),
        },
    );
    Ok(page.into_response())
}

pub async fn challenge_store(
    auth: Auth<User>,
    session: Session,
    input: ValidRequest<TwoFactorChallengeInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();

    let Some(pending) = session.get::<PendingTwoFactorChallenge>(PENDING_CHALLENGE_SESSION_KEY) else {
        if request.wants_json() {
            return Err(laravel::abort_with(401, "No active two-factor challenge."));
        }
        return Ok(Redirect::to("/login").into_response());
    };

    if pending.expires_at < two_factor::current_unix_secs() {
        session.forget(PENDING_CHALLENGE_SESSION_KEY);
        if request.wants_json() {
            return Err(laravel::abort_with(401, "Two-factor challenge has expired."));
        }
        return Ok(Redirect::to("/login")
            .with("status", "Your verification challenge expired. Please sign in again.")
            .into_response());
    }

    let limit = Limit::per_minute(10);
    let rate_key = format!("two_factor:{}|{}", pending.user_id, request.ip());
    rate_limit::check(&rate_key, limit).await??;

    let Some(mut user) = User::find(pending.user_id).await? else {
        session.forget(PENDING_CHALLENGE_SESSION_KEY);
        return Ok(Redirect::to("/login").into_response());
    };

    if user.suspended_at.is_some() {
        session.forget(PENDING_CHALLENGE_SESSION_KEY);
        invalid!(code => "This account has been suspended.");
    }

    let Some(ref encrypted_secret) = user.two_factor_secret else {
        session.forget(PENDING_CHALLENGE_SESSION_KEY);
        return Ok(Redirect::to("/login").into_response());
    };

    let recovery_candidate = form
        .recovery_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let totp_candidate = form.code.as_deref().map(str::trim).filter(|s| !s.is_empty());

    if let Some(recovery_code) = recovery_candidate {
        let stored_hashes = user
            .two_factor_recovery_codes
            .as_ref()
            .map(|c| c.0.as_slice())
            .unwrap_or(&[]);
        let Some(remaining) = two_factor::consume_recovery_code(stored_hashes, recovery_code) else {
            rate_limit::hit(&rate_key, limit).await?;
            invalid!(recovery_code => "The provided recovery code is invalid.");
        };

        update!(user {
            two_factor_recovery_codes: Some(DbJson(remaining)),
        })
        .await?;
    } else if let Some(totp_code) = totp_candidate {
        let secret = two_factor::decrypt_secret(user.id, encrypted_secret)?;
        let valid = two_factor::verify_totp_code(&secret, totp_code, two_factor::current_unix_secs())
            .map_err(|err| laravel::Error::msg(err.to_string()))?;
        if !valid {
            rate_limit::hit(&rate_key, limit).await?;
            invalid!(code => "The provided two-factor authentication code is invalid.");
        }
    } else {
        invalid!(code => "Please enter an authenticator code or recovery code.");
    }

    rate_limit::clear(&rate_key).await?;
    session.forget(PENDING_CHALLENGE_SESSION_KEY);

    sync_active_organization(&mut user).await?;
    auth.login(&user).remember(pending.remember).await?;

    let ip = Some(request.ip().to_string());
    let ua = request.header("user-agent").map(str::to_owned);
    let _ = sessions::record_session(user.id, &session.id(), ip.as_deref(), ua.as_deref()).await;

    Ok(Redirect::intended(your_work::index, ()).into_response())
}
