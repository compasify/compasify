use base64::{Engine as _, engine::general_purpose::STANDARD};
use integration_sdk::{
    constant_time_eq, generate_random_urlsafe_token, hash_secret_sha256, validate_scopes, verify_pkce_s256,
};
use laravel::db;
use laravel::db::Json as DbJson;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::models::{OauthAccessToken, OauthApp, OauthAuthorizationCode, Organization, User};

#[laravel::query]
pub struct AuthorizeQuery {
    #[default]
    pub client_id: String,
    #[default]
    pub redirect_uri: String,
    #[default]
    pub response_type: String,
    #[default]
    pub scope: String,
    pub state: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AuthorizeConsentInput {
    #[validate(required)]
    pub client_id: String,
    #[validate(required)]
    pub redirect_uri: String,
    #[validate(required)]
    pub scope: String,
    pub state: Option<String>,
    pub code_challenge: Option<String>,
    pub code_challenge_method: Option<String>,
    #[serde(default)]
    pub approve: Option<bool>,
    #[serde(default)]
    pub approved: Option<bool>,
    pub decision: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct TokenRequestBody {
    #[serde(default)]
    pub grant_type: String,
    pub code: Option<String>,
    pub redirect_uri: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub code_verifier: Option<String>,
    pub refresh_token: Option<String>,
}

#[derive(db::FromRow)]
struct ConsumedCodeRow {
    user_id: i64,
    redirect_uri: String,
    scopes: Value,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
}

#[derive(db::FromRow)]
struct RotatedTokenRow {
    user_id: i64,
    scopes: Value,
}

fn parse_scope_list(raw: &str) -> Vec<String> {
    raw.split_whitespace()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn validate_authorize_params(
    app: &OauthApp,
    redirect_uri: &str,
    scope_str: &str,
    code_challenge: Option<&str>,
    code_challenge_method: Option<&str>,
) -> laravel::Result<Vec<String>> {
    if !app.is_active {
        return Err(laravel::abort_with(403, "This OAuth application is disabled."));
    }
    if !app.redirect_uris.0.iter().any(|allowed| allowed == redirect_uri) {
        return Err(laravel::abort_with(
            400,
            "The redirect_uri does not match any registered callback URL.",
        ));
    }

    let requested = parse_scope_list(scope_str);
    let validated_scopes =
        validate_scopes(&requested, &app.allowed_scopes.0).map_err(|err| laravel::abort_with(400, err.to_string()))?;

    let challenge = code_challenge.map(str::trim).filter(|s| !s.is_empty());
    let method = code_challenge_method.map(str::trim).filter(|s| !s.is_empty());

    if !app.is_confidential {
        if challenge.is_none() || method != Some("S256") {
            return Err(laravel::abort_with(
                400,
                "Public OAuth clients must provide PKCE S256 code_challenge and code_challenge_method=S256.",
            ));
        }
    } else if challenge.is_some() && method != Some("S256") {
        return Err(laravel::abort_with(
            400,
            "Only PKCE S256 code_challenge_method is supported.",
        ));
    }

    Ok(validated_scopes)
}

pub async fn authorize(
    Authenticated(_user): Authenticated<User>,
    Query(query): Query<AuthorizeQuery>,
) -> laravel::Result<Page> {
    if query.response_type.trim() != "code" {
        return Err(laravel::abort_with(400, "Unsupported response_type; expected 'code'."));
    }

    let app = OauthApp::first_where(OauthApp::client_id.eq(query.client_id.trim()))
        .await?
        .ok_or_else(|| laravel::abort_with(400, "Unknown OAuth client_id."))?;

    let scopes = validate_authorize_params(
        &app,
        query.redirect_uri.trim(),
        &query.scope,
        query.code_challenge.as_deref(),
        query.code_challenge_method.as_deref(),
    )?;

    let org = Organization::find_or_fail(app.organization_id).await?;

    Ok(inertia::render(
        "Auth/OAuthConsent",
        props! {
            "app" => json!({
                "id": app.id,
                "name": app.name,
                "description": app.description,
                "client_id": app.client_id,
                "is_confidential": app.is_confidential,
            }),
            "organization" => json!({
                "id": org.id,
                "name": org.name,
                "slug": org.slug,
            }),
            "redirectUri" => query.redirect_uri.trim(),
            "scopes" => scopes.clone(),
            "scope" => scopes.join(" "),
            "state" => query.state,
            "codeChallenge" => query.code_challenge,
            "codeChallengeMethod" => query.code_challenge_method,
        },
    ))
}

fn external_oauth_redirect(request: &Request, target: String) -> laravel::Result<Response> {
    if request.header("X-Inertia").is_some() {
        inertia::location(target).map(IntoResponse::into_response)
    } else {
        Ok(Redirect::to(target).into_response())
    }
}

pub async fn approve(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<AuthorizeConsentInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let app = OauthApp::first_where(OauthApp::client_id.eq(form.client_id.trim()))
        .await?
        .ok_or_else(|| laravel::abort_with(400, "Unknown OAuth client_id."))?;

    let scopes = validate_authorize_params(
        &app,
        form.redirect_uri.trim(),
        &form.scope,
        form.code_challenge.as_deref(),
        form.code_challenge_method.as_deref(),
    )?;

    let mut redirect_target = url::Url::parse(form.redirect_uri.trim())
        .map_err(|err| laravel::abort_with(400, format!("Invalid redirect_uri: {err}")))?;

    let is_approved = form.approve.or(form.approved).unwrap_or_else(|| {
        form.decision
            .as_deref()
            .is_some_and(|d| d.eq_ignore_ascii_case("approve"))
    });

    if !is_approved {
        {
            let mut pairs = redirect_target.query_pairs_mut();
            pairs.append_pair("error", "access_denied");
            if let Some(ref st) = form.state
                && !st.trim().is_empty()
            {
                pairs.append_pair("state", st.trim());
            }
        }
        return external_oauth_redirect(&request, redirect_target.to_string());
    }

    let raw_code = format!("jc_code_{}", generate_random_urlsafe_token(32));
    let code_hash = hash_secret_sha256(&raw_code);
    let expires_at = laravel::now().plus(10.minutes()).timestamp();

    create!(OauthAuthorizationCode {
        oauth_app_id: app.id,
        user_id: user.id,
        code_hash: &code_hash,
        redirect_uri: form.redirect_uri.trim(),
        scopes: DbJson(scopes),
        code_challenge: form.code_challenge.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        code_challenge_method: form
            .code_challenge_method
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        expires_at,
        created_at: laravel::now(),
    })
    .await?;

    {
        let mut pairs = redirect_target.query_pairs_mut();
        pairs.append_pair("code", &raw_code);
        if let Some(ref st) = form.state
            && !st.trim().is_empty()
        {
            pairs.append_pair("state", st.trim());
        }
    }

    external_oauth_redirect(&request, redirect_target.to_string())
}

fn oauth_error(status: StatusCode, error: &str, description: &str) -> Response {
    (
        status,
        Json(json!({
            "error": error,
            "error_description": description,
        })),
    )
        .into_response()
}

fn extract_basic_credentials(request: &Request) -> Option<(String, String)> {
    let header = request.header("authorization")?;
    let encoded = header
        .strip_prefix("Basic ")
        .or_else(|| header.strip_prefix("basic "))?;
    let decoded = STANDARD.decode(encoded.trim()).ok()?;
    let text = String::from_utf8(decoded).ok()?;
    let (cid, sec) = text.split_once(':')?;
    Some((cid.to_owned(), sec.to_owned()))
}

pub async fn token(request: Request) -> laravel::Result<Response> {
    let basic_creds = extract_basic_credentials(&request);
    let parsed: TokenRequestBody = match request.parse::<TokenRequestBody>() {
        Ok(b) => b,
        Err(_) => {
            return Ok(oauth_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "Malformed OAuth token request payload.",
            ));
        }
    };

    let client_id = parsed
        .client_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| basic_creds.as_ref().map(|(id, _)| id.as_str()));
    let client_secret = parsed
        .client_secret
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| basic_creds.as_ref().map(|(_, sec)| sec.as_str()));

    let Some(cid) = client_id else {
        return Ok(oauth_error(
            StatusCode::UNAUTHORIZED,
            "invalid_client",
            "Missing client_id.",
        ));
    };

    let Some(app) = OauthApp::first_where(OauthApp::client_id.eq(cid)).await? else {
        return Ok(oauth_error(
            StatusCode::UNAUTHORIZED,
            "invalid_client",
            "Unknown client_id.",
        ));
    };

    if !app.is_active {
        return Ok(oauth_error(
            StatusCode::UNAUTHORIZED,
            "invalid_client",
            "OAuth application is inactive.",
        ));
    }

    if app.is_confidential {
        let Some(secret) = client_secret else {
            return Ok(oauth_error(
                StatusCode::UNAUTHORIZED,
                "invalid_client",
                "Missing client_secret for confidential client.",
            ));
        };
        let presented_hash = hash_secret_sha256(secret);
        if !constant_time_eq(presented_hash.as_bytes(), app.client_secret_hash.as_bytes()) {
            return Ok(oauth_error(
                StatusCode::UNAUTHORIZED,
                "invalid_client",
                "Invalid client credentials.",
            ));
        }
    }

    match parsed.grant_type.trim() {
        "authorization_code" => {
            let Some(code) = parsed.code.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                return Ok(oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    "Missing authorization code.",
                ));
            };
            let Some(redirect_uri) = parsed.redirect_uri.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                return Ok(oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    "Missing redirect_uri.",
                ));
            };

            let code_hash = hash_secret_sha256(code);
            let now_ts: Timestamp = laravel::now().into();
            let app_id = app.id as i64;

            let consumed = db::query!(
                "UPDATE oauth_authorization_codes
                 SET used_at = {now_ts}
                 WHERE code_hash = {code_hash}
                   AND oauth_app_id = {app_id}
                   AND used_at IS NULL
                   AND expires_at > {now_ts}
                 RETURNING user_id, redirect_uri, scopes, code_challenge, code_challenge_method"
            )
            .update_returning_as::<ConsumedCodeRow>()
            .await?;

            let Some(row) = consumed else {
                return Ok(oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_grant",
                    "Authorization code is invalid, expired, or already used.",
                ));
            };

            if row.redirect_uri != redirect_uri {
                return Ok(oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_grant",
                    "redirect_uri does not match authorization request.",
                ));
            }

            if let Some(ref challenge) = row.code_challenge {
                let verifier = parsed.code_verifier.as_deref().unwrap_or("");
                if row.code_challenge_method.as_deref() != Some("S256") || !verify_pkce_s256(verifier, challenge) {
                    return Ok(oauth_error(
                        StatusCode::BAD_REQUEST,
                        "invalid_grant",
                        "PKCE code_verifier verification failed.",
                    ));
                }
            } else if !app.is_confidential {
                return Ok(oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_grant",
                    "PKCE is mandatory for public clients.",
                ));
            }

            let user_id = row.user_id as u64;
            let Some(user) = User::find(user_id).await? else {
                return Ok(oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "User not found."));
            };
            if user.suspended_at.is_some() {
                return Ok(oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_grant",
                    "User account is suspended.",
                ));
            }

            let scopes: Vec<String> = serde_json::from_value(row.scopes).unwrap_or_default();
            let raw_access = format!("jco_{}", generate_random_urlsafe_token(32));
            let access_hash = hash_secret_sha256(&raw_access);
            let expires_at = laravel::now().plus(1.hour()).timestamp();

            let has_offline = scopes.iter().any(|s| s == "offline_access");
            let (raw_refresh, refresh_hash, refresh_expires_at) = if has_offline {
                let rt = format!("jcr_{}", generate_random_urlsafe_token(32));
                let rt_hash = hash_secret_sha256(&rt);
                let rt_exp = laravel::now().plus(30.days()).timestamp();
                (Some(rt), Some(rt_hash), Some(rt_exp))
            } else {
                (None, None, None)
            };

            create!(OauthAccessToken {
                oauth_app_id: app.id,
                user_id,
                access_token_hash: &access_hash,
                refresh_token_hash: refresh_hash.as_deref(),
                scopes: DbJson(scopes.clone()),
                expires_at,
                refresh_expires_at,
            })
            .await?;

            let mut resp = json!({
                "access_token": raw_access,
                "token_type": "Bearer",
                "expires_in": 3600,
                "scope": scopes.join(" "),
            });
            if let Some(rt) = raw_refresh {
                resp["refresh_token"] = json!(rt);
            }

            Ok(Json(resp).into_response())
        }
        "refresh_token" => {
            let Some(rt) = parsed.refresh_token.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                return Ok(oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    "Missing refresh_token.",
                ));
            };

            let old_rt_hash = hash_secret_sha256(rt);
            let new_access = format!("jco_{}", generate_random_urlsafe_token(32));
            let new_access_hash = hash_secret_sha256(&new_access);
            let new_refresh = format!("jcr_{}", generate_random_urlsafe_token(32));
            let new_refresh_hash = hash_secret_sha256(&new_refresh);
            let now_ts: Timestamp = laravel::now().into();
            let new_expires_at = laravel::now().plus(1.hour()).timestamp();
            let new_refresh_expires_at = laravel::now().plus(30.days()).timestamp();
            let app_id = app.id as i64;

            let rotated = db::query!(
                "UPDATE oauth_access_tokens
                 SET access_token_hash = {new_access_hash},
                     refresh_token_hash = {new_refresh_hash},
                     expires_at = {new_expires_at},
                     refresh_expires_at = {new_refresh_expires_at},
                     updated_at = {now_ts}
                 WHERE refresh_token_hash = {old_rt_hash}
                   AND oauth_app_id = {app_id}
                   AND revoked_at IS NULL
                   AND refresh_expires_at IS NOT NULL
                   AND refresh_expires_at > {now_ts}
                 RETURNING user_id, scopes"
            )
            .update_returning_as::<RotatedTokenRow>()
            .await?;

            let Some(row) = rotated else {
                return Ok(oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_grant",
                    "Refresh token is invalid, expired, revoked, or already rotated.",
                ));
            };

            let Some(user) = User::find(row.user_id as u64).await? else {
                return Ok(oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "User not found."));
            };
            if user.suspended_at.is_some() {
                db::query!(
                    "UPDATE oauth_access_tokens SET revoked_at = {now_ts} WHERE access_token_hash = {new_access_hash}"
                )
                .update()
                .await?;
                return Ok(oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_grant",
                    "User account is suspended.",
                ));
            }

            let scopes: Vec<String> = serde_json::from_value(row.scopes).unwrap_or_default();
            Ok(Json(json!({
                "access_token": new_access,
                "token_type": "Bearer",
                "expires_in": 3600,
                "scope": scopes.join(" "),
                "refresh_token": new_refresh,
            }))
            .into_response())
        }
        _ => Ok(oauth_error(
            StatusCode::BAD_REQUEST,
            "unsupported_grant_type",
            "Only authorization_code and refresh_token grant types are supported.",
        )),
    }
}
