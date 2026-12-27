use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    ExternalIdentity, Issue, IssueType, OauthAccessToken, OauthApp, OidcProvider, OrgRole, OrganizationMember, Project,
    User,
};
use base64::{Engine as _, engine::general_purpose::STANDARD, engine::general_purpose::URL_SAFE_NO_PAD};
use integration_ldap::{LdapDirectoryPlugin, escape_ldap_filter_value, render_user_login_filter};
use integration_sdk::{
    DirectoryAttributeMap, DirectoryProvider, DirectoryProviderConfig, DirectorySecrets, generate_pkce_s256_pair,
    hash_secret_sha256,
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use laravel::db::Json as DbJson;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const TEST_RSA_PKCS1_DER_B64: &str = "MIIEowIBAAKCAQEAl/aq3CF7bo6bolaSJqz7PSvPcEcZGfI8pEnxtV3k58FhOvd64GkwHjbLRgU3lqUrUdVDFWHbu+yP4Fx/F1/QNQ/TZWPYhjRJQyc5S9MT4nMsXSf97MSyyz0xNzK9aOWrT0tnrK6SV6cfn+h0xlvf8//k1VRA3sqtV9oZgGz95jLmMbzReyi5lxSOgXRvp3Rs6j0j8hkU22PEUKOFE4vC3n8Fdu140mY1APZSQcnBSRXvHwD3i6KNv5OuU0+xxbALOSBYp21uWwEPixcQAEoXW1XwCpg/GVb5NjgqQEVIktpr62ee6r4vhSGjdKn/iQl+Pkprzykg3eKkaLe6wpPqXwIDAQABAoIBAAkdI5kpLuhuCBp/26sTI8xC5OGEehZqx0VJJARvGavmlqi9L/LmjBq7yYwtAuz3gfYZ9riBEnceVHCty3eA6RFNni2OA+3kk+JBp3eLNL2Xj7kUjW+WSmzTAjEfy2lPoOsUCCc8nw0/ui9SdzJwTymolrZOo8dY23WR4Iapwr58BlXcGqPfGgUhHk6/RNak3DDf9bdmPM58j46wmzDHIUSBVs5lvdVvFy4Iw70kagtyrLwFFM2kYUOz2Fvd9FtKS6qC9fHIDulQPg5gSCd5UuG6lWNsOaakhMkeyjhki3NhbjVfqpJR7RuYJlsRR6l9nhcErsQY0xg9dhKFqcCXCd0CgYEAyIW+UbCzeSHk/jSrikAUZQEIu+PokG3AqJ/Gu4SBmJdrr4bALZREKH/DBiKy3WQhX3WvbHHs4A+jQpUldbI+mK9QLHdAVfZsf6TcdJEucnLUJjPZQk+cO9gBkt6K0m7Uo3/3LFP//uQyxF6zAGNV6AiDjPreJiEC1AJNAJBOd4sCgYEAwgGtxLv7qHU97eckTYW/AO0zU2r4+qkDZwgpKXkBG9/uvnWH6NmTHCklX7ttkXqtwE1VAcF6Fs3s1apo4HPLqFmCgYcHb8Z+6hD/mI0zQ4hwprMtQCSLZMeoD6KuEGjwi05uZkekAwCo7FvG8nYnSbQ+qV7axxWMIdDTovXgEv0CgYAUX9qFrGGgBjyhQ7LGWlp4JNHBXZfszOoNeCaWORF98qzDafqu5ujCALFNN0tbSWhGrcuERlMeNRiOlF75BYJsuyt3SSqlUWOW2KZ5xaKliFtcAlqp7TLftcP7K1eJqC886aywuVxChudNop2nhXBeIjdTpM3bq/EAn7c5PnBqnwKBgQCdDDbal0H08FOdjgr5JlekLF/sGyBJ6R9z/Es141pecjwVuZa3i8lmdnhmspbTuXeFwBQcQ77NTw11OWmEqLgoI61dpS0D8q8yU2hU2ZiyBnUKvOjYj7y3bFhDr/EwH4L5ghgke8HtHE+iZfj6tWLAa0R+XubDWlIB3cY0mM03EQKBgChx1T9/q6hFcfWmZNqHqjfV35pVM1/r8qk/YLUicxHaDq0W/qR6Lksol+/QgUY7OQGxeyLcot38h7DXGIKFPxvQbeGpWQ5IKUES9D+9sJucpca9w16VNKSwpMU96QrXgFVGg9XvU+3yDIGiV4aN9cHdt39TmzuW+hmCeLVy190c";
const TEST_RSA_N_B64U: &str = "l_aq3CF7bo6bolaSJqz7PSvPcEcZGfI8pEnxtV3k58FhOvd64GkwHjbLRgU3lqUrUdVDFWHbu-yP4Fx_F1_QNQ_TZWPYhjRJQyc5S9MT4nMsXSf97MSyyz0xNzK9aOWrT0tnrK6SV6cfn-h0xlvf8__k1VRA3sqtV9oZgGz95jLmMbzReyi5lxSOgXRvp3Rs6j0j8hkU22PEUKOFE4vC3n8Fdu140mY1APZSQcnBSRXvHwD3i6KNv5OuU0-xxbALOSBYp21uWwEPixcQAEoXW1XwCpg_GVb5NjgqQEVIktpr62ee6r4vhSGjdKn_iQl-Pkprzykg3eKkaLe6wpPqXw";
const TEST_RSA_E_B64U: &str = "AQAB";

#[derive(Clone)]
struct OidcScenarioConfig {
    aud_override: Option<String>,
    nonce_override: Option<String>,
    exp_offset_secs: i64,
    use_hs256: bool,
    sub: String,
    email: String,
    email_verified: bool,
}

async fn spawn_custom_oidc_idp(cfg: Arc<Mutex<OidcScenarioConfig>>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock OIDC IdP");
    let addr = listener.local_addr().unwrap();
    let issuer = format!("http://127.0.0.1:{}", addr.port());
    let pending_nonces: Arc<Mutex<std::collections::HashMap<String, String>>> =
        Arc::new(Mutex::new(std::collections::HashMap::new()));

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let issuer = issuer.clone();
            let cfg = Arc::clone(&cfg);
            let pending_nonces = Arc::clone(&pending_nonces);

            tokio::spawn(async move {
                let mut buf = vec![0_u8; 16384];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let raw = String::from_utf8_lossy(&buf[..n]).to_string();
                let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
                let first_line = head.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let target = parts.next().unwrap_or("/");
                let path = target.split('?').next().unwrap_or("/");

                let (status, json_body) = match (method, path) {
                    ("GET", "/.well-known/openid-configuration") => (
                        "200 OK",
                        json!({
                            "issuer": issuer,
                            "authorization_endpoint": format!("{issuer}/authorize"),
                            "token_endpoint": format!("{issuer}/token"),
                            "jwks_uri": format!("{issuer}/jwks.json"),
                            "userinfo_endpoint": format!("{issuer}/userinfo"),
                            "scopes_supported": ["openid", "profile", "email", "groups"]
                        })
                        .to_string(),
                    ),
                    ("GET", "/jwks.json") => (
                        "200 OK",
                        json!({
                            "keys": [{
                                "kty": "RSA",
                                "kid": "mock-key-1",
                                "alg": "RS256",
                                "use": "sig",
                                "n": TEST_RSA_N_B64U,
                                "e": TEST_RSA_E_B64U
                            }]
                        })
                        .to_string(),
                    ),
                    ("POST", "/token") => {
                        let params: std::collections::HashMap<String, String> =
                            url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
                        let code = params.get("code").cloned().unwrap_or_default();
                        let registered_nonce = pending_nonces
                            .lock()
                            .unwrap()
                            .remove(&code)
                            .unwrap_or_else(|| "missing-nonce".to_owned());

                        let sc = cfg.lock().unwrap().clone();
                        let now_secs = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap()
                            .as_secs() as i64;
                        let exp = (now_secs + sc.exp_offset_secs).max(0) as u64;
                        let aud = sc
                            .aud_override
                            .unwrap_or_else(|| params.get("client_id").cloned().unwrap_or_default());
                        let nonce = sc.nonce_override.unwrap_or(registered_nonce);

                        let claims = json!({
                            "iss": issuer,
                            "sub": sc.sub,
                            "aud": aud,
                            "exp": exp,
                            "nonce": nonce,
                            "email": sc.email,
                            "email_verified": sc.email_verified,
                            "name": "OIDC Probe User",
                            "groups": []
                        });

                        let jwt = if sc.use_hs256 {
                            let mut header = Header::new(Algorithm::HS256);
                            header.kid = Some("mock-key-1".to_owned());
                            encode(&header, &claims, &EncodingKey::from_secret(b"attacker-secret").unwrap()).unwrap()
                        } else {
                            let der = STANDARD.decode(TEST_RSA_PKCS1_DER_B64).unwrap();
                            let mut header = Header::new(Algorithm::RS256);
                            header.kid = Some("mock-key-1".to_owned());
                            encode(&header, &claims, &EncodingKey::from_rsa_der(&der)).unwrap()
                        };

                        (
                            "200 OK",
                            json!({
                                "access_token": "mock-oidc-at",
                                "token_type": "Bearer",
                                "id_token": jwt
                            })
                            .to_string(),
                        )
                    }
                    ("POST", "/register-nonce") => {
                        let v: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
                        if let (Some(code), Some(nonce)) = (
                            v.get("code").and_then(Value::as_str),
                            v.get("nonce").and_then(Value::as_str),
                        ) {
                            pending_nonces.lock().unwrap().insert(code.to_owned(), nonce.to_owned());
                        }
                        ("200 OK", "{\"ok\":true}".to_owned())
                    }
                    _ => ("404 Not Found", "{\"error\":\"not_found\"}".to_owned()),
                };

                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json_body}",
                    json_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    addr
}

async fn register_nonce(addr: SocketAddr, code: &str, nonce: &str) {
    let body = json!({ "code": code, "nonce": nonce }).to_string();
    let req = format!(
        "POST /register-nonce HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        addr.port(),
        body.len()
    );
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut buf = [0_u8; 256];
    let _ = stream.read(&mut buf).await;
}

/// Regression test for BUG #1:
/// `OAuthConsent.tsx` submits `{ decision: "approve", approved: true, ... }` to `POST /oauth/authorize`,
/// whereas `AuthorizeConsentInput` only accepted `approve: bool` (defaulting to `false`), causing every
/// UI consent approval to silently deny with `error=access_denied`.
#[laravel::test]
async fn oauth_consent_ui_payload_approves_authorization_request(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let _org = create_organization_with_defaults(&owner, "Consent Org", Some("consent-org")).await?;

    let created = app
        .post("/admin/oauth-apps")
        .acting_as(&owner)
        .json(json!({
            "name": "UI Consent Test App",
            "redirect_uris": ["https://client.example.test/callback"],
            "allowed_scopes": ["read:user", "read:projects"],
            "is_confidential": true
        }))
        .await
        .assert_status(201)
        .json();
    let client_id = created["app"]["client_id"].as_str().unwrap().to_owned();
    let (_verifier, challenge) = generate_pkce_s256_pair();

    // Exact payload sent by `resources/js/pages/Auth/OAuthConsent.tsx` on Approve click
    let res = app
        .post("/oauth/authorize")
        .acting_as(&owner)
        .json(json!({
            "client_id": client_id,
            "redirect_uri": "https://client.example.test/callback",
            "scope": "read:user read:projects",
            "scopes": ["read:user", "read:projects"],
            "state": "ui-state-1",
            "code_challenge": challenge,
            "code_challenge_method": "S256",
            "decision": "approve",
            "approved": true
        }))
        .await;

    res.assert_redirect();
    let location = res.header("location").expect("redirect location");
    assert!(
        location.contains("code=jc_code_"),
        "Expected authorization code redirect when OAuthConsent.tsx sends approved=true, got: {location}"
    );
    assert!(
        !location.contains("error=access_denied"),
        "UI approval payload must not trigger access_denied: {location}"
    );

    Ok(())
}

/// Regression test for BUG #3 & BUG #4:
/// - `CatalogAndAppsTab.tsx` reads `state` and `message` from `POST /admin/apps/{id}/health-check`
///   (`PluginHealthStatusDto`), while `admin_apps::health_check` only returned `health_status` / `health_message`.
/// - `OidcSsoTab.tsx` reads top-level `authorization_endpoint` and `token_endpoint` from
///   `POST /admin/oidc-providers/{id}/test-discovery` (`OidcDiscoveryReport`), while `test_discovery`
///   only nested them under `discovery`.
#[laravel::test]
async fn admin_apps_health_check_and_oidc_test_discovery_match_frontend_contracts(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let _org = create_organization_with_defaults(&owner, "Contract Org", Some("contract-org")).await?;

    // 1. Plugin health-check JSON contract
    app.post("/admin/apps/install")
        .acting_as(&owner)
        .json(json!({
            "plugin_id": "oauth2-apps",
            "config_json": {}
        }))
        .await
        .assert_status(201);

    let inst =
        app::models::PluginInstallation::first_where(app::models::PluginInstallation::plugin_id.eq("oauth2-apps"))
            .await?
            .unwrap();

    let health_json = app
        .post(format!("/admin/apps/{}/health-check", inst.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok()
        .json();

    assert!(
        health_json.get("state").and_then(Value::as_str).is_some(),
        "CatalogAndAppsTab.tsx expects `state` in health-check JSON, got: {health_json}"
    );
    assert!(
        health_json.get("message").and_then(Value::as_str).is_some(),
        "CatalogAndAppsTab.tsx expects `message` in health-check JSON, got: {health_json}"
    );

    // 2. OIDC test-discovery JSON contract
    let cfg = Arc::new(Mutex::new(OidcScenarioConfig {
        aud_override: None,
        nonce_override: None,
        exp_offset_secs: 600,
        use_hs256: false,
        sub: "sub-1".to_owned(),
        email: "user@example.com".to_owned(),
        email_verified: true,
    }));
    let idp_addr = spawn_custom_oidc_idp(cfg).await;
    let base_idp = format!("http://127.0.0.1:{}", idp_addr.port());

    app.post("/admin/oidc-providers")
        .acting_as(&owner)
        .json(json!({
            "name": "Contract OIDC",
            "slug": "contract-oidc",
            "issuer_url": base_idp,
            "discovery_url": format!("{base_idp}/.well-known/openid-configuration"),
            "client_id": "contract-client",
            "ssrf_allowlist": ["127.0.0.1"]
        }))
        .await
        .assert_status(201);

    let provider = OidcProvider::first_where(OidcProvider::slug.eq("contract-oidc"))
        .await?
        .unwrap();

    let disc_json = app
        .post(format!("/admin/oidc-providers/{}/test-discovery", provider.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok()
        .json();

    assert_eq!(disc_json["ok"], true);
    assert!(
        disc_json
            .get("authorization_endpoint")
            .and_then(Value::as_str)
            .is_some(),
        "OidcSsoTab.tsx expects top-level `authorization_endpoint`, got: {disc_json}"
    );
    assert!(
        disc_json.get("token_endpoint").and_then(Value::as_str).is_some(),
        "OidcSsoTab.tsx expects top-level `token_endpoint`, got: {disc_json}"
    );

    Ok(())
}

#[laravel::test]
async fn oauth_3lo_security_matrix_pkce_secrets_replay_scopes_and_api_v1_403_vs_401(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "OAuth Matrix Org", Some("oauth-matrix")).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "MAT", "name": "Matrix Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("MAT"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue = create!(Issue {
        organization_id: org.id,
        project_id: project.id,
        key: "MAT-1",
        issue_number: 1,
        summary: "Scope check issue",
        issue_type_id: task_type.id,
        status_id: app::models::Status::first_where(app::models::Status::organization_id.eq(org.id))
            .await?
            .unwrap()
            .id,
        priority_id: app::models::Priority::first_where(app::models::Priority::organization_id.eq(org.id))
            .await?
            .unwrap()
            .id,
        reporter_id: owner.id,
    })
    .await?;

    // 1. Public client: must reject missing PKCE & plain PKCE & wrong code_verifier
    let pub_app = app
        .post("/admin/oauth-apps")
        .acting_as(&owner)
        .json(json!({
            "name": "Public CLI",
            "redirect_uris": ["http://127.0.0.1:9000/cb"],
            "allowed_scopes": ["read:user", "offline_access"],
            "is_confidential": false
        }))
        .await
        .assert_status(201)
        .json();
    let pub_cid = pub_app["app"]["client_id"].as_str().unwrap().to_owned();

    // Public client without PKCE -> 400
    app.post("/oauth/authorize")
        .acting_as(&owner)
        .json(json!({
            "client_id": pub_cid,
            "redirect_uri": "http://127.0.0.1:9000/cb",
            "scope": "read:user",
            "approve": true
        }))
        .await
        .assert_status(400);

    // Public client with plain PKCE -> 400
    app.get(format!(
        "/oauth/authorize?client_id={pub_cid}&redirect_uri=http://127.0.0.1:9000/cb&response_type=code&scope=read:user&code_challenge=plainverifierstring1234567890123456789012345&code_challenge_method=plain"
    ))
    .acting_as(&owner)
    .await
    .assert_status(400);

    // Scope escalation (requested scope not in allowed_scopes) -> 400
    let (pub_verifier, pub_challenge) = generate_pkce_s256_pair();
    app.get(format!(
        "/oauth/authorize?client_id={pub_cid}&redirect_uri=http://127.0.0.1:9000/cb&response_type=code&scope=read:user%20write:projects&code_challenge={pub_challenge}&code_challenge_method=S256"
    ))
    .acting_as(&owner)
    .await
    .assert_status(400);

    // Issue public code, fail with wrong verifier (burns code), then replay fails (400)
    let pub_auth = app
        .post("/oauth/authorize")
        .acting_as(&owner)
        .json(json!({
            "client_id": pub_cid,
            "redirect_uri": "http://127.0.0.1:9000/cb",
            "scope": "read:user offline_access",
            "code_challenge": pub_challenge,
            "code_challenge_method": "S256",
            "approve": true
        }))
        .await;
    pub_auth.assert_redirect();
    let pub_loc = url::Url::parse(pub_auth.header("location").unwrap()).unwrap();
    let pub_code = pub_loc
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.into_owned())
        .unwrap();

    // Wrong PKCE verifier -> 400
    app.post("/oauth/token")
        .form([
            ("grant_type", "authorization_code"),
            ("code", pub_code.as_str()),
            ("redirect_uri", "http://127.0.0.1:9000/cb"),
            ("client_id", pub_cid.as_str()),
            (
                "code_verifier",
                "wrong_verifier_with_valid_length_0123456789abcdef0123456789",
            ),
        ])
        .await
        .assert_status(400);

    // Even with the right verifier afterwards, burned code cannot be replayed -> 400
    app.post("/oauth/token")
        .form([
            ("grant_type", "authorization_code"),
            ("code", pub_code.as_str()),
            ("redirect_uri", "http://127.0.0.1:9000/cb"),
            ("client_id", pub_cid.as_str()),
            ("code_verifier", pub_verifier.as_str()),
        ])
        .await
        .assert_status(400);

    // 2. Confidential client: wrong secret -> 401, inactive app on refresh -> 401
    let conf_app = app
        .post("/admin/oauth-apps")
        .acting_as(&owner)
        .json(json!({
            "name": "Conf App",
            "redirect_uris": ["https://conf.example.test/cb"],
            "allowed_scopes": ["read:user", "offline_access"],
            "is_confidential": true
        }))
        .await
        .assert_status(201)
        .json();
    let conf_id = conf_app["app"]["id"].as_u64().unwrap();
    let conf_cid = conf_app["app"]["client_id"].as_str().unwrap().to_owned();
    let conf_sec = conf_app["client_secret"].as_str().unwrap().to_owned();

    let conf_auth = app
        .post("/oauth/authorize")
        .acting_as(&owner)
        .json(json!({
            "client_id": conf_cid,
            "redirect_uri": "https://conf.example.test/cb",
            "scope": "read:user offline_access",
            "approve": true
        }))
        .await;
    conf_auth.assert_redirect();
    let conf_loc = url::Url::parse(conf_auth.header("location").unwrap()).unwrap();
    let conf_code = conf_loc
        .query_pairs()
        .find(|(k, _)| k == "code")
        .map(|(_, v)| v.into_owned())
        .unwrap();

    // Wrong client_secret -> 401 invalid_client (and code is not consumed)
    app.post("/oauth/token")
        .form([
            ("grant_type", "authorization_code"),
            ("code", conf_code.as_str()),
            ("redirect_uri", "https://conf.example.test/cb"),
            ("client_id", conf_cid.as_str()),
            ("client_secret", "wrong-secret"),
        ])
        .await
        .assert_unauthorized();

    // Valid secret succeeds
    let tok_json = app
        .post("/oauth/token")
        .form([
            ("grant_type", "authorization_code"),
            ("code", conf_code.as_str()),
            ("redirect_uri", "https://conf.example.test/cb"),
            ("client_id", conf_cid.as_str()),
            ("client_secret", conf_sec.as_str()),
        ])
        .await
        .assert_ok()
        .json();
    let read_user_token = tok_json["access_token"].as_str().unwrap().to_owned();
    let refresh_token = tok_json["refresh_token"].as_str().unwrap().to_owned();

    // Disable app -> refresh_token must fail with 401 invalid_client
    app.patch(format!("/admin/oauth-apps/{conf_id}"))
        .acting_as(&owner)
        .json(json!({ "is_active": false }))
        .await
        .assert_ok();
    app.post("/oauth/token")
        .form([
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token.as_str()),
            ("client_id", conf_cid.as_str()),
            ("client_secret", conf_sec.as_str()),
        ])
        .await
        .assert_unauthorized();

    // Re-enable app -> verify 403 Forbidden (insufficient scope) on ALL other /api/v1/* endpoints
    app.patch(format!("/admin/oauth-apps/{conf_id}"))
        .acting_as(&owner)
        .json(json!({ "is_active": true }))
        .await
        .assert_ok();

    app.get("/api/v1/me").token(&read_user_token).await.assert_ok();

    // Every non-read:user protected /api/v1/* endpoint must return 403 (NOT 401)
    app.get("/api/v1/projects")
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.get(format!("/api/v1/projects/{}", project.id))
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.get(format!("/api/v1/projects/{}/sprints", project.id))
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.get("/api/v1/boards/1")
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.get("/api/v1/webhooks")
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.post("/api/v1/projects")
        .token(&read_user_token)
        .json(json!({ "key": "NO", "name": "No" }))
        .await
        .assert_forbidden();
    app.patch(format!("/api/v1/projects/{}", project.id))
        .token(&read_user_token)
        .json(json!({ "name": "No" }))
        .await
        .assert_forbidden();
    app.delete(format!("/api/v1/projects/{}", project.id))
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.post(format!("/api/v1/projects/{}/sprints", project.id))
        .token(&read_user_token)
        .json(json!({ "name": "S1" }))
        .await
        .assert_forbidden();
    app.post("/api/v1/webhooks")
        .token(&read_user_token)
        .json(json!({ "name": "W", "url": "https://example.com/h", "events": ["issue.created"] }))
        .await
        .assert_forbidden();
    app.delete("/api/v1/webhooks/1")
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.get("/api/v1/issues/search")
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.get(format!("/api/v1/issues/{}", issue.key))
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.get(format!("/api/v1/issues/{}/comments", issue.key))
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.get(format!("/api/v1/issues/{}/worklogs", issue.key))
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.get("/api/v1/filters")
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.get("/api/v1/dashboards")
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.post("/api/v1/issues")
        .token(&read_user_token)
        .json(json!({ "project_id": project.id, "summary": "No" }))
        .await
        .assert_forbidden();
    app.patch(format!("/api/v1/issues/{}", issue.key))
        .token(&read_user_token)
        .json(json!({ "summary": "No" }))
        .await
        .assert_forbidden();
    app.delete(format!("/api/v1/issues/{}", issue.key))
        .token(&read_user_token)
        .await
        .assert_forbidden();
    app.post(format!("/api/v1/issues/{}/transitions", issue.key))
        .token(&read_user_token)
        .json(json!({ "to_status_id": 1 }))
        .await
        .assert_forbidden();
    app.post(format!("/api/v1/issues/{}/comments", issue.key))
        .token(&read_user_token)
        .json(json!({ "body": "No" }))
        .await
        .assert_forbidden();
    app.post(format!("/api/v1/issues/{}/worklogs", issue.key))
        .token(&read_user_token)
        .json(json!({ "time_spent": "1h" }))
        .await
        .assert_forbidden();
    app.post("/api/v1/filters")
        .token(&read_user_token)
        .json(json!({ "name": "F", "cql": "project = MAT" }))
        .await
        .assert_forbidden();
    app.post("/api/v1/dashboards")
        .token(&read_user_token)
        .json(json!({ "name": "D" }))
        .await
        .assert_forbidden();

    // Token with read:issues returns 403 on /api/v1/me (missing read:user) and 401 if unknown
    let app_model = OauthApp::find_or_fail(conf_id).await?;
    let raw_other = "jco_challenger_other_scope_token";
    create!(OauthAccessToken {
        oauth_app_id: app_model.id,
        user_id: owner.id,
        access_token_hash: &hash_secret_sha256(raw_other),
        scopes: DbJson(vec!["read:issues".to_owned()]),
        expires_at: laravel::now().plus(1.hour()).timestamp(),
    })
    .await?;
    app.get("/api/v1/me").token(raw_other).await.assert_forbidden();
    app.get("/api/v1/me")
        .token("jco_nonexistent_token_value")
        .await
        .assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn oidc_sso_security_matrix_expired_aud_nonce_alg_and_suspended_user(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "OIDC Sec Org", Some("oidc-sec")).await?;

    let suspended_user = create!(User::factory() {
        email: "suspended-oidc@example.com",
        auth_source: "oidc",
        suspended_at: Some(laravel::now()),
    })
    .await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: suspended_user.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    create!(ExternalIdentity {
        organization_id: org.id,
        user_id: suspended_user.id,
        provider_type: "oidc",
        provider_key: "oidc:sec-oidc",
        external_subject: "sub-suspended",
        external_username: Some("suspended-oidc@example.com"),
    })
    .await?;

    let cfg = Arc::new(Mutex::new(OidcScenarioConfig {
        aud_override: None,
        nonce_override: Some("wrong-nonce".to_owned()),
        exp_offset_secs: 600,
        use_hs256: false,
        sub: "sub-new".to_owned(),
        email: "new-user@example.com".to_owned(),
        email_verified: true,
    }));
    let idp_addr = spawn_custom_oidc_idp(Arc::clone(&cfg)).await;
    let base_idp = format!("http://127.0.0.1:{}", idp_addr.port());

    app.post("/admin/oidc-providers")
        .acting_as(&owner)
        .json(json!({
            "name": "Sec OIDC",
            "slug": "sec-oidc",
            "issuer_url": base_idp,
            "discovery_url": format!("{base_idp}/.well-known/openid-configuration"),
            "client_id": "sec-client",
            "ssrf_allowlist": ["127.0.0.1"]
        }))
        .await
        .assert_status(201);

    macro_rules! run_oidc_flow {
        ($code:expr) => {{
            let redir = app.get("/auth/oidc/sec-oidc/redirect").await;
            redir.assert_redirect();
            let parsed = url::Url::parse(redir.header("location").unwrap()).unwrap();
            let q: std::collections::HashMap<String, String> = parsed.query_pairs().into_owned().collect();
            register_nonce(idp_addr, $code, &q["nonce"]).await;
            app.get(format!(
                "/auth/oidc/sec-oidc/callback?code={}&state={}",
                $code, q["state"]
            ))
            .with_cookies_from(&redir)
            .await
        }};
    }

    // 1. Nonce mismatch -> rejected to /login as guest
    run_oidc_flow!("c-nonce").assert_redirect_to("/login").assert_guest();

    // 2. Expired JWT -> rejected to /login as guest
    {
        let mut s = cfg.lock().unwrap();
        s.nonce_override = None;
        s.exp_offset_secs = -3600;
    }
    run_oidc_flow!("c-exp").assert_redirect_to("/login").assert_guest();

    // 3. Audience mismatch -> rejected to /login as guest
    {
        let mut s = cfg.lock().unwrap();
        s.exp_offset_secs = 600;
        s.aud_override = Some("different-client-id".to_owned());
    }
    run_oidc_flow!("c-aud").assert_redirect_to("/login").assert_guest();

    // 4. HS256 downgrade attempt -> rejected to /login as guest
    {
        let mut s = cfg.lock().unwrap();
        s.aud_override = None;
        s.use_hs256 = true;
    }
    run_oidc_flow!("c-hs256").assert_redirect_to("/login").assert_guest();

    // 5. Suspended user login -> rejected to /login as guest
    {
        let mut s = cfg.lock().unwrap();
        s.use_hs256 = false;
        s.sub = "sub-suspended".to_owned();
        s.email = "suspended-oidc@example.com".to_owned();
    }
    run_oidc_flow!("c-susp").assert_redirect_to("/login").assert_guest();

    // Verify no rogue user was created during rejected probes
    assert!(
        User::first_where(User::email.eq("new-user@example.com"))
            .await?
            .is_none()
    );
    let _ = URL_SAFE_NO_PAD;
    Ok(())
}

#[tokio::test]
async fn ldap_filter_escaping_and_empty_password_bypass_guards() {
    let payload = "alice)(|(uid=*))";
    let escaped = escape_ldap_filter_value(payload);
    assert_eq!(escaped, r"alice\29\28|\28uid=\2a\29\29");

    let rendered = render_user_login_filter(
        "(&(objectClass=inetOrgPerson)(uid={login}))",
        payload,
        &DirectoryAttributeMap::default(),
    );
    assert_eq!(
        rendered,
        r"(&(objectClass=inetOrgPerson)(uid=alice\29\28|\28uid=\2a\29\29))"
    );

    // Empty password must return Ok(None) immediately without connecting to any LDAP server
    let plugin = LdapDirectoryPlugin::new();
    let cfg = DirectoryProviderConfig {
        ldap_url: "ldap://127.0.0.1:1".to_owned(),
        tls_mode: Default::default(),
        tls: Default::default(),
        ssrf_policy: Default::default(),
        bind_dn: "cn=readonly,dc=example,dc=com".to_owned(),
        base_dn: "dc=example,dc=com".to_owned(),
        user_search_base: None,
        user_filter: "(uid={login})".to_owned(),
        group_search_base: None,
        group_filter: "(objectClass=groupOfNames)".to_owned(),
        flavor: Default::default(),
        page_size: 500,
        attribute_map: DirectoryAttributeMap::default(),
    };
    let secrets = DirectorySecrets {
        bind_password: "secret".to_owned(),
    };
    let empty_pw_res = plugin.authenticate_user(&cfg, &secrets, "alice", "").await;
    assert!(matches!(empty_pw_res, Ok(None)));
}
