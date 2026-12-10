use integration_sdk::{SdkError, SecretCipher, SecretMap};

#[test]
fn secret_cipher_round_trip_with_base64_and_raw_keys() {
    let b64_cipher = SecretCipher::from_app_key("base64:MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=")
        .expect("base64 APP_KEY should initialize SecretCipher");

    let aad = b"org:42:plugin:ldap-directory";
    let ct1 = b64_cipher
        .encrypt_str("super-secret-bind-pass", aad)
        .expect("encrypt_str should succeed");
    let ct2 = b64_cipher
        .encrypt_str("super-secret-bind-pass", aad)
        .expect("encrypt_str should succeed");

    assert!(ct1.starts_with("v1:"));
    assert_ne!(ct1, ct2, "each encryption must use a fresh random nonce");

    let pt = b64_cipher
        .decrypt_str(&ct1, aad)
        .expect("decrypt_str should recover plaintext");
    assert_eq!(pt, "super-secret-bind-pass");

    let raw_cipher =
        SecretCipher::from_app_key("raw-utf8-app-key-material").expect("raw APP_KEY should initialize SecretCipher");
    let raw_ct = raw_cipher.encrypt_str("token-xyz", b"aad-1").unwrap();
    assert_eq!(raw_cipher.decrypt_str(&raw_ct, b"aad-1").unwrap(), "token-xyz");
}

#[test]
fn secret_cipher_rejects_empty_and_invalid_keys() {
    assert!(matches!(SecretCipher::from_app_key(""), Err(SdkError::CryptoError(_))));
    assert!(matches!(
        SecretCipher::from_app_key("   "),
        Err(SdkError::CryptoError(_))
    ));
    assert!(matches!(
        SecretCipher::from_app_key("base64:"),
        Err(SdkError::CryptoError(_))
    ));
    assert!(matches!(
        SecretCipher::from_app_key("base64:!!!not-base64!!!"),
        Err(SdkError::CryptoError(_))
    ));
}

#[test]
fn secret_cipher_rejects_wrong_key_wrong_aad_and_tampering() {
    let cipher_a = SecretCipher::from_app_key("key-alpha").unwrap();
    let cipher_b = SecretCipher::from_app_key("key-beta").unwrap();

    let envelope = cipher_a.encrypt_str("my-api-token", b"org:1").unwrap();

    assert!(matches!(
        cipher_b.decrypt_str(&envelope, b"org:1"),
        Err(SdkError::CryptoError(_))
    ));
    assert!(matches!(
        cipher_a.decrypt_str(&envelope, b"org:2"),
        Err(SdkError::CryptoError(_))
    ));
    assert!(matches!(
        cipher_a.decrypt_str("v2:AAAA", b"org:1"),
        Err(SdkError::CryptoError(_))
    ));

    // Flip a byte inside the base64 ciphertext payload.
    let mut bytes = envelope.as_bytes().to_vec();
    let last = bytes.len() - 2;
    bytes[last] = if bytes[last] == b'A' { b'B' } else { b'A' };
    let tampered = String::from_utf8(bytes).unwrap();
    assert!(matches!(
        cipher_a.decrypt_str(&tampered, b"org:1"),
        Err(SdkError::CryptoError(_))
    ));
}

#[test]
fn secret_map_json_round_trip_and_debug_redaction() {
    let cipher = SecretCipher::from_app_key("json-test-key").unwrap();
    let mut secrets = SecretMap::new();
    secrets.insert("bind_password", "hunter2-never-leak");
    secrets.insert("client_secret", "oidc-secret-value");

    let debug_str = format!("{secrets:?}");
    assert!(debug_str.contains("[REDACTED]"));
    assert!(!debug_str.contains("hunter2-never-leak"));
    assert!(!debug_str.contains("oidc-secret-value"));

    let cipher_debug = format!("{cipher:?}");
    assert!(cipher_debug.contains("[REDACTED]"));

    let encrypted = cipher.encrypt_json(&secrets, b"plugin:1").unwrap();
    let decrypted: SecretMap = cipher.decrypt_json(&encrypted, b"plugin:1").unwrap();
    assert_eq!(decrypted.get("bind_password"), Some("hunter2-never-leak"));
    assert_eq!(decrypted.get("client_secret"), Some("oidc-secret-value"));
}
