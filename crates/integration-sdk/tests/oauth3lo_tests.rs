use integration_sdk::{
    OAUTH_SCOPES, SdkError, constant_time_eq, generate_pkce_s256_pair, hash_secret_sha256, validate_scopes,
    verify_pkce_s256,
};

#[test]
fn validate_scopes_enforces_known_and_allowed_scopes() {
    assert_eq!(
        OAUTH_SCOPES,
        &[
            "read:user",
            "read:projects",
            "write:projects",
            "read:issues",
            "write:issues",
            "offline_access",
        ]
    );

    let allowed = vec![
        "read:user".to_owned(),
        "read:issues".to_owned(),
        "offline_access".to_owned(),
    ];

    let validated = validate_scopes(
        &["read:user".to_owned(), "read:issues".to_owned(), "read:user".to_owned()],
        &allowed,
    )
    .expect("valid subset should pass and deduplicate");
    assert_eq!(validated, vec!["read:user", "read:issues"]);

    assert!(matches!(
        validate_scopes(&[], &allowed),
        Err(SdkError::InvalidConfig(_))
    ));
    assert!(matches!(
        validate_scopes(&["unknown:scope".to_owned()], &allowed),
        Err(SdkError::InvalidConfig(_))
    ));
    assert!(matches!(
        validate_scopes(&["write:issues".to_owned()], &allowed),
        Err(SdkError::AuthFailed(_))
    ));
}

#[test]
fn pkce_s256_matches_rfc7636_and_rejects_invalid_inputs() {
    // RFC 7636 Appendix B test vector
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
    assert!(verify_pkce_s256(verifier, challenge));
    assert!(!verify_pkce_s256(verifier, "wrong-challenge"));
    assert!(!verify_pkce_s256("too-short", challenge));
    assert!(!verify_pkce_s256(
        &"a".repeat(129),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    ));
    assert!(!verify_pkce_s256(
        "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjX!",
        challenge
    ));

    let (gen_verifier, gen_challenge) = generate_pkce_s256_pair();
    assert!(verify_pkce_s256(&gen_verifier, &gen_challenge));
}

#[test]
fn secret_hashing_and_constant_time_equality() {
    let hash = hash_secret_sha256("jco_secret_123");
    assert_eq!(hash.len(), 64);
    assert_eq!(hash, hash_secret_sha256("jco_secret_123"));
    assert_ne!(hash, hash_secret_sha256("jco_secret_124"));

    assert!(constant_time_eq(b"abc123", b"abc123"));
    assert!(!constant_time_eq(b"abc123", b"abc124"));
    assert!(!constant_time_eq(b"abc", b"abcd"));
}
