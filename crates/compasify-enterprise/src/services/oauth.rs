use std::collections::HashMap;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use integration_sdk::{constant_time_eq, generate_pkce_s256_pair, generate_random_urlsafe_token};
use laravel::auth::social::{self, Provider};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::sync_active_organization;
use crate::config::services::{OAuthConfig, SocialPolicyConfig, app_secret_cipher};
use crate::models::{SocialAuthProvider, User, UserSocialAccount};

pub const MICROSOFT_CONSUMERS_TENANT: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";
const CLOCK_SKEW_SECS: i64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OAuthMode {
    Live,
    Disabled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderRuntimeMode {
    LiveDynamic,
    LiveFramework,
    Disabled,
}

impl ProviderRuntimeMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::LiveDynamic | Self::LiveFramework => "live",
            Self::Disabled => "disabled",
        }
    }

    pub fn is_visible(&self) -> bool {
        !matches!(self, Self::Disabled)
    }
}

#[derive(Clone, Debug)]
pub struct EffectiveSocialProviderConfig {
    pub provider: Provider,
    pub slug: &'static str,
    pub enabled: bool,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub has_client_secret: bool,
    pub redirect_uri: String,
    pub configured_redirect_uri: Option<String>,
    pub default_callback_url: String,
    pub microsoft_tenant: String,
    pub allowed_domains: Vec<String>,
    pub allowed_tenants: Vec<String>,
    pub trusted_tenants: Vec<String>,
    pub github_url: String,
    pub credential_source: &'static str,
    pub env_configured: bool,
    pub runtime_mode: ProviderRuntimeMode,
}

#[derive(Clone, Debug)]
pub struct OAuthProfile {
    pub provider: Provider,
    pub id: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub email_verified: bool,
    pub tenant_id: Option<String>,
    pub account_type: Option<String>,
    pub nickname: Option<String>,
    pub avatar_url: Option<String>,
    pub raw_profile: Value,
}

impl From<social::User> for OAuthProfile {
    fn from(user: social::User) -> Self {
        let (email, email_verified) = match user.email {
            Some(email) => (Some(email.address), email.verified),
            None => (None, false),
        };

        let (tenant_id, account_type) = derive_tenant_and_account_type(&user.provider, &user.raw);

        Self {
            provider: user.provider,
            id: user.id,
            name: user.name,
            email,
            email_verified,
            tenant_id,
            account_type,
            nickname: user.nickname,
            avatar_url: user.avatar,
            raw_profile: user.raw,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PendingDynamicLogin {
    state: String,
    code_verifier: String,
    nonce: String,
    redirect_uri: String,
}

#[derive(Debug)]
pub enum DynamicOAuthError {
    Denied,
    InvalidState,
    Provider(String),
}

#[derive(Debug)]
pub enum SocialAuthOutcome {
    Authenticated(Box<User>),
    Suspended,
    BreakGlassProtected,
    RegistrationClosed,
    UnverifiedEmail { is_microsoft_org: bool },
    MissingEmail,
    DomainNotAllowed { domain: Option<String> },
    TenantNotAllowed { tenant_id: Option<String> },
}

#[derive(Debug)]
pub enum LinkSocialOutcome {
    Linked,
    AlreadyLinkedToAnotherUser,
    DomainNotAllowed { domain: Option<String> },
    TenantNotAllowed { tenant_id: Option<String> },
}

#[derive(Debug)]
pub enum DisconnectSocialOutcome {
    Disconnected,
    NotConnected,
    CannotRemoveLastAuthMethod,
}

pub fn is_supported_provider(provider: &Provider) -> bool {
    *provider == Provider::GOOGLE || *provider == Provider::GITHUB || *provider == Provider::MICROSOFT
}

pub fn provider_name(provider: &Provider) -> &'static str {
    if *provider == Provider::GOOGLE {
        "google"
    } else if *provider == Provider::GITHUB {
        "github"
    } else if *provider == Provider::MICROSOFT {
        "microsoft"
    } else {
        "unknown"
    }
}

pub fn parse_supported_provider(slug: &str) -> Option<Provider> {
    match slug.trim().to_ascii_lowercase().as_str() {
        "google" => Some(Provider::GOOGLE),
        "microsoft" => Some(Provider::MICROSOFT),
        "github" => Some(Provider::GITHUB),
        _ => None,
    }
}

pub fn provider_credentials_configured(provider: &Provider, config: &OAuthConfig) -> bool {
    let (id, secret) = if *provider == Provider::GOOGLE {
        (&config.google_client_id, &config.google_client_secret)
    } else if *provider == Provider::GITHUB {
        (&config.github_client_id, &config.github_client_secret)
    } else if *provider == Provider::MICROSOFT {
        (&config.microsoft_client_id, &config.microsoft_client_secret)
    } else {
        return false;
    };

    id.as_deref().is_some_and(|v| !v.trim().is_empty()) && secret.as_deref().is_some_and(|v| !v.trim().is_empty())
}

pub fn resolve_mode(provider: &Provider, config: &OAuthConfig) -> OAuthMode {
    match config.mode.trim().to_ascii_lowercase().as_str() {
        "disabled" => OAuthMode::Disabled,
        "live" => OAuthMode::Live,
        _ => {
            if provider_credentials_configured(provider, config) {
                OAuthMode::Live
            } else {
                OAuthMode::Disabled
            }
        }
    }
}

pub fn encrypt_provider_secret(provider: &str, plaintext: &str) -> laravel::Result<String> {
    let cipher = app_secret_cipher()
        .map_err(|err| laravel::Error::msg(format!("Failed to initialize social secret cipher: {err}")))?;
    let aad = format!("system:social_auth:{provider}");
    cipher
        .encrypt_str(plaintext, aad.as_bytes())
        .map_err(|err| laravel::Error::msg(format!("Failed to encrypt social provider secret: {err}")))
}

pub fn decrypt_provider_secret(provider: &str, ciphertext: Option<&str>) -> Option<String> {
    let raw = non_empty(ciphertext)?;
    let cipher = app_secret_cipher().ok()?;
    let aad = format!("system:social_auth:{provider}");
    cipher
        .decrypt_str(&raw, aad.as_bytes())
        .ok()
        .and_then(|plain| non_empty(Some(&plain)))
}

pub async fn load_all_effective_providers(
    oauth_cfg: &OAuthConfig,
    policy_cfg: &SocialPolicyConfig,
) -> laravel::Result<Vec<EffectiveSocialProviderConfig>> {
    let rows = SocialAuthProvider::query().get().await?;
    let by_slug: HashMap<String, SocialAuthProvider> = rows.into_iter().map(|r| (r.provider.clone(), r)).collect();

    Ok([Provider::GOOGLE, Provider::MICROSOFT, Provider::GITHUB]
        .into_iter()
        .map(|provider| {
            let slug = provider_name(&provider);
            build_effective_config(provider, by_slug.get(slug), oauth_cfg, policy_cfg)
        })
        .collect())
}

pub async fn load_effective_provider(
    provider: &Provider,
    oauth_cfg: &OAuthConfig,
    policy_cfg: &SocialPolicyConfig,
) -> laravel::Result<EffectiveSocialProviderConfig> {
    let slug = provider_name(provider);
    let row = SocialAuthProvider::first_where(SocialAuthProvider::provider.eq(slug)).await?;
    Ok(build_effective_config(
        provider.clone(),
        row.as_ref(),
        oauth_cfg,
        policy_cfg,
    ))
}

fn build_effective_config(
    provider: Provider,
    row: Option<&SocialAuthProvider>,
    oauth_cfg: &OAuthConfig,
    policy_cfg: &SocialPolicyConfig,
) -> EffectiveSocialProviderConfig {
    let slug = provider_name(&provider);
    let enabled = row.map(|r| r.enabled).unwrap_or(true);

    let (env_id, env_secret, env_redirect) = if provider == Provider::GOOGLE {
        (
            non_empty(oauth_cfg.google_client_id.as_deref()),
            non_empty(oauth_cfg.google_client_secret.as_deref()),
            non_empty(oauth_cfg.google_redirect_uri.as_deref()),
        )
    } else if provider == Provider::GITHUB {
        (
            non_empty(oauth_cfg.github_client_id.as_deref()),
            non_empty(oauth_cfg.github_client_secret.as_deref()),
            non_empty(oauth_cfg.github_redirect_uri.as_deref()),
        )
    } else {
        (
            non_empty(oauth_cfg.microsoft_client_id.as_deref()),
            non_empty(oauth_cfg.microsoft_client_secret.as_deref()),
            non_empty(oauth_cfg.microsoft_redirect_uri.as_deref()),
        )
    };
    let env_configured = env_id.is_some() && env_secret.is_some();

    let db_id = row.and_then(|r| non_empty(r.client_id.as_deref()));
    let db_secret = row.and_then(|r| decrypt_provider_secret(slug, r.client_secret_encrypted.as_deref()));

    let (client_id, client_secret, credential_source) = if db_id.is_some() && db_secret.is_some() {
        (db_id, db_secret, "database")
    } else if env_id.is_some() && env_secret.is_some() {
        (env_id, env_secret, "env")
    } else {
        (db_id.or(env_id), db_secret.or(env_secret), "none")
    };

    let has_client_secret = client_secret.is_some();

    let default_callback_path = format!("/auth/{slug}/callback");
    let default_callback_url = laravel::url::to(&default_callback_path);
    let db_redirect = row.and_then(|r| non_empty(r.redirect_uri.as_deref()));
    let configured_redirect_uri = db_redirect.or(env_redirect);
    let redirect_uri = match configured_redirect_uri.as_deref() {
        Some(raw) => laravel::url::to(raw),
        None => default_callback_url.clone(),
    };

    let microsoft_tenant = row
        .and_then(|r| non_empty(r.tenant.as_deref()))
        .or_else(|| non_empty(Some(oauth_cfg.microsoft_tenant.as_str())))
        .unwrap_or_else(|| "common".to_owned());

    let allowed_domains = {
        let from_db = row
            .map(|r| normalize_string_list(&r.allowed_domains.0))
            .unwrap_or_default();
        if from_db.is_empty() {
            split_csv_or_lines(policy_cfg.google_allowed_domains.as_deref())
        } else {
            from_db
        }
    };

    let allowed_tenants = {
        let from_db = row
            .map(|r| normalize_string_list(&r.allowed_tenants.0))
            .unwrap_or_default();
        if from_db.is_empty() {
            split_csv_or_lines(policy_cfg.microsoft_allowed_tenants.as_deref())
        } else {
            from_db
        }
    };

    let trusted_tenants = {
        let from_db = row
            .map(|r| normalize_string_list(&r.trusted_tenants.0))
            .unwrap_or_default();
        if from_db.is_empty() {
            split_csv_or_lines(policy_cfg.microsoft_trusted_tenants.as_deref())
        } else {
            from_db
        }
    };

    let github_url = row
        .and_then(|r| non_empty(r.enterprise_url.as_deref()))
        .or_else(|| non_empty(policy_cfg.github_url.as_deref()))
        .unwrap_or_else(|| "https://github.com".to_owned())
        .trim_end_matches('/')
        .to_owned();

    let mode_flag = oauth_cfg.mode.trim().to_ascii_lowercase();
    let runtime_mode = resolve_runtime_mode(enabled, &mode_flag, credential_source);

    EffectiveSocialProviderConfig {
        provider,
        slug,
        enabled,
        client_id,
        client_secret,
        has_client_secret,
        redirect_uri,
        configured_redirect_uri,
        default_callback_url,
        microsoft_tenant,
        allowed_domains,
        allowed_tenants,
        trusted_tenants,
        github_url,
        credential_source,
        env_configured,
        runtime_mode,
    }
}

pub fn resolve_runtime_mode(enabled: bool, mode_flag: &str, credential_source: &str) -> ProviderRuntimeMode {
    let mode = mode_flag.trim().to_ascii_lowercase();
    if !enabled || mode == "disabled" {
        ProviderRuntimeMode::Disabled
    } else if credential_source != "none" {
        ProviderRuntimeMode::LiveDynamic
    } else if mode == "live" {
        // Keeps `social::fake()` tests working when OAUTH_MODE=live without credentials,
        // while real requests without fake cleanly return 404 NotConfigured.
        ProviderRuntimeMode::LiveFramework
    } else {
        ProviderRuntimeMode::Disabled
    }
}

pub fn start_dynamic_redirect(
    cfg: &EffectiveSocialProviderConfig,
    session: &Session,
    is_inertia: bool,
) -> laravel::Result<Redirect> {
    let client_id = cfg
        .client_id
        .as_deref()
        .ok_or_else(|| laravel::Error::msg("Missing OAuth client_id"))?;
    let state = generate_random_urlsafe_token(32);
    let (code_verifier, code_challenge) = generate_pkce_s256_pair();
    let nonce = generate_random_urlsafe_token(24);

    let (base_auth_url, scope_str, use_oidc) = match cfg.slug {
        "google" => (
            "https://accounts.google.com/o/oauth2/v2/auth".to_owned(),
            "openid email profile",
            true,
        ),
        "microsoft" => (
            format!(
                "https://login.microsoftonline.com/{}/oauth2/v2.0/authorize",
                cfg.microsoft_tenant
            ),
            "openid email profile",
            true,
        ),
        "github" => (
            format!("{}/login/oauth/authorize", cfg.github_url),
            "read:user user:email",
            false,
        ),
        _ => return Err(laravel::abort(404)),
    };

    let mut url = url::Url::parse(&base_auth_url)
        .map_err(|err| laravel::Error::msg(format!("Invalid OAuth authorize URL: {err}")))?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("client_id", client_id)
            .append_pair("redirect_uri", &cfg.redirect_uri)
            .append_pair("response_type", "code")
            .append_pair("scope", scope_str)
            .append_pair("state", &state)
            .append_pair("code_challenge", &code_challenge)
            .append_pair("code_challenge_method", "S256");
        if use_oidc {
            pairs.append_pair("nonce", &nonce);
            pairs.append_pair("prompt", "select_account");
        }
        if cfg.slug == "google" && cfg.allowed_domains.len() == 1 {
            pairs.append_pair("hd", &cfg.allowed_domains[0]);
        }
    }

    session.put(
        &format!("social_dynamic.{}", cfg.slug),
        PendingDynamicLogin {
            state,
            code_verifier,
            nonce,
            redirect_uri: cfg.redirect_uri.clone(),
        },
    );

    let target = url.to_string();
    if is_inertia {
        Ok(Redirect::to(target.clone())
            .status(409)
            .with_header("x-inertia-location", target))
    } else {
        Ok(Redirect::to(target))
    }
}

#[derive(Deserialize)]
struct DynamicTokenResponse {
    access_token: Option<String>,
    id_token: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

pub async fn complete_dynamic_callback(
    cfg: &EffectiveSocialProviderConfig,
    session: &Session,
    code: Option<&str>,
    state: Option<&str>,
    error: Option<&str>,
    error_description: Option<&str>,
) -> Result<OAuthProfile, DynamicOAuthError> {
    let pending: Option<PendingDynamicLogin> = session.pull(&format!("social_dynamic.{}", cfg.slug));

    if let Some(err_code) = error.map(str::trim).filter(|s| !s.is_empty()) {
        if err_code == "access_denied" {
            return Err(DynamicOAuthError::Denied);
        }
        let detail = error_description
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|d| format!("{err_code}: {d}"))
            .unwrap_or_else(|| err_code.to_owned());
        return Err(DynamicOAuthError::Provider(detail));
    }

    let pending = pending.ok_or(DynamicOAuthError::InvalidState)?;
    let incoming_state = state.map(str::trim).unwrap_or("");
    if incoming_state.is_empty() || !constant_time_eq(pending.state.as_bytes(), incoming_state.as_bytes()) {
        return Err(DynamicOAuthError::InvalidState);
    }

    let auth_code = code
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or(DynamicOAuthError::InvalidState)?;

    let client_id = cfg
        .client_id
        .as_deref()
        .ok_or_else(|| DynamicOAuthError::Provider("Missing OAuth client ID.".to_owned()))?;
    let client_secret = cfg
        .client_secret
        .as_deref()
        .ok_or_else(|| DynamicOAuthError::Provider("Missing OAuth client secret.".to_owned()))?;

    let token_url = match cfg.slug {
        "google" => "https://oauth2.googleapis.com/token".to_owned(),
        "microsoft" => format!(
            "https://login.microsoftonline.com/{}/oauth2/v2.0/token",
            cfg.microsoft_tenant
        ),
        "github" => format!("{}/login/oauth/access_token", cfg.github_url),
        _ => return Err(DynamicOAuthError::Provider("Unsupported OAuth provider.".to_owned())),
    };

    let response = client::post(&token_url)
        .accept_json()
        .form([
            ("grant_type", "authorization_code"),
            ("code", auth_code),
            ("redirect_uri", &pending.redirect_uri),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("code_verifier", &pending.code_verifier),
        ])
        .send()
        .await
        .map_err(|err| DynamicOAuthError::Provider(format!("Token endpoint request failed: {err}")))?;

    let body_status = response.status().as_u16();
    let token_json: Value = response.json().unwrap_or(Value::Null);
    let token_resp: DynamicTokenResponse = serde_json::from_value(token_json.clone()).unwrap_or(DynamicTokenResponse {
        access_token: None,
        id_token: None,
        error: None,
        error_description: None,
    });

    if let Some(err_code) = token_resp.error.as_deref().filter(|s| !s.is_empty()) {
        let desc = token_resp
            .error_description
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|d| format!(": {d}"))
            .unwrap_or_default();
        return Err(DynamicOAuthError::Provider(format!(
            "Token endpoint returned `{err_code}`{desc}"
        )));
    }
    if !(200..300).contains(&body_status) {
        return Err(DynamicOAuthError::Provider(format!(
            "Token endpoint returned HTTP {body_status}"
        )));
    }

    match cfg.slug {
        "google" => {
            let id_token = token_resp
                .id_token
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| DynamicOAuthError::Provider("Google did not return an ID token.".to_owned()))?;
            let claims = decode_and_validate_jwt_claims(id_token, client_id, Some(&pending.nonce))?;
            let iss = claims.get("iss").and_then(Value::as_str).unwrap_or("");
            if !matches!(iss, "https://accounts.google.com" | "accounts.google.com") {
                return Err(DynamicOAuthError::Provider(format!(
                    "Unexpected Google issuer `{iss}`."
                )));
            }
            let sub = claims
                .get("sub")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| DynamicOAuthError::Provider("Google ID token missing `sub`.".to_owned()))?
                .to_owned();
            let email = claims
                .get("email")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            let email_verified = claims.get("email_verified").and_then(Value::as_bool) == Some(true);
            let hd = claims
                .get("hd")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let account_type = Some(if hd.is_some() {
                "workspace".to_owned()
            } else {
                "personal".to_owned()
            });
            Ok(OAuthProfile {
                provider: Provider::GOOGLE,
                id: sub,
                name: clean_opt_str(claims.get("name").and_then(Value::as_str)),
                email,
                email_verified,
                tenant_id: hd,
                account_type,
                nickname: None,
                avatar_url: clean_opt_str(claims.get("picture").and_then(Value::as_str)),
                raw_profile: claims,
            })
        }
        "microsoft" => {
            let id_token = token_resp
                .id_token
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| DynamicOAuthError::Provider("Microsoft did not return an ID token.".to_owned()))?;
            let claims = decode_and_validate_jwt_claims(id_token, client_id, Some(&pending.nonce))?;
            let tid = claims
                .get("tid")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| DynamicOAuthError::Provider("Microsoft ID token missing `tid`.".to_owned()))?
                .to_owned();
            let iss = claims.get("iss").and_then(Value::as_str).unwrap_or("");
            let expected_iss = format!("https://login.microsoftonline.com/{tid}/v2.0");
            if !iss.eq_ignore_ascii_case(&expected_iss) {
                return Err(DynamicOAuthError::Provider(format!(
                    "Unexpected Microsoft issuer `{iss}`."
                )));
            }

            let is_consumer = tid.eq_ignore_ascii_case(MICROSOFT_CONSUMERS_TENANT);
            let configured_tenant = cfg.microsoft_tenant.trim();
            match configured_tenant.to_ascii_lowercase().as_str() {
                "common" | "" => {}
                "organizations" => {
                    if is_consumer {
                        return Err(DynamicOAuthError::Provider(
                            "Personal Microsoft accounts are not allowed; please sign in with an organization account."
                                .to_owned(),
                        ));
                    }
                }
                "consumers" => {
                    if !is_consumer {
                        return Err(DynamicOAuthError::Provider(
                            "Only personal Microsoft accounts are allowed.".to_owned(),
                        ));
                    }
                }
                _ => {
                    if !tid.eq_ignore_ascii_case(configured_tenant) {
                        return Err(DynamicOAuthError::Provider(
                            "Your Microsoft account belongs to a different organization tenant.".to_owned(),
                        ));
                    }
                }
            }

            let id = claims
                .get("oid")
                .and_then(Value::as_str)
                .or_else(|| claims.get("sub").and_then(Value::as_str))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| DynamicOAuthError::Provider("Microsoft ID token missing `oid`/`sub`.".to_owned()))?
                .to_owned();

            let email = extract_microsoft_email(&claims);
            let is_single_tenant_pinned = !matches!(
                configured_tenant.to_ascii_lowercase().as_str(),
                "common" | "organizations" | "consumers" | ""
            ) && tid.eq_ignore_ascii_case(configured_tenant);
            let is_trusted_tenant = cfg.trusted_tenants.iter().any(|t| t.eq_ignore_ascii_case(&tid));
            let email_verified = email.is_some()
                && (is_consumer
                    || microsoft_xms_edov_verified(&claims)
                    || is_single_tenant_pinned
                    || is_trusted_tenant);

            Ok(OAuthProfile {
                provider: Provider::MICROSOFT,
                id,
                name: clean_opt_str(claims.get("name").and_then(Value::as_str)),
                email,
                email_verified,
                tenant_id: Some(tid),
                account_type: Some(if is_consumer {
                    "personal".to_owned()
                } else {
                    "organization".to_owned()
                }),
                nickname: clean_opt_str(claims.get("preferred_username").and_then(Value::as_str)),
                avatar_url: None,
                raw_profile: claims,
            })
        }
        "github" => {
            let access_token = token_resp
                .access_token
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| DynamicOAuthError::Provider("GitHub did not return an access token.".to_owned()))?;
            let api_base = if cfg.github_url == "https://github.com" {
                "https://api.github.com".to_owned()
            } else {
                format!("{}/api/v3", cfg.github_url)
            };
            let app_name = {
                let name = laravel::config().app.name.trim().to_owned();
                if name.is_empty() { "Compasify".to_owned() } else { name }
            };

            let user_resp = client::get(format!("{api_base}/user"))
                .token(access_token)
                .accept("application/vnd.github+json")
                .user_agent(&app_name)
                .send()
                .await
                .map_err(|err| DynamicOAuthError::Provider(format!("Failed to fetch GitHub profile: {err}")))?;
            if !user_resp.successful() {
                return Err(DynamicOAuthError::Provider(format!(
                    "GitHub user profile request returned HTTP {}",
                    user_resp.status().as_u16()
                )));
            }
            let profile_json: Value = user_resp
                .json()
                .map_err(|err| DynamicOAuthError::Provider(format!("Invalid GitHub profile JSON: {err}")))?;
            let id = match profile_json.get("id") {
                Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_owned(),
                Some(Value::Number(n)) => n.to_string(),
                _ => return Err(DynamicOAuthError::Provider("GitHub profile missing `id`.".to_owned())),
            };

            #[derive(Deserialize)]
            struct GitHubEmailEntry {
                email: String,
                #[serde(default)]
                primary: bool,
                #[serde(default)]
                verified: bool,
            }

            let emails_list: Option<Vec<GitHubEmailEntry>> = client::get(format!("{api_base}/user/emails"))
                .token(access_token)
                .accept("application/vnd.github+json")
                .user_agent(&app_name)
                .send()
                .await
                .ok()
                .filter(|r| r.successful())
                .and_then(|r| r.json().ok());

            let (email, email_verified) = if let Some(list) = emails_list {
                if let Some(primary) = list.iter().find(|e| e.primary) {
                    (Some(primary.email.trim().to_ascii_lowercase()), primary.verified)
                } else if let Some(first_verified) = list.iter().find(|e| e.verified) {
                    (Some(first_verified.email.trim().to_ascii_lowercase()), true)
                } else {
                    (
                        clean_opt_str(profile_json.get("email").and_then(Value::as_str))
                            .map(|s| s.to_ascii_lowercase()),
                        false,
                    )
                }
            } else {
                (
                    clean_opt_str(profile_json.get("email").and_then(Value::as_str)).map(|s| s.to_ascii_lowercase()),
                    false,
                )
            };

            Ok(OAuthProfile {
                provider: Provider::GITHUB,
                id,
                name: clean_opt_str(profile_json.get("name").and_then(Value::as_str)),
                email,
                email_verified,
                tenant_id: None,
                account_type: Some("personal".to_owned()),
                nickname: clean_opt_str(profile_json.get("login").and_then(Value::as_str)),
                avatar_url: clean_opt_str(profile_json.get("avatar_url").and_then(Value::as_str)),
                raw_profile: profile_json,
            })
        }
        _ => Err(DynamicOAuthError::Provider("Unsupported OAuth provider.".to_owned())),
    }
}

fn decode_and_validate_jwt_claims(
    id_token: &str,
    expected_client_id: &str,
    expected_nonce: Option<&str>,
) -> Result<Value, DynamicOAuthError> {
    let payload_b64 = id_token
        .split('.')
        .nth(1)
        .ok_or_else(|| DynamicOAuthError::Provider("Malformed OIDC ID token.".to_owned()))?;
    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| DynamicOAuthError::Provider("Could not decode OIDC ID token payload.".to_owned()))?;
    let claims: Value = serde_json::from_slice(&payload_bytes)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| DynamicOAuthError::Provider("OIDC ID token payload is not a JSON object.".to_owned()))?;

    let aud_ok = match claims.get("aud") {
        Some(Value::String(aud)) => aud == expected_client_id,
        Some(Value::Array(list)) => list.iter().any(|v| v.as_str() == Some(expected_client_id)),
        _ => false,
    };
    if !aud_ok {
        return Err(DynamicOAuthError::Provider(
            "OIDC ID token audience does not match client ID.".to_owned(),
        ));
    }

    if let Some(exp) = claims.get("exp").and_then(Value::as_i64) {
        let now_secs = laravel::now().timestamp().as_second();
        if exp + CLOCK_SKEW_SECS < now_secs {
            return Err(DynamicOAuthError::Provider("OIDC ID token has expired.".to_owned()));
        }
    }

    if let Some(expected) = expected_nonce {
        let token_nonce = claims.get("nonce").and_then(Value::as_str).unwrap_or("");
        if token_nonce.is_empty() || !constant_time_eq(token_nonce.as_bytes(), expected.as_bytes()) {
            return Err(DynamicOAuthError::Provider("OIDC ID token nonce mismatch.".to_owned()));
        }
    }

    Ok(claims)
}

pub fn microsoft_xms_edov_verified(claims: &Value) -> bool {
    match claims.get("xms_edov") {
        Some(Value::Bool(v)) => *v,
        Some(Value::Number(n)) => n.as_u64() == Some(1),
        Some(Value::String(s)) => s.trim() == "1" || s.trim().eq_ignore_ascii_case("true"),
        _ => false,
    }
}

pub fn extract_microsoft_email(claims: &Value) -> Option<String> {
    for key in ["email", "preferred_username", "upn"] {
        if let Some(raw) = claims.get(key).and_then(Value::as_str) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && trimmed.contains('@') && !trimmed.contains("#EXT#") {
                return Some(trimmed.to_ascii_lowercase());
            }
        }
    }
    None
}

fn derive_tenant_and_account_type(provider: &Provider, raw: &Value) -> (Option<String>, Option<String>) {
    if *provider == Provider::MICROSOFT {
        let tid = clean_opt_str(raw.get("tid").and_then(Value::as_str));
        let account_type = tid.as_deref().map(|t| {
            if t.eq_ignore_ascii_case(MICROSOFT_CONSUMERS_TENANT) {
                "personal".to_owned()
            } else {
                "organization".to_owned()
            }
        });
        (tid, account_type)
    } else if *provider == Provider::GOOGLE {
        let hd = clean_opt_str(raw.get("hd").and_then(Value::as_str));
        let account_type = Some(if hd.is_some() {
            "workspace".to_owned()
        } else {
            "personal".to_owned()
        });
        (hd, account_type)
    } else if *provider == Provider::GITHUB {
        (None, Some("personal".to_owned()))
    } else {
        (None, None)
    }
}

fn validate_profile_policy(
    profile: &OAuthProfile,
    cfg: &EffectiveSocialProviderConfig,
) -> Result<(), SocialAuthOutcome> {
    if cfg.slug == "google" && !cfg.allowed_domains.is_empty() {
        let hd = profile.tenant_id.as_deref().map(str::trim).unwrap_or("");
        let allowed = !hd.is_empty() && cfg.allowed_domains.iter().any(|d| d.eq_ignore_ascii_case(hd));
        if !allowed {
            return Err(SocialAuthOutcome::DomainNotAllowed {
                domain: profile.tenant_id.clone(),
            });
        }
    }

    if cfg.slug == "microsoft" && !cfg.allowed_tenants.is_empty() {
        let tid = profile.tenant_id.as_deref().map(str::trim).unwrap_or("");
        let allowed = !tid.is_empty() && cfg.allowed_tenants.iter().any(|t| t.eq_ignore_ascii_case(tid));
        if !allowed {
            return Err(SocialAuthOutcome::TenantNotAllowed {
                tenant_id: profile.tenant_id.clone(),
            });
        }
    }

    Ok(())
}

pub async fn authenticate_social_profile(
    profile: &OAuthProfile,
    cfg: &EffectiveSocialProviderConfig,
) -> laravel::Result<SocialAuthOutcome> {
    if let Err(outcome) = validate_profile_policy(profile, cfg) {
        return Ok(outcome);
    }

    let slug = provider_name(&profile.provider);
    let now = laravel::now().timestamp();

    if let Some(mut linked_account) = UserSocialAccount::first_where(
        UserSocialAccount::provider.eq(slug) & UserSocialAccount::provider_user_id.eq(&profile.id),
    )
    .await?
    {
        let Some(mut user) = User::find(linked_account.user_id).await? else {
            return Ok(SocialAuthOutcome::MissingEmail);
        };
        if user.suspended_at.is_some() {
            return Ok(SocialAuthOutcome::Suspended);
        }

        let normalized_email = profile
            .email
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        update!(linked_account {
            tenant_id: profile.tenant_id.as_deref(),
            account_type: profile.account_type.as_deref(),
            email: normalized_email.as_deref(),
            email_verified: profile.email_verified,
            nickname: profile.nickname.as_deref(),
            avatar_url: profile.avatar_url.as_deref(),
            raw_profile: profile.raw_profile.clone(),
            last_login_at: Some(now),
        })
        .await?;

        sync_active_organization(&mut user).await?;
        return Ok(SocialAuthOutcome::Authenticated(Box::new(user)));
    }

    if let Some(mut legacy_user) =
        User::first_where(User::provider.eq(&profile.provider) & User::provider_id.eq(&profile.id)).await?
    {
        if legacy_user.suspended_at.is_some() {
            return Ok(SocialAuthOutcome::Suspended);
        }

        upsert_social_account(legacy_user.id, profile, now).await?;
        sync_active_organization(&mut legacy_user).await?;
        return Ok(SocialAuthOutcome::Authenticated(Box::new(legacy_user)));
    }

    let Some(raw_email) = profile.email.as_deref() else {
        return Ok(SocialAuthOutcome::MissingEmail);
    };
    let email = raw_email.trim().to_ascii_lowercase();
    if email.is_empty() {
        return Ok(SocialAuthOutcome::MissingEmail);
    }

    if !profile.email_verified {
        let is_microsoft_org =
            profile.provider == Provider::MICROSOFT && profile.account_type.as_deref() == Some("organization");
        if is_microsoft_org {
            tracing::warn!(
                tenant_id = ?profile.tenant_id,
                "Microsoft organization sign-in rejected because email is not verified (enable `xms_edov` optional claim in Entra ID or add the tenant ID to trusted_tenants)"
            );
        }
        return Ok(SocialAuthOutcome::UnverifiedEmail { is_microsoft_org });
    }

    if let Some(mut user) = User::first_where(User::email.eq(&email)).await? {
        if user.suspended_at.is_some() {
            return Ok(SocialAuthOutcome::Suspended);
        }
        if user.auth_source == "local" && user.is_super_admin {
            return Ok(SocialAuthOutcome::BreakGlassProtected);
        }

        if user.email_verified_at.is_none() {
            update!(user {
                password: None,
                email_verified_at: now,
            })
            .await?;
        }

        if user.provider.is_none() {
            update!(user {
                provider: &profile.provider,
                provider_id: &profile.id,
            })
            .await?;
        }

        upsert_social_account(user.id, profile, now).await?;
        sync_active_organization(&mut user).await?;
        return Ok(SocialAuthOutcome::Authenticated(Box::new(user)));
    }

    let settings = compasify_core::models::SystemSetting::find(1).await?;
    if let Some(ref s) = settings {
        if !s.allow_public_registration {
            return Ok(SocialAuthOutcome::RegistrationClosed);
        }
        if !s.is_signup_email_allowed(&email) {
            let domain = email.rsplit_once('@').map(|(_, d)| d.to_owned());
            return Ok(SocialAuthOutcome::DomainNotAllowed { domain });
        }
    }

    let default_timezone = settings
        .as_ref()
        .map(compasify_core::models::SystemSetting::normalized_default_timezone)
        .unwrap_or("UTC");
    let default_locale = settings
        .as_ref()
        .map(compasify_core::models::SystemSetting::normalized_default_locale)
        .unwrap_or("en");
    let default_theme = settings
        .as_ref()
        .map(compasify_core::models::SystemSetting::normalized_default_theme)
        .unwrap_or("system");
    let default_density = settings
        .as_ref()
        .map(compasify_core::models::SystemSetting::normalized_default_ui_density)
        .unwrap_or("comfortable");

    let display_name = profile
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&email)
        .to_owned();

    let user = create!(User {
        name: display_name,
        email,
        email_verified_at: now,
        provider: &profile.provider,
        provider_id: &profile.id,
        timezone: default_timezone,
        locale: default_locale,
        theme: default_theme,
        ui_density: default_density,
        auth_source: "social",
    })
    .await?;

    upsert_social_account(user.id, profile, now).await?;
    Ok(SocialAuthOutcome::Authenticated(Box::new(user)))
}

pub async fn link_social_profile_to_user(
    user: &mut User,
    profile: &OAuthProfile,
    cfg: &EffectiveSocialProviderConfig,
) -> laravel::Result<LinkSocialOutcome> {
    if let Err(outcome) = validate_profile_policy(profile, cfg) {
        return Ok(match outcome {
            SocialAuthOutcome::DomainNotAllowed { domain } => LinkSocialOutcome::DomainNotAllowed { domain },
            SocialAuthOutcome::TenantNotAllowed { tenant_id } => LinkSocialOutcome::TenantNotAllowed { tenant_id },
            _ => LinkSocialOutcome::AlreadyLinkedToAnotherUser,
        });
    }

    let slug = provider_name(&profile.provider);
    if let Some(existing) = UserSocialAccount::first_where(
        UserSocialAccount::provider.eq(slug) & UserSocialAccount::provider_user_id.eq(&profile.id),
    )
    .await?
        && existing.user_id != user.id
    {
        return Ok(LinkSocialOutcome::AlreadyLinkedToAnotherUser);
    }

    if let Some(legacy_other) = User::first_where(
        User::provider.eq(&profile.provider) & User::provider_id.eq(&profile.id) & User::id.ne(user.id),
    )
    .await?
    {
        let _ = legacy_other;
        return Ok(LinkSocialOutcome::AlreadyLinkedToAnotherUser);
    }

    // If the user already had a different external account for this provider, replace it cleanly.
    let same_provider_rows = UserSocialAccount::query()
        .filter(UserSocialAccount::user_id.eq(user.id) & UserSocialAccount::provider.eq(slug))
        .get()
        .await?;
    for row in same_provider_rows {
        if row.provider_user_id != profile.id {
            row.delete().await?;
        }
    }

    upsert_social_account(user.id, profile, laravel::now().timestamp()).await?;

    if user.provider.is_none() || user.provider.as_ref() == Some(&profile.provider) {
        update!(user {
            provider: &profile.provider,
            provider_id: &profile.id,
        })
        .await?;
    }

    Ok(LinkSocialOutcome::Linked)
}

pub async fn disconnect_social_account(
    user: &mut User,
    provider: &Provider,
) -> laravel::Result<DisconnectSocialOutcome> {
    let slug = provider_name(provider);
    let all_accounts = UserSocialAccount::query()
        .filter(UserSocialAccount::user_id.eq(user.id))
        .get()
        .await?;

    let matching: Vec<UserSocialAccount> = all_accounts.iter().filter(|a| a.provider == slug).cloned().collect();
    let legacy_matches = user.provider.as_ref() == Some(provider);

    if matching.is_empty() && !legacy_matches {
        return Ok(DisconnectSocialOutcome::NotConnected);
    }

    let remaining_after: Vec<&UserSocialAccount> = all_accounts.iter().filter(|a| a.provider != slug).collect();
    if user.password.is_none() && remaining_after.is_empty() {
        return Ok(DisconnectSocialOutcome::CannotRemoveLastAuthMethod);
    }

    for row in matching {
        row.delete().await?;
    }

    if legacy_matches {
        if let Some(next_primary) = remaining_after.first() {
            let next_provider = Provider::from(next_primary.provider.clone());
            update!(user {
                provider: Some(next_provider),
                provider_id: Some(next_primary.provider_user_id.as_str()),
            })
            .await?;
        } else {
            update!(user {
                provider: None::<Provider>,
                provider_id: None::<String>,
            })
            .await?;
        }
    }

    Ok(DisconnectSocialOutcome::Disconnected)
}

async fn upsert_social_account(
    user_id: u64,
    profile: &OAuthProfile,
    now: laravel::time::Timestamp,
) -> laravel::Result<()> {
    let slug = provider_name(&profile.provider);
    let normalized_email = profile
        .email
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    if let Some(mut existing) = UserSocialAccount::first_where(
        UserSocialAccount::provider.eq(slug) & UserSocialAccount::provider_user_id.eq(&profile.id),
    )
    .await?
    {
        update!(existing {
            tenant_id: profile.tenant_id.as_deref(),
            account_type: profile.account_type.as_deref(),
            email: normalized_email.as_deref(),
            email_verified: profile.email_verified,
            nickname: profile.nickname.as_deref(),
            avatar_url: profile.avatar_url.as_deref(),
            raw_profile: profile.raw_profile.clone(),
            last_login_at: Some(now),
        })
        .await?;
    } else {
        let raw_profile = if profile.raw_profile.is_null() {
            json!({})
        } else {
            profile.raw_profile.clone()
        };
        create!(UserSocialAccount {
            user_id,
            provider: slug,
            provider_user_id: &profile.id,
            tenant_id: profile.tenant_id.as_deref(),
            account_type: profile.account_type.as_deref(),
            email: normalized_email.as_deref(),
            email_verified: profile.email_verified,
            nickname: profile.nickname.as_deref(),
            avatar_url: profile.avatar_url.as_deref(),
            raw_profile,
            last_login_at: Some(now),
        })
        .await?;
    }

    Ok(())
}

/// Backward-compatible wrapper used by existing callers/tests.
pub async fn find_or_create_user(profile: &OAuthProfile) -> laravel::Result<Option<User>> {
    let config = laravel::config();
    let oauth_cfg = config.section::<OAuthConfig>();
    let policy_cfg = config.section::<SocialPolicyConfig>();
    let effective = load_effective_provider(&profile.provider, oauth_cfg, policy_cfg).await?;
    match authenticate_social_profile(profile, &effective).await? {
        SocialAuthOutcome::Authenticated(user) => Ok(Some(*user)),
        _ => Ok(None),
    }
}

pub fn normalize_string_list(items: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let trimmed = item.trim();
        if !trimmed.is_empty()
            && !out
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(trimmed))
        {
            out.push(trimmed.to_owned());
        }
    }
    out
}

pub fn split_csv_or_lines(raw: Option<&str>) -> Vec<String> {
    let Some(text) = raw else {
        return Vec::new();
    };
    let parts: Vec<String> = text
        .split([',', '\n', '\r'])
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    normalize_string_list(&parts)
}

fn non_empty(val: Option<&str>) -> Option<String> {
    val.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}

fn clean_opt_str(val: Option<&str>) -> Option<String> {
    non_empty(val)
}
