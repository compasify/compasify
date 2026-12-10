use std::collections::HashMap;
use std::fmt;
use std::ops::Deref;

use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, Generate, Key, KeyInit, Payload},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use hmac::{Hmac, KeyInit as HmacKeyInit, Mac};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::Sha256;

use crate::error::{SdkError, SdkResult};

type HmacSha256 = Hmac<Sha256>;

const HKDF_SALT: &[u8] = b"compasify-integration-sdk-salt";
const HKDF_INFO: &[u8] = b"compasify-integration-secrets-v1";
const ENVELOPE_PREFIX: &str = "v1:";
const NONCE_LEN: usize = 12;
const GCM_TAG_LEN: usize = 16;

/// AES-256-GCM cipher with a 256-bit key derived from `APP_KEY` via RFC 5869 HKDF-SHA256.
#[derive(Clone)]
pub struct SecretCipher {
    key: [u8; 32],
}

impl fmt::Debug for SecretCipher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SecretCipher").field("key", &"[REDACTED]").finish()
    }
}

impl SecretCipher {
    /// Derives an encryption key from an `APP_KEY` (`base64:<b64>` or UTF-8 string).
    pub fn from_app_key(app_key: &str) -> SdkResult<Self> {
        let trimmed = app_key.trim();
        if trimmed.is_empty() {
            return Err(SdkError::CryptoError(
                "APP_KEY cannot be empty for SecretCipher".to_owned(),
            ));
        }

        let ikm: Vec<u8> = if let Some(b64) = trimmed.strip_prefix("base64:") {
            let decoded = STANDARD
                .decode(b64.trim())
                .map_err(|err| SdkError::CryptoError(format!("invalid base64 APP_KEY payload: {err}")))?;
            if decoded.is_empty() {
                return Err(SdkError::CryptoError(
                    "decoded base64 APP_KEY cannot be empty".to_owned(),
                ));
            }
            decoded
        } else {
            trimmed.as_bytes().to_vec()
        };

        let key = hkdf_sha256_32(&ikm, HKDF_SALT, HKDF_INFO)?;
        Ok(Self { key })
    }

    /// Encrypts `plaintext` with AES-256-GCM bound to `aad` and returns a `"v1:..."` envelope.
    pub fn encrypt_str(&self, plaintext: &str, aad: &[u8]) -> SdkResult<String> {
        let key = Key::<Aes256Gcm>::from(self.key);
        let cipher = Aes256Gcm::new(&key);
        let nonce = Nonce::generate();
        let ciphertext = cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext.as_bytes(),
                    aad,
                },
            )
            .map_err(|err| SdkError::CryptoError(format!("AES-256-GCM encryption failed: {err}")))?;

        let mut combined = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        combined.extend_from_slice(nonce.as_slice());
        combined.extend_from_slice(&ciphertext);

        Ok(format!("{ENVELOPE_PREFIX}{}", STANDARD.encode(combined)))
    }

    /// Decrypts a `"v1:..."` AES-256-GCM envelope verifying `aad`.
    pub fn decrypt_str(&self, envelope: &str, aad: &[u8]) -> SdkResult<String> {
        let encoded = envelope
            .strip_prefix(ENVELOPE_PREFIX)
            .ok_or_else(|| SdkError::CryptoError("unsupported or missing secret envelope version prefix".to_owned()))?;
        let raw = STANDARD
            .decode(encoded.trim())
            .map_err(|err| SdkError::CryptoError(format!("invalid secret base64 payload: {err}")))?;

        if raw.len() < NONCE_LEN + GCM_TAG_LEN {
            return Err(SdkError::CryptoError(
                "encrypted secret payload is truncated".to_owned(),
            ));
        }

        let (nonce_bytes, ct_bytes) = raw.split_at(NONCE_LEN);
        let nonce_arr: [u8; NONCE_LEN] = nonce_bytes
            .try_into()
            .map_err(|_| SdkError::CryptoError("invalid AES-GCM nonce length".to_owned()))?;
        let nonce = Nonce::from(nonce_arr);

        let key = Key::<Aes256Gcm>::from(self.key);
        let cipher = Aes256Gcm::new(&key);
        let plaintext = cipher.decrypt(&nonce, Payload { msg: ct_bytes, aad }).map_err(|_| {
            SdkError::CryptoError("decryption failed: invalid key, AAD mismatch, or tampered ciphertext".to_owned())
        })?;

        String::from_utf8(plaintext)
            .map_err(|err| SdkError::CryptoError(format!("decrypted secret is not UTF-8: {err}")))
    }

    /// Serializes `value` as JSON and encrypts it with `aad`.
    pub fn encrypt_json<T: Serialize>(&self, value: &T, aad: &[u8]) -> SdkResult<String> {
        let json = serde_json::to_string(value)
            .map_err(|err| SdkError::CryptoError(format!("failed to serialize secret JSON: {err}")))?;
        self.encrypt_str(&json, aad)
    }

    /// Decrypts a `"v1:..."` envelope and deserializes JSON into `T`.
    pub fn decrypt_json<T: DeserializeOwned>(&self, envelope: &str, aad: &[u8]) -> SdkResult<T> {
        let json = self.decrypt_str(envelope, aad)?;
        serde_json::from_str(&json)
            .map_err(|err| SdkError::CryptoError(format!("failed to deserialize secret JSON: {err}")))
    }
}

/// RFC 5869 HKDF-SHA256 producing 32 bytes (single Extract + single Expand block `T(1)`).
fn hkdf_sha256_32(ikm: &[u8], salt: &[u8], info: &[u8]) -> SdkResult<[u8; 32]> {
    // Extract: PRK = HMAC-Hash(salt, IKM)
    let mut extract_mac = <HmacSha256 as HmacKeyInit>::new_from_slice(salt)
        .map_err(|err| SdkError::CryptoError(format!("HKDF extract init failed: {err}")))?;
    extract_mac.update(ikm);
    let prk = extract_mac.finalize().into_bytes();

    // Expand: T(1) = HMAC-Hash(PRK, info || 0x01)
    let mut expand_mac = <HmacSha256 as HmacKeyInit>::new_from_slice(&prk)
        .map_err(|err| SdkError::CryptoError(format!("HKDF expand init failed: {err}")))?;
    expand_mac.update(info);
    expand_mac.update(&[0x01]);
    let okm = expand_mac.finalize().into_bytes();

    let out: [u8; 32] = okm
        .as_slice()
        .try_into()
        .map_err(|_| SdkError::CryptoError("unexpected HKDF-SHA256 output length".to_owned()))?;
    Ok(out)
}

/// In-memory map of decrypted plugin secrets whose `Debug` output is always redacted.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SecretMap(HashMap<String, String>);

impl SecretMap {
    /// Creates an empty `SecretMap`.
    pub fn new() -> Self {
        Self(HashMap::new())
    }

    /// Wraps an existing map of secret key/value pairs.
    pub fn from_map(map: HashMap<String, String>) -> Self {
        Self(map)
    }

    /// Inserts a secret key/value pair.
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) -> Option<String> {
        self.0.insert(key.into(), value.into())
    }

    /// Reads a secret value by key.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    /// Removes a secret value by key.
    pub fn remove(&mut self, key: &str) -> Option<String> {
        self.0.remove(key)
    }

    /// Consumes the wrapper and returns the inner `HashMap`.
    pub fn into_inner(self) -> HashMap<String, String> {
        self.0
    }
}

impl Deref for SecretMap {
    type Target = HashMap<String, String>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<HashMap<String, String>> for SecretMap {
    fn from(value: HashMap<String, String>) -> Self {
        Self(value)
    }
}

impl FromIterator<(String, String)> for SecretMap {
    fn from_iter<T: IntoIterator<Item = (String, String)>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl fmt::Debug for SecretMap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SecretMap([REDACTED]; count={})", self.0.len())
    }
}
