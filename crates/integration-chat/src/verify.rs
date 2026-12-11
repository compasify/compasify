use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use hmac::{Hmac, Mac};
use integration_sdk::constant_time_eq;
use serde_json::Value;
use sha2::Sha256;

use crate::types::ChatPlatform;

type HmacSha256 = Hmac<Sha256>;

/// Maximum allowed clock skew / replay window for Slack `X-Slack-Request-Timestamp` (5 minutes).
pub const SLACK_SIGNATURE_MAX_AGE_SECS: i64 = 300;

/// Case-insensitive HTTP header lookup returning a trimmed string slice.
pub fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
        .filter(|v| !v.is_empty())
}

/// Verifies a Slack request signature (`v0=<hex>`) and replay window (`|now - ts| <= 300`).
///
/// Fails closed if `signing_secret` is empty/whitespace, headers are missing/malformed,
/// timestamp is outside the 5-minute replay window, or HMAC verification fails.
pub fn verify_slack_signature(
    signing_secret: &str,
    timestamp_hdr: Option<&str>,
    signature_hdr: Option<&str>,
    body: &[u8],
    now_epoch_secs: i64,
) -> bool {
    let secret = signing_secret.trim();
    if secret.is_empty() {
        return false;
    }

    let Some(ts_str) = timestamp_hdr.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Ok(ts) = ts_str.parse::<i64>() else {
        return false;
    };
    if now_epoch_secs.abs_diff(ts) > SLACK_SIGNATURE_MAX_AGE_SECS as u64 {
        return false;
    }

    let Some(sig_hdr) = signature_hdr.map(str::trim) else {
        return false;
    };
    let Some(sig_hex) = sig_hdr.strip_prefix("v0=") else {
        return false;
    };
    let Ok(provided_bytes) = hex::decode(sig_hex) else {
        return false;
    };
    if provided_bytes.len() != 32 {
        return false;
    }

    let Ok(mut mac) = <HmacSha256 as hmac::KeyInit>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(b"v0:");
    mac.update(ts_str.as_bytes());
    mac.update(b":");
    mac.update(body);
    let expected = mac.finalize().into_bytes();

    constant_time_eq(expected.as_slice(), &provided_bytes)
}

/// Verifies a Microsoft Teams Outgoing Webhook HMAC-SHA256 `Authorization: HMAC <base64>` header.
///
/// Supports both base64-encoded 256-bit Teams security tokens and raw UTF-8 secrets.
/// Fails closed if `secret_b64_or_raw` is empty/whitespace or the header is missing/invalid.
pub fn verify_teams_hmac(secret_b64_or_raw: &str, auth_header: Option<&str>, body: &[u8]) -> bool {
    let secret_trimmed = secret_b64_or_raw.trim();
    if secret_trimmed.is_empty() {
        return false;
    }

    let Some(raw_auth) = auth_header.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };

    let sig_b64 = strip_prefix_ignore_ascii_case(raw_auth, "hmac ")
        .unwrap_or(raw_auth)
        .trim();
    let Ok(provided_bytes) = STANDARD.decode(sig_b64) else {
        return false;
    };
    if provided_bytes.len() != 32 {
        return false;
    }

    let mut matched = hmac_sha256_matches(secret_trimmed.as_bytes(), body, &provided_bytes);
    if let Ok(decoded_key) = STANDARD.decode(secret_trimmed)
        && !decoded_key.is_empty()
    {
        matched |= hmac_sha256_matches(&decoded_key, body, &provided_bytes);
    }
    matched
}

/// Verifies a Mattermost slash command / outgoing webhook token in constant time.
///
/// Checks `Authorization: Token <tok>` / `Bearer <tok>`, `X-Mattermost-Token`, JSON `token`,
/// and form-urlencoded `token`. Fails closed if `expected_token` is empty/whitespace.
pub fn verify_mattermost_token(expected_token: &str, headers: &[(String, String)], body: &[u8]) -> bool {
    let expected = expected_token.trim();
    if expected.is_empty() {
        return false;
    }

    if let Some(candidate) = extract_mattermost_token_from_headers(headers) {
        return constant_time_eq(expected.as_bytes(), candidate.as_bytes());
    }

    if let Some(candidate) = extract_mattermost_token_from_body(body) {
        return constant_time_eq(expected.as_bytes(), candidate.as_bytes());
    }

    false
}

/// Verifies a Discord interaction request using Ed25519 (`ed25519-dalek` v3 `verify_strict`).
///
/// Verifies `X-Signature-Ed25519` over `"{X-Signature-Timestamp}{body}"`.
/// Fails closed if `public_key_hex` is empty/invalid or required headers are missing.
pub fn verify_discord_ed25519(
    public_key_hex: &str,
    signature_hex: Option<&str>,
    timestamp_hdr: Option<&str>,
    body: &[u8],
) -> bool {
    let pk_hex = public_key_hex.trim();
    if pk_hex.is_empty() {
        return false;
    }

    let Some(sig_hex) = signature_hex.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Some(timestamp) = timestamp_hdr.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };

    let Ok(pk_vec) = hex::decode(pk_hex) else {
        return false;
    };
    let Ok(pk_arr) = <[u8; 32]>::try_from(pk_vec.as_slice()) else {
        return false;
    };
    let Ok(verifying_key) = VerifyingKey::from_bytes(&pk_arr) else {
        return false;
    };

    let Ok(sig_vec) = hex::decode(sig_hex) else {
        return false;
    };
    let Ok(sig_arr) = <[u8; 64]>::try_from(sig_vec.as_slice()) else {
        return false;
    };
    let signature = Signature::from_bytes(&sig_arr);

    let mut message = Vec::with_capacity(timestamp.len() + body.len());
    message.extend_from_slice(timestamp.as_bytes());
    message.extend_from_slice(body);

    verifying_key.verify_strict(&message, &signature).is_ok()
}

/// Convenience dispatcher verifying an inbound webhook request for any [`ChatPlatform`].
///
/// Always fails closed when the required signing secret / token / public key is absent or empty.
pub fn verify_platform_webhook(
    platform: ChatPlatform,
    signing_secret: Option<&str>,
    public_key_hex: Option<&str>,
    headers: &[(String, String)],
    body: &[u8],
    now_epoch_secs: i64,
) -> bool {
    match platform {
        ChatPlatform::Slack => verify_slack_signature(
            signing_secret.unwrap_or_default(),
            header_value(headers, "x-slack-request-timestamp"),
            header_value(headers, "x-slack-signature"),
            body,
            now_epoch_secs,
        ),
        ChatPlatform::MsTeams => verify_teams_hmac(
            signing_secret.unwrap_or_default(),
            header_value(headers, "authorization"),
            body,
        ),
        ChatPlatform::Mattermost => verify_mattermost_token(signing_secret.unwrap_or_default(), headers, body),
        ChatPlatform::Discord => verify_discord_ed25519(
            public_key_hex.unwrap_or_default(),
            header_value(headers, "x-signature-ed25519"),
            header_value(headers, "x-signature-timestamp"),
            body,
        ),
    }
}

fn hmac_sha256_matches(key: &[u8], body: &[u8], provided_bytes: &[u8]) -> bool {
    let Ok(mut mac) = <HmacSha256 as hmac::KeyInit>::new_from_slice(key) else {
        return false;
    };
    mac.update(body);
    let expected = mac.finalize().into_bytes();
    constant_time_eq(expected.as_slice(), provided_bytes)
}

fn strip_prefix_ignore_ascii_case<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    if input.len() >= prefix.len() && input[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&input[prefix.len()..])
    } else {
        None
    }
}

fn extract_mattermost_token_from_headers(headers: &[(String, String)]) -> Option<String> {
    if let Some(tok) = header_value(headers, "x-mattermost-token") {
        return Some(tok.to_owned());
    }
    if let Some(auth) = header_value(headers, "authorization") {
        if let Some(rest) = strip_prefix_ignore_ascii_case(auth, "token ") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
        if let Some(rest) = strip_prefix_ignore_ascii_case(auth, "bearer ") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

fn extract_mattermost_token_from_body(body: &[u8]) -> Option<String> {
    let trimmed = std::str::from_utf8(body).ok()?.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{')
        && let Ok(val) = serde_json::from_str::<Value>(trimmed)
    {
        return val
            .get("token")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
    }

    url::form_urlencoded::parse(trimmed.as_bytes())
        .find(|(k, _)| k == "token")
        .map(|(_, v)| v.trim().to_owned())
        .filter(|s| !s.is_empty())
}
