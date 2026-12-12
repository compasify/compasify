use std::time::{SystemTime, UNIX_EPOCH};

use integration_sdk::constant_time_eq;
use rand::Rng;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::config::services::app_secret_cipher;
use crate::models::{Organization, OrganizationMember, User};

pub const TOTP_DIGITS: u32 = 6;
pub const TOTP_PERIOD_SECS: u64 = 30;
pub const TOTP_WINDOW_STEPS: u64 = 1;
pub const RECOVERY_CODE_COUNT: usize = 8;

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
const RECOVERY_ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

#[derive(Debug, Error)]
pub enum TwoFactorError {
    #[error("invalid base32 secret: {0}")]
    InvalidSecret(String),
}

pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn generate_secret() -> String {
    let mut bytes = [0u8; 20];
    rand::rng().fill_bytes(&mut bytes);
    base32_encode(&bytes)
}

pub fn encrypt_secret(user_id: u64, secret_base32: &str) -> laravel::Result<String> {
    let cipher = app_secret_cipher().map_err(|err| laravel::Error::msg(err.to_string()))?;
    let aad = secret_aad(user_id);
    cipher
        .encrypt_str(secret_base32, aad.as_bytes())
        .map_err(|err| laravel::Error::msg(err.to_string()))
}

pub fn decrypt_secret(user_id: u64, envelope: &str) -> laravel::Result<String> {
    let cipher = app_secret_cipher().map_err(|err| laravel::Error::msg(err.to_string()))?;
    let aad = secret_aad(user_id);
    cipher
        .decrypt_str(envelope, aad.as_bytes())
        .map_err(|err| laravel::Error::msg(err.to_string()))
}

fn secret_aad(user_id: u64) -> String {
    format!("user:{user_id}:two_factor_secret")
}

pub fn build_otpauth_uri(issuer: &str, account_email: &str, secret_base32: &str) -> String {
    let clean_issuer = issuer.trim();
    let label_issuer = percent_encode_component(clean_issuer);
    let label_account = percent_encode_component(account_email.trim());
    let query_issuer = url::form_urlencoded::byte_serialize(clean_issuer.as_bytes()).collect::<String>();
    let secret_clean = secret_base32.trim().to_ascii_uppercase();

    format!(
        "otpauth://totp/{label_issuer}:{label_account}?secret={secret_clean}&issuer={query_issuer}&algorithm=SHA1&digits={TOTP_DIGITS}&period={TOTP_PERIOD_SECS}"
    )
}

pub fn totp_code_at(secret_base32: &str, unix_secs: u64) -> Result<String, TwoFactorError> {
    let key = base32_decode(secret_base32)?;
    let counter = unix_secs / TOTP_PERIOD_SECS;
    Ok(hotp_sha1(&key, counter, TOTP_DIGITS))
}

pub fn verify_totp_code(secret_base32: &str, candidate: &str, unix_secs: u64) -> Result<bool, TwoFactorError> {
    let normalized: String = candidate.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    if normalized.len() != TOTP_DIGITS as usize || !normalized.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(false);
    }

    let key = base32_decode(secret_base32)?;
    let step = unix_secs / TOTP_PERIOD_SECS;
    let start = step.saturating_sub(TOTP_WINDOW_STEPS);
    let end = step.saturating_add(TOTP_WINDOW_STEPS);

    let mut matched = false;
    for counter in start..=end {
        let expected = hotp_sha1(&key, counter, TOTP_DIGITS);
        if constant_time_eq(expected.as_bytes(), normalized.as_bytes()) {
            matched = true;
        }
    }

    Ok(matched)
}

pub fn generate_recovery_codes() -> (Vec<String>, Vec<String>) {
    let mut rng = rand::rng();
    let mut plaintext = Vec::with_capacity(RECOVERY_CODE_COUNT);
    let mut hashed = Vec::with_capacity(RECOVERY_CODE_COUNT);

    for _ in 0..RECOVERY_CODE_COUNT {
        let mut raw = [0u8; 10];
        rng.fill_bytes(&mut raw);
        let mut code = String::with_capacity(11);
        for (idx, byte) in raw.iter().enumerate() {
            if idx == 5 {
                code.push('-');
            }
            let ch = RECOVERY_ALPHABET[(*byte as usize) % RECOVERY_ALPHABET.len()] as char;
            code.push(ch);
        }
        hashed.push(hash_recovery_code(&code));
        plaintext.push(code);
    }

    (plaintext, hashed)
}

pub fn hash_recovery_code(code: &str) -> String {
    let normalized: String = code
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let mut hasher = Sha256::new();
    hasher.update(b"compasify-recovery-v1:");
    hasher.update(normalized.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn consume_recovery_code(stored_hashes: &[String], candidate: &str) -> Option<Vec<String>> {
    let normalized_len = candidate
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .count();
    if normalized_len < 6 {
        return None;
    }

    let candidate_hash = hash_recovery_code(candidate);
    let mut matched_index = None;
    for (idx, stored) in stored_hashes.iter().enumerate() {
        if constant_time_eq(stored.as_bytes(), candidate_hash.as_bytes()) {
            matched_index = Some(idx);
        }
    }

    let idx = matched_index?;
    let mut remaining = Vec::with_capacity(stored_hashes.len().saturating_sub(1));
    for (i, stored) in stored_hashes.iter().enumerate() {
        if i != idx {
            remaining.push(stored.clone());
        }
    }
    Some(remaining)
}

pub fn mask_email(email: &str) -> String {
    let Some((local, domain)) = email.split_once('@') else {
        return "***".to_owned();
    };
    let mut chars = local.chars();
    let first = chars.next().map(|c| c.to_string()).unwrap_or_default();
    if local.chars().count() <= 2 {
        format!("{first}***@{domain}")
    } else {
        let last = local.chars().last().map(|c| c.to_string()).unwrap_or_default();
        format!("{first}***{last}@{domain}")
    }
}

pub async fn user_org_requires_two_factor(user: &User) -> laravel::Result<bool> {
    let org_ids: Vec<u64> = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .pluck(OrganizationMember::organization_id)
        .await?;
    if org_ids.is_empty() {
        return Ok(false);
    }

    Organization::query()
        .filter(Organization::id.is_in(org_ids) & Organization::require_two_factor.eq(true))
        .exists()
        .await
}

pub async fn user_requires_two_factor_setup(user: &User) -> laravel::Result<bool> {
    if user.has_two_factor_enabled() {
        return Ok(false);
    }
    user_org_requires_two_factor(user).await
}

pub fn base32_encode(input: &[u8]) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity((input.len() * 8).div_ceil(5));
    let mut buffer: u32 = 0;
    let mut bits_left: u32 = 0;

    for &byte in input {
        buffer = (buffer << 8) | u32::from(byte);
        bits_left += 8;
        while bits_left >= 5 {
            bits_left -= 5;
            let idx = ((buffer >> bits_left) & 0x1F) as usize;
            out.push(BASE32_ALPHABET[idx] as char);
        }
    }

    if bits_left > 0 {
        let idx = ((buffer << (5 - bits_left)) & 0x1F) as usize;
        out.push(BASE32_ALPHABET[idx] as char);
    }

    out
}

pub fn base32_decode(input: &str) -> Result<Vec<u8>, TwoFactorError> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits_left: u32 = 0;

    for ch in input.chars() {
        if ch.is_whitespace() || ch == '-' || ch == '=' {
            continue;
        }
        let val: u32 = match ch.to_ascii_uppercase() {
            'A'..='Z' => (ch.to_ascii_uppercase() as u32) - ('A' as u32),
            '2'..='7' => (ch as u32) - ('2' as u32) + 26,
            other => {
                return Err(TwoFactorError::InvalidSecret(format!(
                    "unexpected character '{other}'"
                )));
            }
        };

        buffer = (buffer << 5) | val;
        bits_left += 5;
        if bits_left >= 8 {
            bits_left -= 8;
            out.push(((buffer >> bits_left) & 0xFF) as u8);
        }
    }

    if out.is_empty() {
        return Err(TwoFactorError::InvalidSecret("secret is empty".to_owned()));
    }

    Ok(out)
}

fn hotp_sha1(key: &[u8], counter: u64, digits: u32) -> String {
    let mac = hmac_sha1(key, &counter.to_be_bytes());
    let offset = (mac[19] & 0x0F) as usize;
    let binary = ((u32::from(mac[offset]) & 0x7F) << 24)
        | (u32::from(mac[offset + 1]) << 16)
        | (u32::from(mac[offset + 2]) << 8)
        | u32::from(mac[offset + 3]);
    let modulo = 10u32.pow(digits);
    let otp = binary % modulo;
    format!("{otp:0width$}", width = digits as usize)
}

fn hmac_sha1(key: &[u8], message: &[u8]) -> [u8; 20] {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = sha1_digest(key);
        key_block[..20].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5Cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut inner_input = Vec::with_capacity(BLOCK_SIZE + message.len());
    inner_input.extend_from_slice(&ipad);
    inner_input.extend_from_slice(message);
    let inner_hash = sha1_digest(&inner_input);

    let mut outer_input = [0u8; BLOCK_SIZE + 20];
    outer_input[..BLOCK_SIZE].copy_from_slice(&opad);
    outer_input[BLOCK_SIZE..].copy_from_slice(&inner_hash);
    sha1_digest(&outer_input)
}

/// Pure Rust RFC 3174 SHA-1 used exclusively for RFC 6238 TOTP HMAC-SHA1 compatibility.
fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let offset = i * 4;
            *word = u32::from_be_bytes([chunk[offset], chunk[offset + 1], chunk[offset + 2], chunk[offset + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = [0u8; 20];
    out[0..4].copy_from_slice(&h0.to_be_bytes());
    out[4..8].copy_from_slice(&h1.to_be_bytes());
    out[8..12].copy_from_slice(&h2.to_be_bytes());
    out[12..16].copy_from_slice(&h3.to_be_bytes());
    out[16..20].copy_from_slice(&h4.to_be_bytes());
    out
}

fn percent_encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc4648_base32_roundtrip() {
        assert_eq!(base32_encode(b"foobar"), "MZXW6YTBOI");
        assert_eq!(base32_decode("MZXW6YTBOI").unwrap(), b"foobar");
        assert_eq!(base32_decode("mzxw-6ytb-oi==").unwrap(), b"foobar");
    }

    #[test]
    fn rfc4226_hotp_and_rfc6238_totp_sha1_vectors() {
        let key = b"12345678901234567890";
        let secret = base32_encode(key);

        // RFC 4226 Appendix D HOTP 6-digit vectors
        assert_eq!(hotp_sha1(key, 0, 6), "755224");
        assert_eq!(hotp_sha1(key, 1, 6), "287082");
        assert_eq!(hotp_sha1(key, 2, 6), "359152");
        assert_eq!(hotp_sha1(key, 3, 6), "969429");

        // RFC 6238 Appendix B TOTP SHA-1 vectors (last 6 digits of 8-digit vectors)
        assert_eq!(totp_code_at(&secret, 59).unwrap(), "287082");
        assert_eq!(totp_code_at(&secret, 1_111_111_109).unwrap(), "081804");
        assert_eq!(totp_code_at(&secret, 1_111_111_111).unwrap(), "050471");
        assert_eq!(totp_code_at(&secret, 1_234_567_890).unwrap(), "005924");

        // Window +/- 1 step verification
        let prev_code = totp_code_at(&secret, 1_234_567_890 - 30).unwrap();
        let next_code = totp_code_at(&secret, 1_234_567_890 + 30).unwrap();
        let old_code = totp_code_at(&secret, 1_234_567_890 - 90).unwrap();
        assert!(verify_totp_code(&secret, &prev_code, 1_234_567_890).unwrap());
        assert!(verify_totp_code(&secret, &next_code, 1_234_567_890).unwrap());
        assert!(!verify_totp_code(&secret, &old_code, 1_234_567_890).unwrap());
    }

    #[test]
    fn recovery_codes_are_single_use_and_format_insensitive() {
        let (codes, hashes) = generate_recovery_codes();
        assert_eq!(codes.len(), RECOVERY_CODE_COUNT);
        assert_eq!(hashes.len(), RECOVERY_CODE_COUNT);

        let first = codes[0].to_lowercase().replace('-', " ");
        let remaining = consume_recovery_code(&hashes, &first).expect("valid code consumed");
        assert_eq!(remaining.len(), RECOVERY_CODE_COUNT - 1);
        assert!(consume_recovery_code(&remaining, &codes[0]).is_none());
    }
}
