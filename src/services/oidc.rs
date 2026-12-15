use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use integration_sdk::{SdkError, SdkResult, SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy, constant_time_eq};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::services::app_secret_cipher;
use crate::models::OidcProvider;
use crate::services::oauth::{MICROSOFT_CONSUMERS_TENANT, extract_microsoft_email, microsoft_xms_edov_verified};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OidcDiscoveryDocument {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub jwks_uri: String,
    #[serde(default)]
    pub userinfo_endpoint: Option<String>,
    #[serde(default)]
    pub end_session_endpoint: Option<String>,
    #[serde(default)]
    pub scopes_supported: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OidcTokenResponse {
    pub access_token: Option<String>,
    pub id_token: Option<String>,
    pub token_type: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VerifiedOidcIdentity {
    pub sub: String,
    pub email: Option<String>,
    pub email_verified: bool,
    pub name: Option<String>,
    pub groups: Vec<String>,
    pub raw_claims: Value,
}

pub fn oidc_aad(organization_id: u64) -> Vec<u8> {
    format!("org:{organization_id}:oidc").into_bytes()
}

pub fn encrypt_client_secret(organization_id: u64, secret: &str) -> SdkResult<Option<String>> {
    if secret.trim().is_empty() {
        return Ok(None);
    }
    let cipher = app_secret_cipher()?;
    let aad = oidc_aad(organization_id);
    let envelope = cipher.encrypt_str(secret.trim(), &aad)?;
    Ok(Some(envelope))
}

pub fn decrypt_client_secret(organization_id: u64, ciphertext: Option<&str>) -> SdkResult<Option<String>> {
    let Some(envelope) = ciphertext.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let cipher = app_secret_cipher()?;
    let aad = oidc_aad(organization_id);
    let plain = cipher.decrypt_str(envelope, &aad)?;
    Ok(Some(plain))
}

pub fn tls_and_ssrf_for_provider(provider: &OidcProvider) -> (SelfHostedTlsConfig, SsrfPolicy) {
    (
        SelfHostedTlsConfig {
            custom_ca_pem: provider.custom_ca_pem.clone(),
            allow_insecure_tls: provider.allow_insecure_tls,
            timeout_secs: 15,
        },
        SsrfPolicy::new(provider.ssrf_allowlist.0.clone()),
    )
}

pub async fn fetch_discovery(provider: &OidcProvider) -> SdkResult<OidcDiscoveryDocument> {
    let (tls, ssrf) = tls_and_ssrf_for_provider(provider);
    let target = ssrf.validate_http_url_with_dns(&provider.discovery_url).await?;
    let client = SelfHostedHttpClient::build_client(&tls, Some(&target))?;

    let resp = client
        .get(&provider.discovery_url)
        .send()
        .await
        .map_err(|err| SdkError::Transport(format!("OIDC discovery request failed: {err}")))?;
    if !resp.status().is_success() {
        return Err(SdkError::Transport(format!(
            "OIDC discovery returned HTTP {}",
            resp.status().as_u16()
        )));
    }

    resp.json::<OidcDiscoveryDocument>()
        .await
        .map_err(|err| SdkError::Transport(format!("invalid OIDC discovery JSON: {err}")))
}

pub async fn fetch_jwks(provider: &OidcProvider, jwks_uri: &str) -> SdkResult<JwkSet> {
    let (tls, ssrf) = tls_and_ssrf_for_provider(provider);
    let target = ssrf.validate_http_url_with_dns(jwks_uri).await?;
    let client = SelfHostedHttpClient::build_client(&tls, Some(&target))?;

    let resp = client
        .get(jwks_uri)
        .send()
        .await
        .map_err(|err| SdkError::Transport(format!("OIDC JWKS request failed: {err}")))?;
    if !resp.status().is_success() {
        return Err(SdkError::Transport(format!(
            "OIDC JWKS endpoint returned HTTP {}",
            resp.status().as_u16()
        )));
    }

    resp.json::<JwkSet>()
        .await
        .map_err(|err| SdkError::Transport(format!("invalid OIDC JWKS JSON: {err}")))
}

pub async fn exchange_authorization_code(
    provider: &OidcProvider,
    token_endpoint: &str,
    code: &str,
    redirect_uri: &str,
    code_verifier: &str,
) -> SdkResult<OidcTokenResponse> {
    let (tls, ssrf) = tls_and_ssrf_for_provider(provider);
    let target = ssrf.validate_http_url_with_dns(token_endpoint).await?;
    let client = SelfHostedHttpClient::build_client(&tls, Some(&target))?;

    let client_secret = decrypt_client_secret(provider.organization_id, provider.client_secret_ciphertext.as_deref())?;
    let mut params: Vec<(&str, &str)> = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("client_id", &provider.client_id),
        ("code_verifier", code_verifier),
    ];
    if let Some(ref secret) = client_secret {
        params.push(("client_secret", secret.as_str()));
    }

    let resp = client
        .post(token_endpoint)
        .form(&params)
        .send()
        .await
        .map_err(|err| SdkError::Transport(format!("OIDC token exchange request failed: {err}")))?;
    if !resp.status().is_success() {
        return Err(SdkError::AuthFailed(format!(
            "OIDC token endpoint rejected code exchange with HTTP {}",
            resp.status().as_u16()
        )));
    }

    resp.json::<OidcTokenResponse>()
        .await
        .map_err(|err| SdkError::Transport(format!("invalid OIDC token JSON: {err}")))
}

pub async fn fetch_userinfo(provider: &OidcProvider, userinfo_endpoint: &str, access_token: &str) -> SdkResult<Value> {
    let (tls, ssrf) = tls_and_ssrf_for_provider(provider);
    let target = ssrf.validate_http_url_with_dns(userinfo_endpoint).await?;
    let client = SelfHostedHttpClient::build_client(&tls, Some(&target))?;

    let resp = client
        .get(userinfo_endpoint)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|err| SdkError::Transport(format!("OIDC userinfo request failed: {err}")))?;
    if !resp.status().is_success() {
        return Err(SdkError::Transport(format!(
            "OIDC userinfo returned HTTP {}",
            resp.status().as_u16()
        )));
    }

    resp.json::<Value>()
        .await
        .map_err(|err| SdkError::Transport(format!("invalid OIDC userinfo JSON: {err}")))
}

pub fn verify_id_token(
    id_token: &str,
    jwks: &JwkSet,
    expected_issuer: &str,
    expected_client_id: &str,
    expected_nonce: &str,
    group_claim: &str,
) -> SdkResult<VerifiedOidcIdentity> {
    verify_id_token_with_context(
        id_token,
        jwks,
        expected_issuer,
        expected_client_id,
        expected_nonce,
        group_claim,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn verify_id_token_with_context(
    id_token: &str,
    jwks: &JwkSet,
    expected_issuer: &str,
    expected_client_id: &str,
    expected_nonce: &str,
    group_claim: &str,
    provider_preset: Option<&str>,
    configured_issuer_url: Option<&str>,
) -> SdkResult<VerifiedOidcIdentity> {
    let header =
        decode_header(id_token).map_err(|err| SdkError::AuthFailed(format!("invalid ID token header: {err}")))?;

    if !matches!(
        header.alg,
        Algorithm::RS256
            | Algorithm::RS384
            | Algorithm::RS512
            | Algorithm::PS256
            | Algorithm::PS384
            | Algorithm::PS512
            | Algorithm::ES256
            | Algorithm::ES384
            | Algorithm::EdDSA
    ) {
        return Err(SdkError::AuthFailed(format!(
            "unsupported or insecure ID token signing algorithm '{:?}'",
            header.alg
        )));
    }

    let jwk = if let Some(ref kid) = header.kid {
        jwks.find(kid)
            .ok_or_else(|| SdkError::AuthFailed(format!("JWKS does not contain key id '{kid}'")))?
    } else if jwks.keys.len() == 1 {
        &jwks.keys[0]
    } else {
        return Err(SdkError::AuthFailed(
            "ID token missing 'kid' header with multiple JWKS keys".to_owned(),
        ));
    };

    let decoding_key = DecodingKey::from_jwk(jwk)
        .map_err(|err| SdkError::AuthFailed(format!("failed to construct decoding key from JWK: {err}")))?;

    let resolved_issuer = resolve_expected_issuer(id_token, expected_issuer)?;

    let mut validation = Validation::new(header.alg);
    validation.set_issuer(&[resolved_issuer.as_str()]);
    validation.set_audience(&[expected_client_id]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);

    let token_data = decode::<Value>(id_token, &decoding_key, &validation)
        .map_err(|err| SdkError::AuthFailed(format!("ID token signature/claims verification failed: {err}")))?;

    let claims = token_data.claims;
    let token_nonce = claims
        .get("nonce")
        .and_then(Value::as_str)
        .ok_or_else(|| SdkError::AuthFailed("ID token missing required nonce claim".to_owned()))?;
    if !constant_time_eq(token_nonce.as_bytes(), expected_nonce.as_bytes()) {
        return Err(SdkError::AuthFailed("ID token nonce mismatch".to_owned()));
    }

    let token_tid = claims
        .get("tid")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let pinned_entra_tenant = configured_issuer_url.and_then(extract_entra_single_tenant_from_issuer);
    if let Some(ref expected_tid) = pinned_entra_tenant {
        let Some(actual_tid) = token_tid else {
            return Err(SdkError::AuthFailed(
                "Entra ID token missing required `tid` claim".to_owned(),
            ));
        };
        if !actual_tid.eq_ignore_ascii_case(expected_tid) {
            return Err(SdkError::AuthFailed(
                "Entra ID token tenant does not match configured tenant".to_owned(),
            ));
        }
    }

    let sub = claims
        .get("sub")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| SdkError::AuthFailed("ID token missing sub claim".to_owned()))?
        .to_owned();

    let is_entra_id = provider_preset == Some("entra_id") || expected_issuer.contains("login.microsoftonline.com");
    let email = claims
        .get("email")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            if is_entra_id {
                extract_microsoft_email(&claims)
            } else {
                None
            }
        });
    let is_consumer_tid = token_tid.is_some_and(|t| t.eq_ignore_ascii_case(MICROSOFT_CONSUMERS_TENANT));
    let is_pinned_match = pinned_entra_tenant
        .as_deref()
        .is_some_and(|exp| token_tid.is_some_and(|t| t.eq_ignore_ascii_case(exp)));
    let email_verified = claims.get("email_verified").and_then(Value::as_bool).unwrap_or(false)
        || (is_entra_id
            && email.is_some()
            && (microsoft_xms_edov_verified(&claims) || is_consumer_tid || is_pinned_match));
    let name = claims
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let groups = extract_groups_from_claims(&claims, group_claim);

    Ok(VerifiedOidcIdentity {
        sub,
        email,
        email_verified,
        name,
        groups,
        raw_claims: claims,
    })
}

fn resolve_expected_issuer(id_token: &str, expected_issuer: &str) -> SdkResult<String> {
    if !expected_issuer.contains("{tenantid}") {
        return Ok(expected_issuer.to_owned());
    }

    let payload_b64 = id_token
        .split('.')
        .nth(1)
        .ok_or_else(|| SdkError::AuthFailed("invalid ID token format".to_owned()))?;
    let payload_bytes = URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|_| SdkError::AuthFailed("failed to decode ID token payload".to_owned()))?;
    let unverified_claims: Value = serde_json::from_slice(&payload_bytes)
        .map_err(|_| SdkError::AuthFailed("invalid ID token JSON payload".to_owned()))?;

    let tid = unverified_claims
        .get("tid")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .ok_or_else(|| SdkError::AuthFailed("ID token missing valid `tid` claim for multi-tenant issuer".to_owned()))?;

    Ok(expected_issuer.replace("{tenantid}", tid))
}

fn extract_entra_single_tenant_from_issuer(issuer_url: &str) -> Option<String> {
    let parsed = url::Url::parse(issuer_url.trim()).ok()?;
    if parsed.host_str() != Some("login.microsoftonline.com") {
        return None;
    }
    let seg = parsed.path_segments()?.next()?.trim();
    if seg.is_empty()
        || matches!(
            seg.to_ascii_lowercase().as_str(),
            "common" | "organizations" | "consumers" | "{tenantid}"
        )
    {
        return None;
    }
    Some(seg.to_owned())
}

pub fn extract_groups_from_claims(claims: &Value, group_claim: &str) -> Vec<String> {
    let claim_name = if group_claim.trim().is_empty() {
        "groups"
    } else {
        group_claim.trim()
    };

    let mut groups = Vec::new();
    if let Some(arr) = claims.get(claim_name).and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                groups.push(s.to_owned());
            }
        }
    } else if let Some(single) = claims.get(claim_name).and_then(Value::as_str) {
        for part in single.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            groups.push(part.to_owned());
        }
    }
    groups
}
