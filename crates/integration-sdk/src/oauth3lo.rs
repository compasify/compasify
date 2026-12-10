use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::Rng;
use sha2::{Digest, Sha256};

use crate::error::{SdkError, SdkResult};

/// Canonical OAuth 2.0 3-legged (3LO) scopes supported by Compasify.
pub const OAUTH_SCOPES: &[&str] = &[
    "read:user",
    "read:projects",
    "write:projects",
    "read:issues",
    "write:issues",
    "offline_access",
];

/// Validates that `requested` scopes are non-empty, known in `OAUTH_SCOPES`, and permitted by `allowed`.
///
/// Preserves the order of first appearance while deduplicating repeated scopes.
pub fn validate_scopes(requested: &[String], allowed: &[String]) -> SdkResult<Vec<String>> {
    if requested.is_empty() {
        return Err(SdkError::InvalidConfig(
            "at least one OAuth scope must be requested".to_owned(),
        ));
    }

    let mut validated = Vec::with_capacity(requested.len());
    for raw in requested {
        let scope = raw.trim();
        if scope.is_empty() {
            return Err(SdkError::InvalidConfig("OAuth scope cannot be empty".to_owned()));
        }
        if !OAUTH_SCOPES.contains(&scope) {
            return Err(SdkError::InvalidConfig(format!("unsupported OAuth scope '{scope}'")));
        }
        if !allowed.iter().any(|candidate| candidate.trim() == scope) {
            return Err(SdkError::AuthFailed(format!(
                "OAuth app is not permitted to request scope '{scope}'"
            )));
        }
        if !validated.iter().any(|existing: &String| existing == scope) {
            validated.push(scope.to_owned());
        }
    }

    Ok(validated)
}

/// Verifies an RFC 7636 PKCE `S256` `code_verifier` against `code_challenge` in constant time.
///
/// RFC 7636 requires `code_verifier` length in `[43, 128]` using unreserved URI characters
/// (`ALPHA / DIGIT / "-" / "." / "_" / "~"`).
pub fn verify_pkce_s256(code_verifier: &str, code_challenge: &str) -> bool {
    if !is_valid_pkce_verifier(code_verifier) || code_challenge.is_empty() {
        return false;
    }

    let digest = Sha256::digest(code_verifier.as_bytes());
    let computed = URL_SAFE_NO_PAD.encode(digest);
    constant_time_eq(computed.as_bytes(), code_challenge.as_bytes())
}

/// Computes the lowercase hex SHA-256 hash of a token or client secret.
pub fn hash_secret_sha256(secret: &str) -> String {
    let digest = Sha256::digest(secret.as_bytes());
    hex::encode(digest)
}

/// Constant-time byte-slice comparison (does not short-circuit on content differences).
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&lhs, &rhs) in a.iter().zip(b.iter()) {
        diff |= lhs ^ rhs;
    }
    diff == 0
}

/// Generates a URL-safe base64 (no padding) cryptographically random token of `byte_len` random bytes.
pub fn generate_random_urlsafe_token(byte_len: usize) -> String {
    let mut buf = vec![0_u8; byte_len.max(16)];
    rand::rng().fill_bytes(&mut buf);
    URL_SAFE_NO_PAD.encode(&buf)
}

/// Generates a fresh RFC 7636 PKCE `(code_verifier, code_challenge)` pair using `S256`.
pub fn generate_pkce_s256_pair() -> (String, String) {
    let verifier = generate_random_urlsafe_token(32);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

fn is_valid_pkce_verifier(verifier: &str) -> bool {
    let len = verifier.len();
    if !(43..=128).contains(&len) {
        return false;
    }
    verifier
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
}
