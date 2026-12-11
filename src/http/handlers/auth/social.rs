use std::collections::HashMap;

use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::config::services::OAuthConfig;
use crate::http::handlers::auth::login;
use crate::http::handlers::your_work;
use crate::models::User;
use crate::services::oauth::{self, OAuthMode, OAuthProfile};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct StubProfileEntry {
    provider: String,
    provider_id: String,
    name: String,
    email: String,
    verified: bool,
    state: String,
}

#[laravel::query]
pub struct StubQuery {
    #[default]
    pub state: String,
}

#[laravel::query]
pub struct CallbackQuery {
    pub stub_token: Option<String>,
    pub state: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct StubSubmitInput {
    #[validate(required, max_length(255))]
    pub name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255))]
    pub email: String,
    #[validate(required, max_length(255))]
    pub provider_id: String,
    #[serde(default = "default_true")]
    pub verified: bool,
    #[validate(required)]
    pub state: String,
}

fn default_true() -> bool {
    true
}

pub async fn redirect(
    Params(provider): Params<Provider>,
    oauth_cfg: Section<OAuthConfig>,
    session: Session,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(oauth::is_supported_provider(&provider), 404)?;

    match oauth::resolve_mode(&provider, &oauth_cfg) {
        OAuthMode::Live => social::redirect(provider),
        OAuthMode::Stub => {
            let state = laravel::str::random(32);
            let provider_slug = oauth::provider_name(&provider);
            session.put(&format!("oauth_stub_state.{provider_slug}"), &state);

            Ok(Redirect::to(format!("/auth/{provider_slug}/stub?state={state}")))
        }
    }
}

pub async fn stub_page(
    Params(provider): Params<Provider>,
    Query(query): Query<StubQuery>,
    oauth_cfg: Section<OAuthConfig>,
) -> laravel::Result<Page> {
    laravel::abort_unless(oauth::is_supported_provider(&provider), 404)?;
    laravel::abort_unless(oauth::resolve_mode(&provider, &oauth_cfg) == OAuthMode::Stub, 404)?;

    let provider_slug = oauth::provider_name(&provider);
    Ok(inertia::render(
        "Auth/OAuthStub",
        props! {
            "provider" => provider_slug,
            "state" => query.state,
        },
    ))
}

pub async fn stub_submit(
    Params(provider): Params<Provider>,
    oauth_cfg: Section<OAuthConfig>,
    session: Session,
    Valid(input): Valid<StubSubmitInput>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(oauth::is_supported_provider(&provider), 404)?;
    laravel::abort_unless(oauth::resolve_mode(&provider, &oauth_cfg) == OAuthMode::Stub, 404)?;

    let provider_slug = oauth::provider_name(&provider);
    let expected_state: Option<String> = session.get(&format!("oauth_stub_state.{provider_slug}"));
    laravel::abort_unless(expected_state.as_deref() == Some(input.state.as_str()), 403)?;

    let stub_token = laravel::str::random(40);
    let mut profiles: HashMap<String, StubProfileEntry> = session.get("oauth_stub_profiles").unwrap_or_default();
    profiles.insert(
        stub_token.clone(),
        StubProfileEntry {
            provider: provider_slug.to_owned(),
            provider_id: input.provider_id,
            name: input.name,
            email: input.email,
            verified: input.verified,
            state: input.state.clone(),
        },
    );
    session.put("oauth_stub_profiles", profiles);

    Ok(Redirect::to(format!(
        "/auth/{provider_slug}/callback?stub_token={stub_token}&state={}",
        input.state
    )))
}

pub async fn callback(
    Params(provider): Params<Provider>,
    Query(query): Query<CallbackQuery>,
    oauth_cfg: Section<OAuthConfig>,
    auth: Auth<User>,
    session: Session,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(oauth::is_supported_provider(&provider), 404)?;
    let profile: OAuthProfile = match oauth::resolve_mode(&provider, &oauth_cfg) {
        OAuthMode::Live => match social::user(provider).await {
            Ok(user) => user.into(),
            Err(social::Error::Denied) => {
                return Ok(redirect!(login::show).with("status", "OAuth sign-in was cancelled."));
            }
            Err(error) => return Err(error.into()),
        },
        OAuthMode::Stub => {
            let provider_slug = oauth::provider_name(&provider);
            let expected_state: Option<String> = session.pull(&format!("oauth_stub_state.{provider_slug}"));
            let stub_token = query.stub_token.as_deref().unwrap_or_default();
            let mut profiles: HashMap<String, StubProfileEntry> =
                session.pull("oauth_stub_profiles").unwrap_or_default();
            let entry = profiles.remove(stub_token).or_abort(403)?;

            laravel::abort_unless(
                entry.provider == provider_slug
                    && expected_state.as_deref() == query.state.as_deref()
                    && Some(entry.state.as_str()) == query.state.as_deref(),
                403,
            )?;

            OAuthProfile {
                provider,
                id: entry.provider_id,
                name: Some(entry.name),
                email: Some(entry.email),
                email_verified: entry.verified,
            }
        }
    };

    if !User::query().exists().await? {
        return Ok(Redirect::to("/setup"));
    }
    let Some(user) = oauth::find_or_create_user(&profile).await? else {
        return Ok(redirect!(login::show).with("status", "We couldn't confirm your email address or account."));
    };

    auth.login(&user).remember(true).await?;

    Ok(Redirect::intended(your_work::index, ()))
}
