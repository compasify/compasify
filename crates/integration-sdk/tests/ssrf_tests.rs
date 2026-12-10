use integration_sdk::{SdkError, SsrfPolicy};

#[test]
fn strict_ssrf_blocks_internal_hosts_and_private_ranges() {
    let policy = SsrfPolicy::strict();

    let blocked_urls = [
        "http://localhost:8080/api",
        "https://localhost.localdomain/health",
        "http://sub.localhost/hook",
        "http://nas.local/api",
        "http://auth.internal/oidc",
        "http://postgres:5432/",
        "http://redis:6379/",
        "http://reverb:8080/",
        "http://app:8000/",
        "http://worker/",
        "http://scheduler/",
        "http://127.0.0.1:3000/test",
        "http://127.10.20.30/test",
        "http://10.0.0.1/api",
        "http://172.16.0.1/api",
        "http://172.31.255.254/api",
        "http://192.168.1.50/api",
        "http://169.254.10.20/api",
        "http://100.64.0.1/api",
        "http://0.0.0.0:8000/",
        "http://224.0.0.1/",
        "http://192.0.2.10/",
        "http://[::1]:8080/",
        "http://[::]/",
        "http://[fc00::1]/",
        "http://[fd12:3456::1]/",
        "http://[fe80::1]/",
        "http://[::ffff:127.0.0.1]/",
        "http://[::ffff:10.0.0.5]/",
    ];

    for url in blocked_urls {
        let res = policy.validate_http_url(url);
        assert!(
            matches!(res, Err(SdkError::SsrfBlocked(_, _))),
            "expected SsrfBlocked for {url}, got {res:?}"
        );
    }

    assert!(policy.validate_http_url("https://gitlab.com/api/v4").is_ok());
    assert!(policy.validate_http_url("https://1.1.1.1/dns-query").is_ok());
}

#[test]
fn allowlist_permits_configured_cidrs_ips_hostnames_and_wildcards() {
    let policy = SsrfPolicy::new(vec![
        "10.20.0.0/16".to_owned(),
        "192.168.50.10".to_owned(),
        "gitlab.internal".to_owned(),
        "*.corp.local".to_owned(),
    ]);

    assert!(policy.validate_http_url("https://10.20.5.9/api").is_ok());
    assert!(matches!(
        policy.validate_http_url("https://10.21.5.9/api"),
        Err(SdkError::SsrfBlocked(_, _))
    ));

    assert!(policy.validate_http_url("http://192.168.50.10:8080").is_ok());
    assert!(matches!(
        policy.validate_http_url("http://192.168.50.11:8080"),
        Err(SdkError::SsrfBlocked(_, _))
    ));

    assert!(policy.validate_http_url("https://gitlab.internal/api").is_ok());
    assert!(
        policy
            .validate_http_url("https://keycloak.corp.local/realms/main")
            .is_ok()
    );
    assert!(matches!(
        policy.validate_http_url("https://evil-corp.local/"),
        Err(SdkError::SsrfBlocked(_, _))
    ));
}

#[test]
fn cloud_metadata_is_unconditionally_blocked_even_when_allowlisted() {
    let permissive_policy = SsrfPolicy::new(vec![
        "169.254.0.0/16".to_owned(),
        "169.254.169.254".to_owned(),
        "fd00:ec2::/32".to_owned(),
        "fd00:ec2::254".to_owned(),
        "metadata.google.internal".to_owned(),
        "metadata".to_owned(),
        "instance-data".to_owned(),
        "*.google.internal".to_owned(),
        "*.internal".to_owned(),
        "*".to_owned(),
    ]);

    let metadata_urls = [
        "http://169.254.169.254/latest/meta-data/",
        "http://[::ffff:169.254.169.254]/latest/meta-data/",
        "http://[fd00:ec2::254]/latest/meta-data/",
        "http://metadata.google.internal/computeMetadata/v1/",
        "http://metadata.google.internal./computeMetadata/v1/",
        "http://metadata/latest/",
        "http://instance-data/latest/",
    ];

    for url in metadata_urls {
        let res = permissive_policy.validate_http_url(url);
        assert!(
            matches!(res, Err(SdkError::SsrfBlocked(_, _))),
            "metadata URL {url} must never be allowlisted, got {res:?}"
        );
    }
}

#[tokio::test]
async fn dns_validation_supports_http_and_ldap_schemes_and_pins_addrs() {
    let strict = SsrfPolicy::strict();
    let blocked_dns = strict.validate_http_url_with_dns("http://localhost:8080/").await;
    assert!(matches!(blocked_dns, Err(SdkError::SsrfBlocked(_, _))));

    let allow_local = SsrfPolicy::new(vec!["localhost".to_owned()]);
    let target = allow_local
        .validate_http_url_with_dns("http://localhost:8080/path")
        .await
        .expect("allowlisted localhost should resolve and pin");
    assert_eq!(target.host, "localhost");
    assert_eq!(target.port, 8080);
    assert!(!target.resolved_addrs.is_empty());

    let ldap_target = allow_local
        .validate_ldap_url_with_dns("ldap://localhost/dc=example,dc=com")
        .await
        .expect("ldap:// should default to port 389");
    assert_eq!(ldap_target.scheme, "ldap");
    assert_eq!(ldap_target.port, 389);

    let ldaps_target = allow_local
        .validate_ldap_url_with_dns("ldaps://localhost/dc=example,dc=com")
        .await
        .expect("ldaps:// should default to port 636");
    assert_eq!(ldaps_target.scheme, "ldaps");
    assert_eq!(ldaps_target.port, 636);

    assert!(matches!(
        allow_local.validate_ldap_url("https://localhost/"),
        Err(SdkError::InvalidConfig(_))
    ));
}
