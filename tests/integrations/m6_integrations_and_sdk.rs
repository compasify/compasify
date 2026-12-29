use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use app::actions::directory::sync::{apply_directory_snapshot, reconcile_user_mapped_groups};
use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::console::dispatch_due_directory_syncs;
use app::jobs::SyncDirectoryJob;
use app::listeners::automation_triggers::dispatch_single_automation_rule;
use app::models::{
    AutomationRule, AutomationRuleRun, AutomationRunStatus, DefaultAssignee, DirectoryConfig, ExternalIdentity,
    GranteeType, Group, GroupMember, IntegrationDeliveryLog, IssueType, OauthAccessToken, OidcProvider, OrgRole,
    OrganizationMember, PermissionScheme, PermissionSchemeGrant, PluginInstallation, Project, ProjectPermission,
    ProjectRole, ProjectRoleAssignment, ProjectTemplate, SubjectType, User,
};
use app::services::permissions::PermissionService;
use app::services::plugin_registry::PluginService;
use app::services::url_safety::{
    validate_outbound_url, validate_outbound_url_for_delivery_with_allowlist, validate_outbound_url_with_allowlist,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use integration_ldap::LdapEnvDefaults;
use integration_sdk::{DirectorySnapshot, DirectoryUser, SecretCipher, generate_pkce_s256_pair};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use laravel::auth::Access;
use laravel::db::Json as DbJson;
use laravel::model::{create, update};
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[laravel::test]
async fn plugin_patch_keeps_connection_settings_atomic_and_rejects_stale_edits(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "Patch test", None).await?;
    let initial = app
        .post("/admin/apps/install")
        .acting_as(&owner)
        .json(json!({
            "plugin_id": "dev-github",
            "config_json": {"base_url": "https://old.example.test/hook"},
            "secrets": {"api_token":"old-fixture", "webhook_secret":"keep-fixture"},
        }))
        .await
        .assert_created()
        .json();
    let id = initial["id"].as_u64().unwrap();
    let path = format!("/admin/apps/{id}");
    let previous = PluginInstallation::find_or_fail(id).await?;
    app.patch(&path)
        .acting_as(&owner)
        .json(json!({
            "display_name":"Must roll back", "enabled":false,
            "config_json":{"base_url":"https://new.example.test/hook"}, "secrets":{"api_token":"new-fixture"},
            "ssrf_allowlist":["new.example.test"], "custom_ca_pem":"invalid-pem", "allow_insecure_tls":true,
        }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["custom_ca_pem"]);
    let rolled_back = PluginInstallation::find_or_fail(id).await?;
    assert_eq!(rolled_back.display_name, previous.display_name);
    assert_eq!(rolled_back.enabled, previous.enabled);
    assert_eq!(rolled_back.config_json, previous.config_json);
    assert_eq!(rolled_back.secrets_ciphertext, previous.secrets_ciphertext);
    assert_eq!(rolled_back.ssrf_allowlist.0, previous.ssrf_allowlist.0);
    assert_eq!(rolled_back.allow_insecure_tls, previous.allow_insecure_tls);

    app.travel(1.seconds());
    app.patch(&path)
        .acting_as(&owner)
        .json(json!({
            "expected_updated_at": initial["updated_at"], "config_json":{"base_url":"https://new.example.test/hook"},
            "secrets":{"api_token":"new-fixture"}, "ssrf_allowlist":["new.example.test"], "allow_insecure_tls":true,
        }))
        .await
        .assert_ok();
    app.patch(&path)
        .acting_as(&owner)
        .json(json!({
            "expected_updated_at": initial["updated_at"], "enabled":false, "ssrf_allowlist":[],
        }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["expected_updated_at"]);

    let mut committed = PluginService::active_installations_for_scope(org.id, None)
        .await?
        .remove(0);
    let old_context = PluginService::build_context(&previous).unwrap();
    let new_context = PluginService::build_context(&committed).unwrap();
    assert_eq!(old_context.config["base_url"], "https://old.example.test/hook");
    assert_eq!(old_context.secrets.get("api_token"), Some("old-fixture"));
    assert!(!old_context.tls.allow_insecure_tls);
    assert_eq!(new_context.config["base_url"], "https://new.example.test/hook");
    assert_eq!(new_context.secrets.get("api_token"), Some("new-fixture"));
    assert_eq!(new_context.secrets.get("webhook_secret"), Some("keep-fixture"));
    assert_eq!(new_context.ssrf_policy.allowlist, ["new.example.test"]);
    assert!(new_context.tls.allow_insecure_tls);

    update!(committed {
        secrets_ciphertext: Some("invalid-ciphertext-fixture")
    })
    .await?;
    app.patch(&path)
        .acting_as(&owner)
        .json(json!({
            "config_json":{"base_url": "https://must-rollback.example.test"},
            "secrets":{"api_token":"must-not-replace"}, "allow_insecure_tls":false,
        }))
        .await
        .assert_status(500);
    let after_error = PluginInstallation::find_or_fail(id).await?;
    assert_eq!(after_error.config_json, committed.config_json);
    assert_eq!(after_error.secrets_ciphertext, committed.secrets_ciphertext);
    assert!(after_error.allow_insecure_tls);
    assert!(PluginService::build_context(&after_error).is_err());
    let dto = PluginService::installation_to_dto(&after_error, None);
    assert_eq!(dto["has_secrets"], true);
    assert_eq!(dto["secrets_unreadable"], true);
    Ok(())
}

const TEST_RSA_PKCS1_DER_B64: &str = "MIIEowIBAAKCAQEAl/aq3CF7bo6bolaSJqz7PSvPcEcZGfI8pEnxtV3k58FhOvd64GkwHjbLRgU3lqUrUdVDFWHbu+yP4Fx/F1/QNQ/TZWPYhjRJQyc5S9MT4nMsXSf97MSyyz0xNzK9aOWrT0tnrK6SV6cfn+h0xlvf8//k1VRA3sqtV9oZgGz95jLmMbzReyi5lxSOgXRvp3Rs6j0j8hkU22PEUKOFE4vC3n8Fdu140mY1APZSQcnBSRXvHwD3i6KNv5OuU0+xxbALOSBYp21uWwEPixcQAEoXW1XwCpg/GVb5NjgqQEVIktpr62ee6r4vhSGjdKn/iQl+Pkprzykg3eKkaLe6wpPqXwIDAQABAoIBAAkdI5kpLuhuCBp/26sTI8xC5OGEehZqx0VJJARvGavmlqi9L/LmjBq7yYwtAuz3gfYZ9riBEnceVHCty3eA6RFNni2OA+3kk+JBp3eLNL2Xj7kUjW+WSmzTAjEfy2lPoOsUCCc8nw0/ui9SdzJwTymolrZOo8dY23WR4Iapwr58BlXcGqPfGgUhHk6/RNak3DDf9bdmPM58j46wmzDHIUSBVs5lvdVvFy4Iw70kagtyrLwFFM2kYUOz2Fvd9FtKS6qC9fHIDulQPg5gSCd5UuG6lWNsOaakhMkeyjhki3NhbjVfqpJR7RuYJlsRR6l9nhcErsQY0xg9dhKFqcCXCd0CgYEAyIW+UbCzeSHk/jSrikAUZQEIu+PokG3AqJ/Gu4SBmJdrr4bALZREKH/DBiKy3WQhX3WvbHHs4A+jQpUldbI+mK9QLHdAVfZsf6TcdJEucnLUJjPZQk+cO9gBkt6K0m7Uo3/3LFP//uQyxF6zAGNV6AiDjPreJiEC1AJNAJBOd4sCgYEAwgGtxLv7qHU97eckTYW/AO0zU2r4+qkDZwgpKXkBG9/uvnWH6NmTHCklX7ttkXqtwE1VAcF6Fs3s1apo4HPLqFmCgYcHb8Z+6hD/mI0zQ4hwprMtQCSLZMeoD6KuEGjwi05uZkekAwCo7FvG8nYnSbQ+qV7axxWMIdDTovXgEv0CgYAUX9qFrGGgBjyhQ7LGWlp4JNHBXZfszOoNeCaWORF98qzDafqu5ujCALFNN0tbSWhGrcuERlMeNRiOlF75BYJsuyt3SSqlUWOW2KZ5xaKliFtcAlqp7TLftcP7K1eJqC886aywuVxChudNop2nhXBeIjdTpM3bq/EAn7c5PnBqnwKBgQCdDDbal0H08FOdjgr5JlekLF/sGyBJ6R9z/Es141pecjwVuZa3i8lmdnhmspbTuXeFwBQcQ77NTw11OWmEqLgoI61dpS0D8q8yU2hU2ZiyBnUKvOjYj7y3bFhDr/EwH4L5ghgke8HtHE+iZfj6tWLAa0R+XubDWlIB3cY0mM03EQKBgChx1T9/q6hFcfWmZNqHqjfV35pVM1/r8qk/YLUicxHaDq0W/qR6Lksol+/QgUY7OQGxeyLcot38h7DXGIKFPxvQbeGpWQ5IKUES9D+9sJucpca9w16VNKSwpMU96QrXgFVGg9XvU+3yDIGiV4aN9cHdt39TmzuW+hmCeLVy190c";
const TEST_RSA_N_B64U: &str = "l_aq3CF7bo6bolaSJqz7PSvPcEcZGfI8pEnxtV3k58FhOvd64GkwHjbLRgU3lqUrUdVDFWHbu-yP4Fx_F1_QNQ_TZWPYhjRJQyc5S9MT4nMsXSf97MSyyz0xNzK9aOWrT0tnrK6SV6cfn-h0xlvf8__k1VRA3sqtV9oZgGz95jLmMbzReyi5lxSOgXRvp3Rs6j0j8hkU22PEUKOFE4vC3n8Fdu140mY1APZSQcnBSRXvHwD3i6KNv5OuU0-xxbALOSBYp21uWwEPixcQAEoXW1XwCpg_GVb5NjgqQEVIktpr62ee6r4vhSGjdKn_iQl-Pkprzykg3eKkaLe6wpPqXw";
const TEST_RSA_E_B64U: &str = "AQAB";

async fn spawn_http_capture_server() -> (SocketAddr, Arc<Mutex<Vec<(String, String)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind local test server");
    let addr = listener.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = Arc::clone(&captured);

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let captured_inner = Arc::clone(&captured_clone);
            tokio::spawn(async move {
                let mut buf = vec![0_u8; 8192];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                let req_str = String::from_utf8_lossy(&buf[..n]).to_string();
                let (head, body) = req_str.split_once("\r\n\r\n").unwrap_or((&req_str, ""));
                captured_inner.lock().unwrap().push((head.to_owned(), body.to_owned()));
                let resp = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}";
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    (addr, captured)
}

#[derive(Clone)]
struct MockOidcClaims {
    sub: String,
    email: String,
    email_verified: bool,
    name: String,
    groups: Vec<String>,
}

async fn spawn_mock_oidc_idp(claims: Arc<Mutex<MockOidcClaims>>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock OIDC IdP");
    let addr = listener.local_addr().unwrap();
    let issuer = format!("http://127.0.0.1:{}", addr.port());
    let pending_nonces: Arc<Mutex<std::collections::HashMap<String, String>>> =
        Arc::new(Mutex::new(std::collections::HashMap::new()));

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let issuer = issuer.clone();
            let claims = Arc::clone(&claims);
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
                        let nonce = pending_nonces
                            .lock()
                            .unwrap()
                            .remove(&code)
                            .unwrap_or_else(|| "missing-nonce".to_owned());
                        let c = claims.lock().unwrap().clone();
                        let now_secs = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap()
                            .as_secs();
                        let exp = now_secs + 600;
                        let der = STANDARD.decode(TEST_RSA_PKCS1_DER_B64).unwrap();
                        let mut header = Header::new(Algorithm::RS256);
                        header.kid = Some("mock-key-1".to_owned());
                        let id_claims = json!({
                            "iss": issuer,
                            "sub": c.sub,
                            "aud": params.get("client_id").cloned().unwrap_or_else(|| "mock-client".to_owned()),
                            "exp": exp,
                            "nonce": nonce,
                            "email": c.email,
                            "email_verified": c.email_verified,
                            "name": c.name,
                            "groups": c.groups,
                        });
                        let jwt = encode(&header, &id_claims, &EncodingKey::from_rsa_der(&der)).unwrap();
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

async fn register_mock_nonce(addr: SocketAddr, code: &str, nonce: &str) {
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

#[laravel::test]
async fn setup_store_admin_sets_super_admin_and_local_auth_source(app: Application) -> laravel::Result<()> {
    app.post("/setup/admin")
        .json(json!({
            "name": "Root Break Glass",
            "email": "root-admin@example.com",
            "password": "StrongPassword123!",
            "password_confirmation": "StrongPassword123!",
            "locale": "en",
            "theme": "dark"
        }))
        .await
        .assert_redirect_to("/setup?step=2");

    let admin = User::first_where(User::email.eq("root-admin@example.com"))
        .await?
        .expect("setup admin created");
    assert!(admin.is_super_admin);
    assert_eq!(admin.auth_source, "local");

    // Break-glass super-admin cannot be suspended via admin suspension endpoint
    app.post(format!("/admin/users/{}/suspend", admin.id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn apps_hub_encrypted_secrets_ssrf_whitelist_ui_slots_and_automation_hook(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let member = User::factory().create().await?;
    let other_owner = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Hub Org", Some("hub-org")).await?;
    let _other_org = create_organization_with_defaults(&other_owner, "Other Hub Org", Some("other-hub")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "HUB", "name": "Hub Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("HUB"))
        .await?
        .unwrap();
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Verify Plugin UI Slots".to_owned(),
        description_json: None,
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec![],
        component_ids: vec![],
        fix_version_ids: vec![],
        affects_version_ids: vec![],
        automation_depth: 0,
    })
    .await?;

    // 1. SSRF Safety: default strict policy still blocks private/loopback/metadata; allowlist permits private LAN but NEVER cloud metadata
    assert!(validate_outbound_url("http://127.0.0.1:8080/hook").is_err());
    assert!(validate_outbound_url("http://169.254.169.254/latest/meta-data").is_err());
    assert!(validate_outbound_url_with_allowlist("http://10.20.5.10:8080/hook", &["10.20.0.0/16".to_owned()]).is_ok());
    assert!(
        validate_outbound_url_with_allowlist(
            "http://169.254.169.254/latest/meta-data",
            &["169.254.0.0/16".to_owned(), "*".to_owned()],
        )
        .is_err()
    );

    // 2. Non-admin blocked (403) from Apps Hub
    app.post("/admin/apps/install")
        .acting_as(&member)
        .json(json!({ "plugin_id": "dev-github" }))
        .await
        .assert_forbidden();

    // 3. Install plugins with encrypted secrets
    let installed = app
        .post("/admin/apps/install")
        .acting_as(&owner)
        .json(json!({
            "plugin_id": "dev-github",
            "config_json": { "default_repo": "acme/hub-platform", "legacy": {
                "endpoint": "https://hooks.example.test/private/hidden-url-fixture?key=secret",
                "headers": { "Authorization": "hidden-header-fixture" },
                "old_option": true
            } },
            "secrets": { "api_token": "ghp_super_secret_token_999" },
            "ssrf_allowlist": ["github.internal"]
        }))
        .await
        .assert_created()
        .json();
    assert!(installed.get("config_json").is_none());
    assert_eq!(installed["secret_fields_set"], json!(["api_token"]));

    app.post("/admin/apps/install")
        .acting_as(&owner)
        .json(json!({
            "plugin_id": "confluence-wiki",
            "project_id": project.id,
            "config_json": { "base_url": "https://wiki.example.com", "space_key": "HUB" },
            "secrets": { "api_token": "wiki-secret-123" }
        }))
        .await
        .assert_status(201);

    let gh_inst = PluginInstallation::first_where(
        PluginInstallation::organization_id.eq(org.id) & PluginInstallation::plugin_id.eq("dev-github"),
    )
    .await?
    .expect("dev-github installed");

    // Verify secret is encrypted at rest (`v1:...`), never plaintext
    let cipher_text = gh_inst.secrets_ciphertext.as_deref().expect("ciphertext stored");
    assert!(cipher_text.starts_with("v1:"));
    assert!(!cipher_text.contains("ghp_super_secret_token_999"));

    let mut legacy = gh_inst.clone();
    update!(legacy {
        health_message: Some("hidden-provider-error-fixture")
    })
    .await?;
    let update_response = app.patch(format!("/admin/apps/{}", gh_inst.id))
        .acting_as(&owner)
        .json(json!({"display_name": "Renamed GitHub", "config_json": {"legacy": {"old_option": null, "new_option": true}}}))
        .await.assert_ok().json();
    assert!(update_response.get("config_json").is_none());
    assert!(update_response.get("health_message").is_none());
    let saved = PluginInstallation::find_or_fail(gh_inst.id).await?;
    assert_eq!(saved.display_name, "Renamed GitHub");
    assert_eq!(saved.secrets_ciphertext.as_deref(), Some(cipher_text));
    assert_eq!(
        saved.config_json["legacy"]["endpoint"],
        gh_inst.config_json["legacy"]["endpoint"]
    );
    assert_eq!(
        saved.config_json["legacy"]["headers"],
        gh_inst.config_json["legacy"]["headers"]
    );
    assert!(saved.config_json["legacy"].get("old_option").is_none());
    assert_eq!(saved.config_json["legacy"]["new_option"], true);

    // Cross-org admin gets 404 managing org's plugin installation
    app.delete(format!("/admin/apps/{}", gh_inst.id))
        .acting_as(&other_owner)
        .await
        .assert_not_found();

    // Verify SecretCipher wrong AAD fails
    let cipher = SecretCipher::from_app_key("base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=").unwrap();
    let enc = cipher.encrypt_str("secret-val", b"org:1:plugin:dev-github").unwrap();
    assert!(cipher.decrypt_str(&enc, b"org:2:plugin:dev-github").is_err());

    // 4. Verify Admin/Integrations Hub props (M4 + M6 props, secrets redacted, LDAP_PASSWORD never exposed)
    let hub_res = app.get("/admin/integrations").acting_as(&owner).await;
    hub_res.assert_ok();
    let hub_inertia = hub_res.assert_inertia();
    assert_eq!(hub_inertia.page().component, "Admin/Integrations");
    hub_inertia
        .has("organization")
        .has("integrations")
        .has("catalog")
        .has("installations")
        .has("directoryConfigs")
        .has("oidcProviders")
        .has("oauthApps")
        .has("syncLogs")
        .has("deliveryLogs")
        .has("ldapEnvDefaults");

    let hub_json = serde_json::to_string(&hub_inertia.page().props).unwrap();
    assert!(!hub_json.contains("ghp_super_secret_token_999"));
    assert!(!hub_json.contains("wiki-secret-123"));
    assert!(!hub_json.contains("hidden-url-fixture"));
    assert!(!hub_json.contains("hidden-header-fixture"));
    assert!(!hub_json.contains("hidden-provider-error-fixture"));

    // Verify LdapEnvDefaults sanitization never includes bind_password
    let env_defaults = LdapEnvDefaults::from_lookup(|k| match k {
        "LDAP_URL" => Some("ldap://ldap.example.com:389".to_owned()),
        "LDAP_BASE_DN" => Some("dc=example,dc=com".to_owned()),
        "LDAP_USERNAME" => Some("cn=readonly,dc=example,dc=com".to_owned()),
        "LDAP_PASSWORD" => Some("TopSecretBindPass!".to_owned()),
        _ => None,
    });
    let sanitized_env = env_defaults.to_sanitized_json();
    assert_eq!(sanitized_env["has_bind_password"], true);
    assert!(!sanitized_env.to_string().contains("TopSecretBindPass!"));

    // 5. Health check endpoint updates health_status
    let health = app
        .post(format!("/admin/apps/{}/health-check", gh_inst.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(health["message"], "Integration health check passed.");
    let refreshed_gh = PluginInstallation::find_or_fail(gh_inst.id).await?;
    assert_eq!(refreshed_gh.health_status, "healthy");
    assert!(refreshed_gh.last_health_at.is_some());

    // 6. UI Extension Slots: Issue detail slots & Project sidebar tabs
    let issue_page = app.get(format!("/browse/{}", issue.key)).acting_as(&owner).await;
    issue_page.assert_ok();
    let issue_inertia = issue_page.assert_inertia();
    issue_inertia.has("pluginSlots");
    let slots = issue_inertia.page().props["pluginSlots"].as_array().unwrap();
    assert!(slots.iter().any(|s| s["slot_id"] == "github-issue-panel"));
    assert!(slots.iter().any(|s| s["slot_id"] == "github-create-branch"));
    assert!(slots.iter().any(|s| s["slot_id"] == "confluence-issue-panel"));
    assert!(slots.iter().any(|s| s["slot_id"] == "confluence-create-page"));

    let proj_page = app
        .get(format!("/projects/{}/issues", project.id))
        .acting_as(&owner)
        .await;
    proj_page.assert_ok();
    let proj_tabs = proj_page.assert_inertia().page().props["pluginSidebarTabs"]
        .as_array()
        .unwrap()
        .clone();
    assert!(proj_tabs.iter().any(|t| t["plugin_id"] == "dev-github"));
    assert!(proj_tabs.iter().any(|t| t["plugin_id"] == "confluence-wiki"));

    // Non-project page shares empty pluginSidebarTabs
    let work_page = app.get("/your-work").acting_as(&owner).await;
    work_page.assert_ok();
    assert_eq!(
        work_page.assert_inertia().page().props["pluginSidebarTabs"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    // Project plugin tab page renders Projects/PluginTab
    app.get(format!("/projects/{}/apps/dev-github", project.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Projects/PluginTab")
        .has("slotPayload");

    // 7. Automation Builder metadata includes pluginActions & AutomationRunWorkflow executes "plugin_action"
    let builder_res = app
        .get(format!("/projects/{}/automation/builder", project.id))
        .acting_as(&owner)
        .await;
    builder_res.assert_ok();
    let plugin_actions = builder_res.assert_inertia().page().props["metadata"]["pluginActions"]
        .as_array()
        .unwrap()
        .clone();
    assert!(plugin_actions.iter().any(|a| a["action_id"] == "dispatch_webhook"));

    let (hook_addr, captured_hooks) = spawn_http_capture_server().await;
    let hook_url = format!("http://127.0.0.1:{}/automation-hook", hook_addr.port());
    assert!(
        validate_outbound_url_for_delivery_with_allowlist(&hook_url, &["127.0.0.1".to_owned()])
            .await
            .is_ok()
    );

    let mut github = PluginInstallation::find_or_fail(gh_inst.id).await?;
    update!(github {
        ssrf_allowlist: laravel::db::Json(vec!["127.0.0.1".to_owned()])
    })
    .await?;
    assert!(
        PluginService::execute_automation_action(
            org.id,
            Some(project.id),
            "dev-github",
            "dispatch_github_event",
            json!({"url": hook_url})
        )
        .await
        .is_err()
    );
    assert!(captured_hooks.lock().unwrap().is_empty());
    let mut github_config = github.config_json.clone();
    github_config["base_url"] = json!(hook_url);
    update!(github {
        config_json: github_config
    })
    .await?;

    app.post("/admin/apps/install")
        .acting_as(&owner)
        .json(json!({
            "plugin_id": "outbound-webhooks",
            "config_json": { "base_url": hook_url },
            "secrets": { "bearer_token": "hook-bearer-xyz" },
            "ssrf_allowlist": ["127.0.0.1"]
        }))
        .await
        .assert_status(201);

    let rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Plugin Webhook Rule",
        trigger_type: "issue_created",
        trigger_config: json!({}),
        rule_tree: json!({
            "conditions": [],
            "branches": [],
            "actions": [{
                "type": "plugin_action",
                "plugin_id": "outbound-webhooks",
                "action_id": "dispatch_webhook",
                "params": {
                    "url": hook_url,
                    "message": "Created {{issue.key}}"
                }
            }]
        }),
        actor_user_id: owner.id,
        is_enabled: true,
    })
    .await?;

    dispatch_single_automation_rule(
        &rule,
        Some(issue.id),
        "issue_created",
        json!({ "event": "issue_created" }),
        0,
    )
    .await?;

    let finished_run = AutomationRuleRun::first_where(AutomationRuleRun::automation_rule_id.eq(rule.id))
        .await?
        .expect("automation rule run recorded");
    assert_eq!(finished_run.status, AutomationRunStatus::Success);

    {
        let requests = captured_hooks.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(
            requests[0]
                .0
                .to_ascii_lowercase()
                .contains("authorization: bearer hook-bearer-xyz")
        );
        assert!(requests[0].1.contains(&format!("Created {}", issue.key)));
    }

    let delivery_log = IntegrationDeliveryLog::first_where(
        IntegrationDeliveryLog::organization_id.eq(org.id) & IntegrationDeliveryLog::plugin_id.eq("outbound-webhooks"),
    )
    .await?
    .expect("delivery log recorded");
    assert_eq!(delivery_log.status_code, Some(200));
    assert!(delivery_log.target_url.is_none());
    assert_eq!(delivery_log.payload_excerpt, json!({}));
    assert!(delivery_log.error_message.is_none());

    for (plugin_id, config, secrets) in [
        (
            "dev-gitlab",
            json!({"base_url": hook_url}),
            json!({"api_token": "gitlab-fixture"}),
        ),
        (
            "slack-chatops",
            json!({"webhook_url": hook_url, "platform": "slack"}),
            json!({"bot_token": "chat-fixture"}),
        ),
    ] {
        app.post("/admin/apps/install")
            .acting_as(&owner)
            .json(json!({
                "plugin_id": plugin_id, "config_json": config, "secrets": secrets, "ssrf_allowlist": ["127.0.0.1"],
            }))
            .await
            .assert_status(201);
    }
    for (plugin_id, action_id) in [
        ("dev-github", "dispatch_github_event"),
        ("dev-gitlab", "trigger_gitlab_pipeline"),
        ("slack-chatops", "send_chat_message"),
        ("outbound-webhooks", "dispatch_webhook"),
    ] {
        assert!(
            PluginService::execute_automation_action(
                org.id,
                Some(project.id),
                plugin_id,
                action_id,
                json!({"url": format!("{hook_url}/unapproved"), "channel": "#ops"})
            )
            .await
            .is_err(),
            "{plugin_id}"
        );
    }
    assert_eq!(captured_hooks.lock().unwrap().len(), 1);

    for (plugin_id, action_id) in [
        ("dev-github", "dispatch_github_event"),
        ("dev-gitlab", "trigger_gitlab_pipeline"),
        ("slack-chatops", "send_chat_message"),
    ] {
        let result = PluginService::execute_automation_action(
            org.id,
            Some(project.id),
            plugin_id,
            action_id,
            json!({"url": hook_url, "channel": "#ops"}),
        )
        .await?;
        assert_eq!(result.status, "success");
    }
    {
        let requests = captured_hooks.lock().unwrap();
        assert_eq!(requests.len(), 4);
        assert!(
            requests[1]
                .0
                .to_ascii_lowercase()
                .contains("authorization: bearer ghp_super_secret_token_999")
        );
        assert!(
            requests[2]
                .0
                .to_ascii_lowercase()
                .contains("private-token: gitlab-fixture")
        );
        assert!(
            requests[3]
                .0
                .to_ascii_lowercase()
                .contains("authorization: bearer chat-fixture")
        );
    }

    let error = PluginService::execute_automation_action(
        org.id,
        Some(project.id),
        "outbound-webhooks",
        "invalid-action-secret-fixture",
        json!({"url": hook_url}),
    )
    .await
    .unwrap_err();
    assert!(!error.to_string().contains("invalid-action-secret-fixture"));
    let failed_log = IntegrationDeliveryLog::query()
        .filter(
            IntegrationDeliveryLog::organization_id.eq(org.id)
                & IntegrationDeliveryLog::plugin_id.eq("outbound-webhooks"),
        )
        .order_by(IntegrationDeliveryLog::id.desc())
        .first()
        .await?
        .unwrap();
    assert!(failed_log.target_url.is_none());
    assert_eq!(failed_log.payload_excerpt, json!({}));
    assert_eq!(
        failed_log.error_message.as_deref(),
        Some("Plugin automation action failed")
    );

    let admin = User::factory().create().await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: admin.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    let legacy = create!(IntegrationDeliveryLog {
        organization_id: org.id,
        plugin_id: "outbound-webhooks",
        direction: "outbound",
        event_name: "automation.legacy-action-secret",
        target_url: Some("https://example.com/legacy-target-secret"),
        payload_excerpt: json!({"detail":"legacy-payload-secret"}),
        error_message: Some("legacy-error-secret"),
        created_at: laravel::now(),
    })
    .await?;
    let unrelated = create!(IntegrationDeliveryLog {
        organization_id: org.id,
        plugin_id: "outbound-webhooks",
        direction: "outbound",
        event_name: "integration.check",
        target_url: Some("https://example.com/health"),
        payload_excerpt: json!({"detail":"health-check-detail"}),
        created_at: laravel::now(),
    })
    .await?;
    let legacy_chat = create!(IntegrationDeliveryLog {
        organization_id: org.id,
        plugin_id: "slack-chatops",
        direction: "outbound",
        event_name: "automation.send_chat_message",
        status_code: Some(502),
        payload_excerpt: json!({"channel":"private-channel-fixture"}),
        error_message: Some("provider-error-fixture"),
        created_at: laravel::now(),
    })
    .await?;
    let hub = app.get("/admin/integrations").acting_as(&admin).await;
    let hub = hub.assert_ok().assert_inertia();
    let logs = hub.page().props["deliveryLogs"].as_array().unwrap();
    let redacted = logs.iter().find(|log| log["id"] == json!(legacy.id)).unwrap();
    assert_eq!(redacted["event_name"], "automation.action");
    assert!(redacted["target_url"].is_null());
    assert_eq!(redacted["payload_excerpt"], json!({}));
    assert_eq!(redacted["error_message"], "Integration automation delivery failed");
    let chat = logs.iter().find(|log| log["id"] == json!(legacy_chat.id)).unwrap();
    assert_eq!(chat["event_name"], "automation.send_chat_message");
    assert_eq!(chat["status_code"], 502);
    assert_eq!(chat["payload_excerpt"], json!({}));
    assert_eq!(chat["error_message"], "Integration automation delivery failed");
    let unchanged = logs.iter().find(|log| log["id"] == json!(unrelated.id)).unwrap();
    assert_eq!(unchanged["payload_excerpt"]["detail"], "health-check-detail");

    // Verify plugin secrets helper round-trip
    let inst_ref = PluginInstallation::find_or_fail(gh_inst.id).await?;
    let ctx = PluginService::build_context(&inst_ref).unwrap();
    assert_eq!(ctx.secrets.get("api_token"), Some("ghp_super_secret_token_999"));

    Ok(())
}

#[laravel::test]
async fn oidc_sso_discovery_login_group_mapping_and_break_glass_guard(app: Application) -> laravel::Result<()> {
    let super_admin = create!(User::factory() {
        email: "breakglass-super@example.com",
        password: "LocalBreakGlassPassword!",
        auth_source: "local",
        is_super_admin: true,
    })
    .await?;
    let org = create_organization_with_defaults(&super_admin, "OIDC Org", Some("oidc-org")).await?;

    // Unmapped manual group should be preserved on OIDC login
    let manual_group = create!(Group {
        organization_id: org.id,
        name: "Manual Team",
        slug: "manual-team",
        is_system: false,
    })
    .await?;

    let claims_state = Arc::new(Mutex::new(MockOidcClaims {
        sub: "oidc-sub-alice".to_owned(),
        email: "alice.oidc@example.com".to_owned(),
        email_verified: true,
        name: "Alice OIDC".to_owned(),
        groups: vec!["eng-devs".to_owned()],
    }));
    let idp_addr = spawn_mock_oidc_idp(Arc::clone(&claims_state)).await;
    let base_idp = format!("http://127.0.0.1:{}", idp_addr.port());

    // SSRF check blocks 127.0.0.1 without allowlist
    app.post("/admin/oidc-providers")
        .acting_as(&super_admin)
        .json(json!({
            "name": "Blocked Local OIDC",
            "slug": "blocked-oidc",
            "issuer_url": base_idp,
            "discovery_url": format!("{base_idp}/.well-known/openid-configuration"),
            "client_id": "mock-client"
        }))
        .await
        .assert_invalid(&["issuer_url"]);

    // Create OIDC provider with 127.0.0.1 allowlist
    app.post("/admin/oidc-providers")
        .acting_as(&super_admin)
        .json(json!({
            "name": "Corporate Mock OIDC",
            "slug": "corp-oidc",
            "provider_preset": "keycloak",
            "issuer_url": base_idp,
            "discovery_url": format!("{base_idp}/.well-known/openid-configuration"),
            "client_id": "mock-client",
            "client_secret": "mock-oidc-secret",
            "ssrf_allowlist": ["127.0.0.1"],
            "group_claim": "groups",
            "group_mapping": {
                "eng-devs": "developers",
                "platform-admins": "site-admins"
            },
            "auto_provision": true,
            "is_active": true
        }))
        .await
        .assert_status(201);

    let provider = OidcProvider::first_where(OidcProvider::slug.eq("corp-oidc"))
        .await?
        .expect("OIDC provider saved");
    assert!(provider.client_secret_ciphertext.is_some());

    // Test discovery endpoint
    let disc_res = app
        .post(format!("/admin/oidc-providers/{}/test-discovery", provider.id))
        .acting_as(&super_admin)
        .json(json!({}))
        .await
        .assert_ok()
        .json();
    assert_eq!(disc_res["ok"], true);
    assert_eq!(disc_res["jwks_key_count"], 1);

    // Default guest login page uses sso_button mode (no cross-tenant OIDC enumeration)
    let default_login = app.get("/login").await;
    default_login.assert_ok();
    let default_props = default_login.assert_inertia().page().props.clone();
    assert_eq!(default_props["hasSsoProviders"], true);
    assert_eq!(default_props["oidcProviders"], json!([]));
    assert!(
        !serde_json::to_string(&default_props)
            .unwrap()
            .contains("mock-oidc-secret")
    );

    // Org-scoped login page exposes sanitized OIDC provider for that org (zero secrets)
    let login_page = app.get(format!("/login/org/{}", org.slug)).await;
    login_page.assert_ok();
    let login_props = login_page.assert_inertia().page().props.clone();
    assert_eq!(login_props["oidcProviders"][0]["slug"], "corp-oidc");
    assert!(
        !serde_json::to_string(&login_props)
            .unwrap()
            .contains("mock-oidc-secret")
    );

    // 1. OIDC Redirect -> generates state, nonce, PKCE S256
    let redir_res = app.get("/auth/oidc/corp-oidc/redirect").await;
    redir_res.assert_redirect();
    let location = redir_res.header("location").expect("redirect location header");
    let parsed_auth_url = url::Url::parse(location).unwrap();
    let query_map: std::collections::HashMap<String, String> = parsed_auth_url.query_pairs().into_owned().collect();
    let _state = query_map.get("state").cloned().unwrap();
    let nonce = query_map.get("nonce").cloned().unwrap();
    assert_eq!(query_map.get("code_challenge_method").map(String::as_str), Some("S256"));

    // Register nonce with mock IdP for code "code-alice-1"
    register_mock_nonce(idp_addr, "code-alice-1", &nonce).await;

    // State mismatch -> 403
    app.get("/auth/oidc/corp-oidc/callback?code=code-alice-1&state=wrong-state")
        .with_cookies_from(&redir_res)
        .await
        .assert_forbidden();

    // Re-initiate redirect so fresh session state/nonce is present
    let redir_res2 = app.get("/auth/oidc/corp-oidc/redirect").await;
    redir_res2.assert_redirect();
    let parsed2 = url::Url::parse(redir_res2.header("location").unwrap()).unwrap();
    let q2: std::collections::HashMap<String, String> = parsed2.query_pairs().into_owned().collect();
    let state2 = q2.get("state").cloned().unwrap();
    let nonce2 = q2.get("nonce").cloned().unwrap();
    register_mock_nonce(idp_addr, "code-alice-2", &nonce2).await;

    // Successful OIDC callback -> JIT provisions Alice + maps "eng-devs" -> "developers" group
    let cb_res = app
        .get(format!(
            "/auth/oidc/corp-oidc/callback?code=code-alice-2&state={state2}"
        ))
        .with_cookies_from(&redir_res2)
        .await;
    cb_res.assert_redirect_to("/your-work");

    let alice = User::first_where(User::email.eq("alice.oidc@example.com"))
        .await?
        .expect("OIDC user provisioned");
    assert_eq!(alice.auth_source, "oidc");
    assert!(alice.password.is_none());
    cb_res.assert_authenticated_as(&alice);

    let dev_group = Group::first_where(Group::organization_id.eq(org.id) & Group::slug.eq("developers"))
        .await?
        .expect("developers group created by OIDC mapping");
    assert!(
        GroupMember::query()
            .filter(GroupMember::group_id.eq(dev_group.id) & GroupMember::user_id.eq(alice.id))
            .exists()
            .await?
    );

    // Add Alice to manual unmapped group, then re-login with empty OIDC groups -> unmapped group MUST be preserved
    create!(GroupMember {
        group_id: manual_group.id,
        user_id: alice.id,
        created_at: laravel::now(),
    })
    .await?;
    {
        let mut c = claims_state.lock().unwrap();
        c.groups = vec![];
    }
    let redir_res3 = app.get("/auth/oidc/corp-oidc/redirect").await;
    let parsed3 = url::Url::parse(redir_res3.header("location").unwrap()).unwrap();
    let q3: std::collections::HashMap<String, String> = parsed3.query_pairs().into_owned().collect();
    register_mock_nonce(idp_addr, "code-alice-3", &q3["nonce"]).await;
    app.get(format!(
        "/auth/oidc/corp-oidc/callback?code=code-alice-3&state={}",
        q3["state"]
    ))
    .with_cookies_from(&redir_res3)
    .await
    .assert_redirect_to("/your-work");

    assert!(
        !GroupMember::query()
            .filter(GroupMember::group_id.eq(dev_group.id) & GroupMember::user_id.eq(alice.id))
            .exists()
            .await?
    );
    assert!(
        GroupMember::query()
            .filter(GroupMember::group_id.eq(manual_group.id) & GroupMember::user_id.eq(alice.id))
            .exists()
            .await?
    );

    // 2. Unverified email linking guard
    let _local_member = create!(User::factory() {
        email: "unverified-victim@example.com",
        password: "password123",
    })
    .await?;
    {
        let mut c = claims_state.lock().unwrap();
        c.sub = "oidc-sub-unverified".to_owned();
        c.email = "unverified-victim@example.com".to_owned();
        c.email_verified = false;
    }
    let redir_u = app.get("/auth/oidc/corp-oidc/redirect").await;
    let pu = url::Url::parse(redir_u.header("location").unwrap()).unwrap();
    let qu: std::collections::HashMap<String, String> = pu.query_pairs().into_owned().collect();
    register_mock_nonce(idp_addr, "code-unverified", &qu["nonce"]).await;
    app.get(format!(
        "/auth/oidc/corp-oidc/callback?code=code-unverified&state={}",
        qu["state"]
    ))
    .with_cookies_from(&redir_u)
    .await
    .assert_redirect_to("/login")
    .assert_guest();

    // 3. Break-glass local super-admin takeover block even when email_verified == true
    {
        let mut c = claims_state.lock().unwrap();
        c.sub = "oidc-sub-takeover".to_owned();
        c.email = "breakglass-super@example.com".to_owned();
        c.email_verified = true;
    }
    let redir_bg = app.get("/auth/oidc/corp-oidc/redirect").await;
    let pbg = url::Url::parse(redir_bg.header("location").unwrap()).unwrap();
    let qbg: std::collections::HashMap<String, String> = pbg.query_pairs().into_owned().collect();
    register_mock_nonce(idp_addr, "code-takeover", &qbg["nonce"]).await;
    app.get(format!(
        "/auth/oidc/corp-oidc/callback?code=code-takeover&state={}",
        qbg["state"]
    ))
    .with_cookies_from(&redir_bg)
    .await
    .assert_redirect_to("/login")
    .assert_guest();

    assert!(
        ExternalIdentity::first_where(ExternalIdentity::user_id.eq(super_admin.id))
            .await?
            .is_none()
    );

    Ok(())
}

#[laravel::test]
async fn oauth_3lo_authorize_token_scope_enforcement_and_refresh_rotation(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "OAuth 3LO Org", Some("oauth-3lo")).await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "OA", "name": "OAuth Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("OA"))
        .await?
        .unwrap();

    // 1. Admin creates confidential OAuth 3LO app
    let create_res = app
        .post("/admin/oauth-apps")
        .acting_as(&owner)
        .json(json!({
            "name": "CI Sync Bot",
            "description": "Reads projects and writes issues",
            "redirect_uris": ["https://client.example.test/cb"],
            "allowed_scopes": ["read:user", "read:projects", "write:issues", "offline_access"],
            "is_confidential": true
        }))
        .await
        .assert_status(201)
        .json();

    let client_id = create_res["app"]["client_id"].as_str().unwrap().to_owned();
    let client_secret = create_res["client_secret"].as_str().unwrap().to_owned();
    let app_id = create_res["app"]["id"].as_u64().unwrap();

    // 2. Exact redirect_uri validation: mismatch rejected (400)
    app.get(format!(
        "/oauth/authorize?client_id={client_id}&redirect_uri=https://evil.example.test/cb&response_type=code&scope=read:user"
    ))
    .acting_as(&owner)
    .await
    .assert_status(400);

    // 3. Public client without PKCE S256 rejected (400)
    let pub_res = app
        .post("/admin/oauth-apps")
        .acting_as(&owner)
        .json(json!({
            "name": "CLI Public App",
            "redirect_uris": ["http://127.0.0.1:9999/cb"],
            "allowed_scopes": ["read:user"],
            "is_confidential": false
        }))
        .await
        .assert_status(201)
        .json();
    let pub_client_id = pub_res["app"]["client_id"].as_str().unwrap().to_owned();
    app.get(format!(
        "/oauth/authorize?client_id={pub_client_id}&redirect_uri=http://127.0.0.1:9999/cb&response_type=code&scope=read:user"
    ))
    .acting_as(&owner)
    .await
    .assert_status(400);

    // 4. Confidential app consent screen + PKCE S256
    let (verifier, challenge) = generate_pkce_s256_pair();
    app.get(format!(
        "/oauth/authorize?client_id={client_id}&redirect_uri=https://client.example.test/cb&response_type=code&scope=read:user%20read:projects%20write:issues%20offline_access&state=st123&code_challenge={challenge}&code_challenge_method=S256"
    ))
    .acting_as(&owner)
    .await
    .assert_ok()
    .assert_inertia()
    .component("Auth/OAuthConsent")
    .equals("app.name", "CI Sync Bot");

    // Deny redirects with error=access_denied
    let deny_res = app
        .post("/oauth/authorize")
        .acting_as(&owner)
        .json(json!({
            "client_id": client_id,
            "redirect_uri": "https://client.example.test/cb",
            "scope": "read:user",
            "state": "st-deny",
            "approve": false
        }))
        .await;
    deny_res.assert_redirect();
    assert!(deny_res.header("location").unwrap().contains("error=access_denied"));

    // Inertia browser XHR submissions return 409 + X-Inertia-Location for both deny & approve
    let inertia_deny_res = app
        .post("/oauth/authorize")
        .acting_as(&owner)
        .header("X-Inertia", "true")
        .json(json!({
            "client_id": client_id,
            "redirect_uri": "https://client.example.test/cb",
            "scope": "read:user",
            "state": "st-inertia-deny",
            "approved": false,
            "decision": "deny"
        }))
        .await;
    inertia_deny_res.assert_status(409);
    let inertia_deny_loc = inertia_deny_res.header("x-inertia-location").unwrap();
    assert!(inertia_deny_loc.contains("error=access_denied"));
    assert!(inertia_deny_loc.contains("state=st-inertia-deny"));

    let inertia_approve_res = app
        .post("/oauth/authorize")
        .acting_as(&owner)
        .header("X-Inertia", "true")
        .json(json!({
            "client_id": client_id,
            "redirect_uri": "https://client.example.test/cb",
            "scope": "read:user",
            "state": "st-inertia-ok",
            "approved": true,
            "decision": "approve"
        }))
        .await;
    inertia_approve_res.assert_status(409);
    let inertia_approve_loc = inertia_approve_res.header("x-inertia-location").unwrap();
    assert!(inertia_approve_loc.contains("code=jc_code_"));
    assert!(inertia_approve_loc.contains("state=st-inertia-ok"));

    // Approve issues authorization code
    let approve_res = app
        .post("/oauth/authorize")
        .acting_as(&owner)
        .json(json!({
            "client_id": client_id,
            "redirect_uri": "https://client.example.test/cb",
            "scope": "read:user read:projects write:issues offline_access",
            "state": "st123",
            "code_challenge": challenge,
            "code_challenge_method": "S256",
            "approve": true
        }))
        .await;
    approve_res.assert_redirect();
    let redir_loc = approve_res.header("location").unwrap();
    let redir_url = url::Url::parse(redir_loc).unwrap();
    let params: std::collections::HashMap<String, String> = redir_url.query_pairs().into_owned().collect();
    let code = params["code"].clone();
    assert_eq!(params["state"], "st123");

    // 5. POST /oauth/token is CSRF-exempt and enforces atomic single-use code consumption
    let req1 = app.post("/oauth/token").form([
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", "https://client.example.test/cb"),
        ("client_id", client_id.as_str()),
        ("client_secret", client_secret.as_str()),
        ("code_verifier", verifier.as_str()),
    ]);
    let req2 = app.post("/oauth/token").form([
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", "https://client.example.test/cb"),
        ("client_id", client_id.as_str()),
        ("client_secret", client_secret.as_str()),
        ("code_verifier", verifier.as_str()),
    ]);
    let (tok_r1, tok_r2) = tokio::join!(req1, req2);
    let statuses = [tok_r1.status().as_u16(), tok_r2.status().as_u16()];
    assert!(
        statuses.contains(&200) && statuses.contains(&400),
        "Expected atomic single-use code consumption (one 200, one 400), got {statuses:?}"
    );
    let token_json = if tok_r1.status().as_u16() == 200 {
        tok_r1.json()
    } else {
        tok_r2.json()
    };

    let access_token = token_json["access_token"].as_str().unwrap().to_owned();
    let refresh_token = token_json["refresh_token"].as_str().unwrap().to_owned();
    assert!(access_token.starts_with("jco_"));
    assert!(refresh_token.starts_with("jcr_"));

    // 6. Exact scope enforcement across /api/v1/* (403 insufficient scope vs 200/201 allowed vs 401 inactive app)
    app.get("/api/v1/me").token(&access_token).await.assert_ok();

    app.get("/api/v1/projects").token(&access_token).await.assert_ok();

    // Missing write:projects -> 403 Forbidden (NOT 401!)
    app.post("/api/v1/projects")
        .token(&access_token)
        .json(json!({ "key": "DENY", "name": "Denied Project" }))
        .await
        .assert_forbidden();

    // Missing read:issues -> 403 Forbidden
    app.get("/api/v1/issues/search?cql=project%20%3D%20OA")
        .token(&access_token)
        .await
        .assert_forbidden();

    // Granted write:issues -> 201 Created
    app.post("/api/v1/issues")
        .token(&access_token)
        .json(json!({ "project_id": project.id, "summary": "Created via 3LO OAuth" }))
        .await
        .assert_status(201);

    // Disabling OAuthApp immediately rejects token with 401 Unauthorized
    app.patch(format!("/admin/oauth-apps/{app_id}"))
        .acting_as(&owner)
        .json(json!({ "is_active": false }))
        .await
        .assert_ok();
    app.get("/api/v1/me").token(&access_token).await.assert_unauthorized();

    // Re-enable app and rotate refresh token
    app.patch(format!("/admin/oauth-apps/{app_id}"))
        .acting_as(&owner)
        .json(json!({ "is_active": true }))
        .await
        .assert_ok();

    let refresh_res = app
        .post("/oauth/token")
        .json(json!({
            "grant_type": "refresh_token",
            "refresh_token": refresh_token,
            "client_id": client_id,
            "client_secret": client_secret
        }))
        .await
        .assert_ok()
        .json();
    let new_access = refresh_res["access_token"].as_str().unwrap().to_owned();
    let new_refresh = refresh_res["refresh_token"].as_str().unwrap().to_owned();
    assert_ne!(new_access, access_token);
    assert_ne!(new_refresh, refresh_token);

    // Old refresh token is invalidated
    app.post("/oauth/token")
        .json(json!({
            "grant_type": "refresh_token",
            "refresh_token": refresh_token,
            "client_id": client_id,
            "client_secret": client_secret
        }))
        .await
        .assert_status(400);

    // Old access token was rotated out -> 401; new access token -> 200
    app.get("/api/v1/me").token(&access_token).await.assert_unauthorized();
    app.get("/api/v1/me").token(&new_access).await.assert_ok();
    assert!(OauthAccessToken::query().exists().await?);

    Ok(())
}

#[laravel::test]
async fn directory_group_mapping_scheduler_and_break_glass_local_login_with_unreachable_ldap(
    app: Application,
) -> laravel::Result<()> {
    let super_admin = create!(User::factory() {
        email: "super-breakglass@example.com",
        password: "BreakGlassPassword99!",
        auth_source: "local",
        is_super_admin: true,
    })
    .await?;
    let member = create!(User::factory() {
        email: "ldap-mapped-user@example.com",
        auth_source: "ldap",
    })
    .await?;
    let org = create_organization_with_defaults(&super_admin, "Dir Org", Some("dir-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    // Unmapped manual group + mapped group -> PermissionScheme ProjectRole grant
    let manual_group = create!(Group {
        organization_id: org.id,
        name: "Manual Security Guild",
        slug: "manual-security",
        is_system: false,
    })
    .await?;
    create!(GroupMember {
        group_id: manual_group.id,
        user_id: member.id,
        created_at: laravel::now(),
    })
    .await?;

    let mapping = json!({
        "cn=developers,ou=groups,dc=example,dc=com": "developers",
        "Platform Admins": "site-admins"
    });
    reconcile_user_mapped_groups(
        org.id,
        member.id,
        &["cn=Developers,ou=groups,dc=example,dc=com".to_owned()],
        &mapping,
    )
    .await?;

    let dev_group = Group::first_where(Group::organization_id.eq(org.id) & Group::slug.eq("developers"))
        .await?
        .expect("developers group resolved");
    assert!(
        GroupMember::query()
            .filter(GroupMember::group_id.eq(dev_group.id) & GroupMember::user_id.eq(member.id))
            .exists()
            .await?
    );
    assert!(
        GroupMember::query()
            .filter(GroupMember::group_id.eq(manual_group.id) & GroupMember::user_id.eq(member.id))
            .exists()
            .await?
    );

    // Grant ProjectRole via SubjectType::Group -> member gets BrowseProjects via mapped LDAP group
    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Group Role Scheme",
        is_default: false,
    })
    .await?;
    let devs_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .unwrap();
    create!(PermissionSchemeGrant {
        permission_scheme_id: scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::ProjectRole,
        grantee_id: Some(devs_role.id),
    })
    .await?;
    let project = create!(Project {
        organization_id: org.id,
        key: "LDAP",
        name: "LDAP Perm Project",
        template: ProjectTemplate::Scrum,
        lead_id: Some(super_admin.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: scheme.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: devs_role.id,
        subject_type: SubjectType::Group,
        subject_id: dev_group.id,
    })
    .await?;
    assert_eq!(
        PermissionService::authorize_project(&member, &project, ProjectPermission::BrowseProjects).await?,
        Access::allow()
    );

    // Configure an unreachable active LDAP directory (closed port on 127.0.0.1)
    let dir_cfg = create!(DirectoryConfig {
        organization_id: org.id,
        name: "Unreachable Corp LDAP",
        ldap_url: "ldap://127.0.0.1:19389",
        tls_mode: "none",
        ssrf_allowlist: DbJson(vec!["127.0.0.1".to_owned()]),
        base_dn: "dc=example,dc=com",
        user_filter: "(uid={login})",
        group_filter: "(objectClass=groupOfNames)",
        sync_cron: "* * * * *",
        is_active: true,
    })
    .await?;

    // Break-glass local super-admin MUST still log in via POST /login while LDAP is unreachable
    app.post("/login")
        .form([
            ("email", "super-breakglass@example.com"),
            ("password", "BreakGlassPassword99!"),
        ])
        .await
        .assert_redirect_to("/your-work")
        .assert_authenticated_as(&super_admin);

    // Scheduler dispatches SyncDirectoryJob once per minute with dedup
    let queue = queue::fake();
    let count1 = dispatch_due_directory_syncs().await?;
    assert_eq!(count1, 1);
    queue.assert_pushed_where::<SyncDirectoryJob>(|job| job.directory_config_id == dir_cfg.id);

    let mut cfg_mut = dir_cfg.clone();
    update!(cfg_mut {
        last_synced_at: Some(laravel::now()),
    })
    .await?;
    let count2 = dispatch_due_directory_syncs().await?;
    assert_eq!(count2, 0);

    Ok(())
}

#[laravel::test]
async fn directory_sync_preserves_manual_suspension_and_normalizes_tls_mode(app: Application) -> laravel::Result<()> {
    let admin = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&admin, "Manual Susp Org", Some("manual-susp")).await?;

    // 1. tls_mode normalization ("starttls" -> "start_tls")
    let dir_res = app
        .post("/admin/directories")
        .acting_as(&admin)
        .json(json!({
            "name": "Norm LDAP",
            "ldap_url": "ldap://ldap.example.com:389",
            "tls_mode": "starttls",
            "base_dn": "dc=example,dc=com"
        }))
        .await
        .assert_status(201)
        .json();
    assert_eq!(dir_res["tls_mode"], "start_tls");

    let mut dir_cfg = DirectoryConfig::find_or_fail(dir_res["id"].as_u64().unwrap()).await?;

    // 2. Provision two LDAP users via snapshot
    let snap_active = DirectorySnapshot {
        users: vec![
            DirectoryUser {
                external_subject: "uid=manual-bob,dc=example,dc=com".to_owned(),
                username: "manual-bob".to_owned(),
                email: "manual-bob@example.com".to_owned(),
                display_name: "Manual Bob".to_owned(),
                job_title: None,
                department: None,
                avatar_bytes: None,
                is_disabled: false,
                groups: vec![],
                raw_attributes: json!({}),
            },
            DirectoryUser {
                external_subject: "uid=dir-carol,dc=example,dc=com".to_owned(),
                username: "dir-carol".to_owned(),
                email: "dir-carol@example.com".to_owned(),
                display_name: "Dir Carol".to_owned(),
                job_title: None,
                department: None,
                avatar_bytes: None,
                is_disabled: false,
                groups: vec![],
                raw_attributes: json!({}),
            },
        ],
        groups: vec![],
        warnings: vec![],
    };
    apply_directory_snapshot(&mut dir_cfg, &snap_active, "manual").await?;

    let bob = User::first_where(User::email.eq("manual-bob@example.com"))
        .await?
        .unwrap();
    let carol = User::first_where(User::email.eq("dir-carol@example.com"))
        .await?
        .unwrap();

    // Admin manually suspends Bob (`suspended_by_directory == false`)
    app.post(format!("/admin/users/{}/suspend", bob.id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_ok();

    let bob_ei = ExternalIdentity::first_where(ExternalIdentity::user_id.eq(bob.id))
        .await?
        .unwrap();
    assert!(!bob_ei.suspended_by_directory);

    // 3. Subsequent snapshot has BOTH Bob and Carol disabled on LDAP
    let snap_disabled = DirectorySnapshot {
        users: vec![
            DirectoryUser {
                is_disabled: true,
                ..snap_active.users[0].clone()
            },
            DirectoryUser {
                is_disabled: true,
                ..snap_active.users[1].clone()
            },
        ],
        groups: vec![],
        warnings: vec![],
    };
    apply_directory_snapshot(&mut dir_cfg, &snap_disabled, "manual").await?;

    // Bob MUST keep suspended_by_directory == false (manual suspension preserved), Carol gets suspended_by_directory == true
    let bob_ei_after = ExternalIdentity::first_where(ExternalIdentity::user_id.eq(bob.id))
        .await?
        .unwrap();
    let carol_ei_after = ExternalIdentity::first_where(ExternalIdentity::user_id.eq(carol.id))
        .await?
        .unwrap();
    assert!(!bob_ei_after.suspended_by_directory);
    assert!(carol_ei_after.suspended_by_directory);

    // 4. Subsequent snapshot re-enables both on LDAP: Carol reactivates, Bob stays manually suspended!
    apply_directory_snapshot(&mut dir_cfg, &snap_active, "manual").await?;

    let bob_reloaded = User::find_or_fail(bob.id).await?;
    let carol_reloaded = User::find_or_fail(carol.id).await?;
    assert!(bob_reloaded.suspended_at.is_some());
    assert!(carol_reloaded.suspended_at.is_none());

    let _ = org;
    Ok(())
}

#[laravel::test]
async fn directory_sync_can_remove_missing_people_from_one_organization(_app: Application) -> laravel::Result<()> {
    let admin = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&admin, "Narrowed Org", Some("narrowed-org")).await?;
    let other_org = create_organization_with_defaults(&admin, "Other Org", Some("other-org")).await?;
    let mut directory = create!(DirectoryConfig {
        organization_id: org.id,
        name: "Company LDAP",
        ldap_url: "ldap://ldap.example.com:389",
        base_dn: "dc=example,dc=com",
        user_filter: "(uid={login})",
        group_filter: "(objectClass=groupOfNames)",
        auto_provision: true,
        auto_suspend: true,
        remove_missing: true,
    })
    .await?;
    let person = |name: &str| DirectoryUser {
        external_subject: format!("uid={name},dc=example,dc=com"),
        username: name.to_owned(),
        email: format!("{name}@example.com"),
        display_name: name.to_owned(),
        job_title: None,
        department: None,
        avatar_bytes: None,
        is_disabled: false,
        groups: vec![],
        raw_attributes: json!({}),
    };
    let snapshot = |users: Vec<DirectoryUser>| DirectorySnapshot {
        users,
        groups: vec![],
        warnings: vec![],
    };
    let everyone = snapshot(vec![person("stays"), person("leaves"), person("owns")]);
    apply_directory_snapshot(&mut directory, &everyone, "manual").await?;

    let leaver = User::first_where(User::email.eq("leaves@example.com")).await?.unwrap();
    let owner = User::first_where(User::email.eq("owns@example.com")).await?.unwrap();
    create!(OrganizationMember {
        organization_id: other_org.id,
        user_id: leaver.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    let mut ownership = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(owner.id),
    )
    .await?
    .unwrap();
    update!(ownership { role: OrgRole::Owner }).await?;
    let belongs = async |organization_id: u64, user_id: u64| {
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(organization_id) & OrganizationMember::user_id.eq(user_id))
            .exists()
            .await
    };

    // An empty answer never removes anyone.
    apply_directory_snapshot(&mut directory, &snapshot(vec![]), "manual").await?;
    assert!(belongs(org.id, leaver.id).await?);

    let narrowed = snapshot(vec![person("stays")]);
    let summary = apply_directory_snapshot(&mut directory, &narrowed, "manual").await?;
    assert_eq!((summary.users_removed, summary.users_suspended), (1, 0));
    assert!(!belongs(org.id, leaver.id).await?);
    assert!(belongs(other_org.id, leaver.id).await?);
    assert!(belongs(org.id, owner.id).await?);
    assert!(User::find_or_fail(leaver.id).await?.suspended_at.is_none());

    // Coming back into the directory restores the same account.
    apply_directory_snapshot(&mut directory, &everyone, "manual").await?;
    assert!(belongs(org.id, leaver.id).await?);
    assert_eq!(
        User::query()
            .filter(User::email.eq("leaves@example.com"))
            .count()
            .await?,
        1
    );
    Ok(())
}
