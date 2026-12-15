use super::*;
use serde_json::json;
use std::net::IpAddr;

fn manifest() -> AppManifest {
    serde_json::from_value(json!({
        "manifest_version":1, "id":"http-probe", "version":"1.0.0", "targets":["wasm"],
        "contract":{"entry":"run","input":"request-v1","output":"response-v1"},
        "capabilities":["http:outbound"],
        "config":[{"key":"endpoint","kind":"https_origin","required":true}],
        "secrets":[{"key":"token","required":true}],
        "outbound":[{"destination":{"config":{"key":"endpoint"}},"secret_ref":"token"}]
    }))
    .unwrap()
}

#[test]
fn only_an_exact_declared_https_origin_is_accepted() {
    let mut m = manifest();
    let endpoint = "https://api.example.org:8443";
    let cfg = json!({"endpoint":endpoint});
    assert_eq!(origin(&m, &cfg, 0).as_deref(), Ok(endpoint));
    assert_eq!(origin(&m, &cfg, 1), Err(Error::Denied));
    for endpoint in [
        "http://api.example.org",
        "https://api.example.org/test",
        "https://api.example.org:443",
        "https://*.example.org",
        "https://localhost",
        "https://app.internal",
        "https://127.0.0.1",
    ] {
        assert_eq!(origin(&m, &json!({"endpoint":endpoint}), 0), Err(Error::Denied));
    }
    m.outbound[0].destination = Destination::Https {
        host: "api.example.org".into(),
        port: 443,
    };
    assert_eq!(origin(&m, &cfg, 0).as_deref(), Ok("https://api.example.org"));
    for host in [
        "*",
        "*.example.org",
        "localhost",
        "metadata.google.internal",
        "example.local",
    ] {
        m.outbound[0].destination = Destination::Https {
            host: host.into(),
            port: 443,
        };
        assert!(m.validate().is_err());
    }
}

#[test]
fn reject_duplicate_destinations_and_ambiguous_secret_bindings() {
    let mut m = manifest();
    m.outbound.push(m.outbound[0].clone());
    assert!(m.validate().is_err());
    m.outbound[1].destination = Destination::Https {
        host: "other.example.org".into(),
        port: 443,
    };
    assert!(m.validate().is_err());
    m.outbound[1].secret_ref = None;
    assert!(m.validate().is_ok());
}

#[test]
fn binding_requires_both_declared_secret_name_and_exact_origin() {
    let a = "https://partner.example.org";
    let b = "https://other.example.org";
    let fixture = ("token", a, "fixture-token");
    let header = authorization(Some("token"), a, Some(fixture)).unwrap().unwrap();
    assert!(header.is_sensitive());
    assert_eq!(header, "Bearer fixture-token");
    assert!(authorization(Some("token"), b, Some(fixture)).is_err());
    assert!(authorization(Some("other"), a, Some(fixture)).is_err());
    assert!(authorization(Some("token"), a, None).is_err());
    assert!(authorization(None, a, Some(fixture)).is_err());
    assert!(authorization(None, a, None).unwrap().is_none());
    for invalid in ["", "token with spaces", "token\n", "abc=abc"] {
        assert!(authorization(Some("token"), a, Some(("token", a, invalid))).is_err());
    }
}

#[test]
fn all_answers_must_be_allowed_and_only_private_network_entries_grant_lan() {
    let public = "93.184.216.34:443".parse().unwrap();
    let private = "10.20.1.2:443".parse().unwrap();
    let local = "127.0.0.1:443".parse().unwrap();
    for invalid in [
        "*.example.org",
        "0.0.0.0/0",
        "127.0.0.0/8",
        "10.1.2.3/16",
        "10.1.2.3",
        "::/0",
    ] {
        assert_eq!(
            validate_policy(&Policy {
                allowlist: vec![invalid.into()],
                ca_pem: None
            }),
            Err(Error::Denied)
        );
    }
    let locked = network_policy(&Policy::default()).unwrap();
    assert_eq!(checked_address(&locked, &[public], 443), Ok(public));
    assert_eq!(checked_address(&locked, &[public, private], 443), Err(Error::Denied));
    assert_eq!(checked_address(&locked, &[local], 443), Err(Error::Denied));
    assert_eq!(checked_address(&locked, &[], 443), Err(Error::Denied));
    let allowed = network_policy(&Policy {
        allowlist: vec!["10.20.0.0/16".into(), "fd00::/8".into()],
        ca_pem: None,
    })
    .unwrap();
    assert_eq!(checked_address(&allowed, &[private], 443), Ok(private));
    assert_eq!(checked_address(&allowed, &[private], 8443), Err(Error::Denied));
    for ip in [
        "10.21.1.2",
        "169.254.169.254",
        "fd00:ec2::254",
        "192.0.2.1",
        "::1",
        "0.0.0.0",
    ] {
        assert!(!permitted_ip(&allowed, ip.parse::<IpAddr>().unwrap()));
    }
}

#[tokio::test]
async fn one_origin_has_one_socket_and_no_dns_fallback() {
    use reqwest::dns::Resolve;
    let addr = "93.184.216.34:443".parse().unwrap();
    let pin = Pin {
        host: "api.example.org".into(),
        addr,
    };
    let answers = pin
        .resolve("api.example.org".parse().unwrap())
        .await
        .unwrap()
        .collect::<Vec<_>>();
    assert_eq!(answers, [addr]);
    assert!(pin.resolve("other.example.org".parse().unwrap()).await.is_err());
}

#[test]
fn requests_are_relative_bounded_and_cannot_supply_headers() {
    let mut request = Request {
        destination: 0,
        method: "GET".into(),
        path: "/v1/catalog".into(),
        secret_ref: Some("token".into()),
        body: vec![],
    };
    let m = manifest();
    assert_eq!(request.validate(&m), Ok(Method::GET));
    request.secret_ref = None;
    assert_eq!(request.validate(&m), Err(Error::Denied));
    request.secret_ref = Some("token".into());
    request.body = vec![0; MAX_REQUEST];
    assert_eq!(request.validate(&m), Err(Error::Denied));
    request.method = "POST".into();
    assert_eq!(request.validate(&m), Ok(Method::POST));
    request.body.push(1);
    assert_eq!(request.validate(&m), Err(Error::Limit));
    request.body.clear();
    for path in ["", "https://api.example.org", "/search?term=a", "/./", "//", "/a#item"] {
        request.path = path.into();
        assert_eq!(request.validate(&m), Err(Error::Denied));
    }
}

#[test]
fn authenticated_responses_are_status_only_and_never_reflect_bearer() {
    let response = finish(204, b"confirmed".to_vec(), Some("fixture-token")).unwrap();
    assert_eq!(response.status, 204);
    assert_eq!(response.bytes_received, 9);
    assert!(response.body.is_empty());
    assert!(matches!(
        finish(200, b"fixture-token".to_vec(), Some("fixture-token")),
        Err(Error::Redacted)
    ));
    let plain = finish(200, b"public".to_vec(), None).unwrap();
    assert_eq!(plain.body, b"public");
    let mut headers = header::HeaderMap::new();
    headers.insert(header::SERVER, header::HeaderValue::from_static("fixture-token"));
    assert_eq!(
        check_headers(200, &headers, Some("fixture-token")),
        Err(Error::Redacted)
    );
    assert_eq!(check_headers(302, &headers, None), Err(Error::Redirect));
    headers.insert(header::CONTENT_ENCODING, header::HeaderValue::from_static("gzip"));
    assert_eq!(check_headers(200, &headers, None), Err(Error::Denied));
    let mut body = vec![];
    append(&mut body, &vec![0; MAX_RESPONSE]).unwrap();
    assert_eq!(append(&mut body, &[0]), Err(Error::Limit));
}

#[test]
fn system_policy_checks_caps_and_requires_a_real_trust_bundle() {
    assert_eq!(validate_policy(&Policy::default()), Ok(()));
    for pem in ["", "invalid"] {
        assert_eq!(
            validate_policy(&Policy {
                allowlist: vec![],
                ca_pem: Some(pem.into())
            }),
            Err(Error::Denied)
        );
    }
    let over = Policy {
        allowlist: vec!["10.0.0.0/8".into(); 33],
        ca_pem: None,
    };
    assert_eq!(validate_policy(&over), Err(Error::Limit));
}

#[tokio::test]
async fn expired_calls_never_dispatch_or_reuse_their_budget() {
    let endpoint = "https://partner.example.org".to_string();
    let req = reqwest::Client::builder()
        .tls_backend_preconfigured(tls_config(&Policy::default()).unwrap())
        .no_proxy()
        .build()
        .unwrap()
        .get(&endpoint);
    let prepared = Prepared {
        endpoint,
        secret_ref: None,
        deadline: Instant::now(),
        request: req,
    };
    assert!(matches!(prepared.send(None).await, Err(Error::Timeout)));
}

#[test]
fn install_and_dispatch_share_the_same_bearer_rules() {
    for token in ["Abc123+/-._~==", "x", &"a".repeat(4096)] {
        assert!(valid_bearer(token));
    }
    for token in ["", "=", "a=b", "a b", "a\n", &"a".repeat(4097)] {
        assert!(!valid_bearer(token));
    }
}

#[test]
fn encrypted_probes_are_bound_to_one_install_and_audience() {
    let cipher = crate::SecretCipher::from_app_key("example-only-test-key").unwrap();
    let endpoint = "https://api.example.org";
    let scope_aad = |org, scope, id, origin| credential_aad(org, scope, "http-probe", id, "token", origin);
    let aad = scope_aad(1, 0, 5, endpoint).unwrap();
    assert_eq!(aad, "app-http:v1:1:0:http-probe:5:token:https://api.example.org");
    let envelope = cipher.encrypt_json(&"fixture", aad.as_bytes()).unwrap();
    assert_eq!(
        cipher.decrypt_json::<String>(&envelope, aad.as_bytes()).unwrap(),
        "fixture"
    );
    for alt in [
        scope_aad(2, 0, 5, endpoint),
        scope_aad(1, 3, 5, endpoint),
        scope_aad(1, 0, 6, endpoint),
        scope_aad(1, 0, 5, "https://api.example.org:8443"),
        scope_aad(1, 0, 5, "https://other.example.org"),
    ] {
        assert!(
            cipher
                .decrypt_json::<String>(&envelope, alt.unwrap().as_bytes())
                .is_err()
        );
    }
    for invalid in [
        scope_aad(0, 0, 5, endpoint),
        scope_aad(1, -1, 5, endpoint),
        scope_aad(1, 0, 0, endpoint),
        scope_aad(1, 0, 5, "https://api.example.org/"),
        credential_aad(1, 0, "other", 5, "token", endpoint),
        credential_aad(1, 0, "http-probe", 5, "other", endpoint),
    ] {
        assert_eq!(invalid, Err(Error::Denied));
    }
}
