use integration_sdk::{SdkResult, SecretCipher};

pub fn app_secret_cipher() -> SdkResult<SecretCipher> {
    let key = laravel::config()
        .app
        .key
        .clone()
        .filter(|k| !k.trim().is_empty())
        .or_else(|| std::env::var("APP_KEY").ok().filter(|k| !k.trim().is_empty()))
        .unwrap_or_default();

    SecretCipher::from_app_key(&key)
}

pub fn encrypt_enterprise_secret(org_id: u64, scope: &str, raw: &str) -> laravel::Result<Option<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let cipher = app_secret_cipher().map_err(|err| laravel::Error::msg(err.to_string()))?;
    let aad = format!("org:{org_id}:enterprise_integrations:{scope}");
    let enc = cipher
        .encrypt_str(trimmed, aad.as_bytes())
        .map_err(|err| laravel::Error::msg(err.to_string()))?;
    Ok(Some(enc))
}

pub fn decrypt_enterprise_secret(
    org_id: u64,
    scope: &str,
    ciphertext: Option<&str>,
) -> laravel::Result<Option<String>> {
    let Some(enc) = ciphertext.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let cipher = app_secret_cipher().map_err(|err| laravel::Error::msg(err.to_string()))?;
    let aad = format!("org:{org_id}:enterprise_integrations:{scope}");
    match cipher.decrypt_str(enc, aad.as_bytes()) {
        Ok(plain) => Ok(Some(plain)),
        Err(primary_err) => {
            // Backward compatibility for secrets encrypted with the legacy AAD tag.
            let legacy_aad = format!("org:{org_id}:m7:{scope}");
            cipher
                .decrypt_str(enc, legacy_aad.as_bytes())
                .map(Some)
                .map_err(|_| laravel::Error::msg(primary_err.to_string()))
        }
    }
}
