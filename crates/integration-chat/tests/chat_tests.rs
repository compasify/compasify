use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer, SigningKey};
use hmac::{Hmac, Mac};
use integration_chat::{
    CHATOPS_PLUGIN_ID, ChatCommandAction, ChatInteractionAction, ChatNotificationPayload, ChatOpsPlugin, ChatPlatform,
    extract_slack_link_shared_urls, extract_unfurl_issue_keys, format_command_response, format_notification_payload,
    format_unfurl_payload, parse_interaction, parse_jira_command_text, parse_slash_command, verify_discord_ed25519,
    verify_mattermost_token, verify_platform_webhook, verify_slack_signature, verify_teams_hmac,
};
use integration_sdk::{
    ChatMessageInput, ChatProvider, ChatSlashCommandInput, ChatUnfurlIssue, IntegrationPlugin, PluginCategory,
    PluginContext, PluginHealthState, SdkError, SecretMap, SelfHostedTlsConfig, SsrfPolicy,
};
use rustls::ServerConfig;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

type HmacSha256 = Hmac<Sha256>;

// Test-only dummy Root CA & localhost leaf cert/key (valid 2026-2095, SAN: DNS:localhost, IP:127.0.0.1).
const TEST_CA_PEM: &str = "\
-----BEGIN CERTIFICATE-----
MIIDFDCCAfygAwIBAgIUSxorPnHJ04VU/tKq/SpIVSa5hMEwDQYJKoZIhvcNAQEL
BQAwITEfMB0GA1UEAwwWSmlyYUNyYWZ0IFRlc3QgUm9vdCBDQTAgFw0yNjEyMTAx
OTI2MjlaGA8yMDk1MDUyMjE5MjYyOVowITEfMB0GA1UEAwwWSmlyYUNyYWZ0IFRl
c3QgUm9vdCBDQTCCASIwDQYJKoZIhvcNAQEBBQADggEPADCCAQoCggEBANC25J+z
cwfSFP7Z6LzXJlGaaDYIbLWS1tAuxOAIYJggV6PhDKeK1G/RKzHoaB/38yKYga31
TgJh8mk+hiZn7lLKhuVA7JKU46N22gqdXQOlbDDRZoid48dj03o295vpx6Dm1mNs
Pr4FYNvunQm8vrKg6ZF047+DjflFB56sJpVz66KxN8C+zr66kp0bXNqig7tEpccO
3RjQjQ4EIOxvA1UuudhhBppiTz5TGwm0f5lGcEa7spAZvvvKaHeIAvB7pwR+Tmlx
bFKTCNc8JdzS+pIyUxrMRQRilXWbAWwsMOyaSznuk7AthjPfYz5aaD30rxboOApm
qwhfK+hlWIFbresCAwEAAaNCMEAwDwYDVR0TAQH/BAUwAwEB/zAOBgNVHQ8BAf8E
BAMCAQYwHQYDVR0OBBYEFAdM14R9OhyNlomW3TXE0cx6dIISMA0GCSqGSIb3DQEB
CwUAA4IBAQBeOyhv8+P4I+qsgFfqerdZRGkNsEUZctiL27Xb0qoN02xBrul/D/wm
rIA9BG1YWdM7zSiYepUuYG9yXGYJ6Z2LiD8Wwx8uhLcEdGItQfCe6ntxjbvOhCgG
bAKTzJJX2QsS+TRd/9F6xFdeoL8hss+dVbBJAQYJcIi7+1uL/0zxqd1/Q9ymA+Px
pqzUUqmiDrgkQErTgKA9H6XdMvXG0L+xyqj4tEyWMUT+9cuMNT5uWheMUjcbS0BV
OJwYMpgK+e2UN0u+R2fKSPx9/uBo4uRcIlqJ1BftItxtRxdCBBHDk64eYUFzdYEx
Pqy1yb0wRfi+JQUWsl1yx0sj2qxSz01S
-----END CERTIFICATE-----
";

const TEST_LEAF_CERT_PEM: &str = "\
-----BEGIN CERTIFICATE-----
MIIDWDCCAkCgAwIBAgIUNQD8H65FutCNjfI56IBw2dWa4tIwDQYJKoZIhvcNAQEL
BQAwITEfMB0GA1UEAwwWSmlyYUNyYWZ0IFRlc3QgUm9vdCBDQTAgFw0yNjEyMTAx
OTI2MjlaGA8yMDk1MDUyMjE5MjYyOVowFDESMBAGA1UEAwwJbG9jYWxob3N0MIIB
IjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAzSm8qBHs+LWH3LqBMwZqVFOR
GijI/hRcywwcNkDThVcEU65J2KWBUNItx3s9oAGxN2G5iO/YSrZhWvzcRuJjRucB
iYvb4nE09NUMB+9ONoUC07S0/C+Z1wWx8JHzE5D50WToFUxGuJR4ko3PDIPT0/gW
EzMiACnzFlXEnmcL/iUPjyvMECkZwvIULl5zlFgLqoTZ1LEaXK8GC8by5rhE1tJX
zGckkH1tFvNqAdIOFkdrruAzdlpSWXVReHQqkYcx0cC9T4/u/d9QoA2mhppUT1Nq
4q7ARyBCZgIo+ZWDjsNbFOUbUyV+to2QP85UxeH+oPWHpz9YLqKCsT/fe89whQID
AQABo4GSMIGPMAwGA1UdEwEB/wQCMAAwDgYDVR0PAQH/BAQDAgWgMBMGA1UdJQQM
MAoGCCsGAQUFBwMBMBoGA1UdEQQTMBGCCWxvY2FsaG9zdIcEfwAAATAdBgNVHQ4E
FgQUYSFys6iAGLNaOAz88waPXltRMiIwHwYDVR0jBBgwFoAUB0zXhH06HI2WiZbd
NcTRzHp0ghIwDQYJKoZIhvcNAQELBQADggEBACoJhUq0xnvNtE5biHh4uNj+naHa
wvFNDZETq91CeFjuGycb2j+Rc1W15aX2oY6NUm6zd9OAByjqZln+DtyNBTBURWTu
dxchYqjT5LPpm0PKfibaJWQeSZlBZqNZXcIx41NNnuETRbizYjYDAdfAQmO0wHQS
gpnfkfgXtLzO19GJid9JIf7y1TYt3/BcLcusP5tfiu5oGE/MAQavmkqMKlkfTlbg
QSNCtlpCQfVbj59fUeH49dn2QdygtERw5J6njWDCcEaAaIOmS70/nZECkpHOznd7
WQ8Y2h2+4K1pjDku8fxZqmBfI1DOu769WgEqFWdILaNBN0BfdVPPbtW65E0=
-----END CERTIFICATE-----
";

const TEST_LEAF_KEY_PEM: &str = "\
-----BEGIN PRIVATE KEY-----
MIIEvgIBADANBgkqhkiG9w0BAQEFAASCBKgwggSkAgEAAoIBAQDNKbyoEez4tYfc
uoEzBmpUU5EaKMj+FFzLDBw2QNOFVwRTrknYpYFQ0i3Hez2gAbE3YbmI79hKtmFa
/NxG4mNG5wGJi9vicTT01QwH7042hQLTtLT8L5nXBbHwkfMTkPnRZOgVTEa4lHiS
jc8Mg9PT+BYTMyIAKfMWVcSeZwv+JQ+PK8wQKRnC8hQuXnOUWAuqhNnUsRpcrwYL
xvLmuETW0lfMZySQfW0W82oB0g4WR2uu4DN2WlJZdVF4dCqRhzHRwL1Pj+7931Cg
DaaGmlRPU2rirsBHIEJmAij5lYOOw1sU5RtTJX62jZA/zlTF4f6g9YenP1guooKx
P997z3CFAgMBAAECggEAU8zVe0z/H0N+wCEJ/t6C9fjATxATsPx+Po2uxFZMT62Q
XeHV1gEcRffjrRRgwoeObFGlaBKXpUTDlVetXeLArEhVL2qKIP8eo1aWOHN93fUM
h47LUirbSqHP4bSrtfVEpUvzJCfoxyIV8b6ssK70CiPOWH9NRwXbfecAjbcHhgG/
PhqR5D0GlGiU33rnZT9IHIgtc22/UBH0oq1tI0Cf1DNTIkBq2QUGt+tJMBdeOiFz
OLWPe48jdGC2Oo7YtdygiN+5OAz9bJobcMOeOjPw9nwG/iswYHKnek/VwFF7iu0R
UYKo9PoSHk0WDhZn0PVqELslVeuyhbfFfXRn3H9kDQKBgQD7+8xYjiDefN/kPpvI
pAV8cpPyCiJnQSJ/2Hg1D0FD3EhZqj1TEXzNLm4UZxWY6wDCIOESBt3X3Cfkoaf4
M2ihIQ6oQNGzCAUTyN2oQIg7NW4DeGDvne35Pli1hRvaRNuwR+51Sn+zAP13eqOV
r7BCpZUsAKaOPp9I2P6nZrW+awKBgQDQbuQCFspDWb3AC5xjFCPgptztiHHF6512
sTeoU8pAZ3ar8ODeWFHxowPFD6RnJ29GOBnjCxqZE9ipOBp/nPw9HJr+3QMOh232
KNG6VnXonHRSq6rZ6X/wwvxuYBppgdNGoQyLR3WJ1WqRJExcw06TtaEU8Gf0UXDR
w+LMLj1ozwKBgQDh8yGDbr7Ogk8JDZMHUPySYPOEn83FpMRYuzTe7zTossg1js+6
gv3TxoRyyxS0sFVXvb/UOFAI1aL4AnTpvL9fbJMGEEl5LgHPgdgwnN0LqpdhiTny
4zyWuG83JYqaKBCOe5G5nvnu+z5NOq0g9g8pU+z1LggrmL+fxORkG1dwzQKBgQCc
c/BQJR0zyuPkiJKdyFtZ4MaKwdVs0/wBQOrfPe3dxAvO6mNQYok30L4eqCwmhfI/
ihLcWtRfPQdvlb5GNeccVCF/1xPZTwzaLi+nKAkfTnj+KP94zI2Ngj8K9rY8pgeZ
x39r+HqguIJiahWrt6p+s2IzHnVZbdw6iEfwLXFI/wKBgFaKFQtVkCsXRuSo8uTq
CDUltq0nEbIaD8ifBqINehQVVZ5mnWyGpjZ0z7xyJNHMCI/3nsxSw+v5qY99BF75
b5w/fBx4uODUozJRTmAw5uvTaDJH5wY2zGDJhiODiBCuAKZx43wKNlZTR1jdEq7E
/j0Au7o+LEuWtdJazDDLSr/a
-----END PRIVATE KEY-----
";

#[derive(Clone, Debug)]
struct CapturedRequest {
    path: String,
    auth: Option<String>,
    body: Value,
}

#[derive(Clone, Default)]
struct MockChatState {
    requests: Arc<Mutex<Vec<CapturedRequest>>>,
}

async fn spawn_mock_chat_server() -> (SocketAddr, MockChatState) {
    let state = MockChatState::default();
    let app = Router::new()
        .route("/webhook", post(handle_webhook))
        .route("/api/chat.postMessage", post(handle_slack_post))
        .route("/api/users.info", get(handle_slack_users_info))
        .route("/api/api/v4/posts", post(handle_mm_post))
        .route("/api/channels/{channel}/messages", post(handle_discord_post))
        .route("/health", get(|| async { (StatusCode::OK, "ok") }))
        .with_state(state.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (addr, state)
}

async fn handle_webhook(
    State(state): State<MockChatState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    record_req(&state, "/webhook", &headers, body);
    Json(json!({ "ok": true, "id": "wh-msg-101" }))
}

async fn handle_slack_post(
    State(state): State<MockChatState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    record_req(&state, "/api/chat.postMessage", &headers, body);
    Json(json!({ "ok": true, "ts": "1733860000.000100" }))
}

async fn handle_slack_users_info(State(state): State<MockChatState>, headers: HeaderMap) -> Json<Value> {
    record_req(&state, "/api/users.info", &headers, Value::Null);
    Json(json!({
        "ok": true,
        "user": {
            "id": "U99999",
            "team_id": "T12345",
            "is_email_confirmed": true,
            "profile": {
                "email": "alice@example.com",
                "display_name": "alice",
                "real_name": "Alice Engineer"
            }
        }
    }))
}

async fn handle_mm_post(
    State(state): State<MockChatState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    record_req(&state, "/api/api/v4/posts", &headers, body);
    Json(json!({ "id": "mm-post-77" }))
}

async fn handle_discord_post(
    State(state): State<MockChatState>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    record_req(&state, "/api/channels/messages", &headers, body);
    Json(json!({ "id": "discord-msg-88" }))
}

fn record_req(state: &MockChatState, path: &str, headers: &HeaderMap, body: Value) {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    state.requests.lock().unwrap().push(CapturedRequest {
        path: path.to_owned(),
        auth,
        body,
    });
}

async fn spawn_tls_webhook_server() -> (SocketAddr, Arc<Mutex<Vec<String>>>, tokio::task::JoinHandle<()>) {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(TEST_LEAF_CERT_PEM.as_bytes())
        .map(|r| r.unwrap())
        .collect();
    let key = PrivateKeyDer::from_pem_slice(TEST_LEAF_KEY_PEM.as_bytes()).unwrap();
    let server_config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(server_config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = Arc::clone(&captured);

    let handle = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            let captured = Arc::clone(&captured_clone);
            tokio::spawn(async move {
                let Ok(mut tls_stream) = acceptor.accept(stream).await else {
                    return;
                };
                let mut buf = [0_u8; 8192];
                let n = tls_stream.read(&mut buf).await.unwrap_or(0);
                let raw = String::from_utf8_lossy(&buf[..n]).to_string();
                captured.lock().unwrap().push(raw);
                let body = r#"{"ok":true,"ts":"1733860001.000200"}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = tls_stream.write_all(resp.as_bytes()).await;
                let _ = tls_stream.shutdown().await;
            });
        }
    });

    (addr, captured, handle)
}

fn make_ctx(
    platform: ChatPlatform,
    config_extra: Value,
    secrets_pairs: &[(&str, &str)],
    allowlist: Vec<String>,
) -> PluginContext {
    let mut config = config_extra;
    if let Some(obj) = config.as_object_mut() {
        obj.insert("platform".to_owned(), Value::String(platform.as_str().to_owned()));
    }
    let mut secrets = SecretMap::new();
    for (k, v) in secrets_pairs {
        secrets.insert(*k, *v);
    }
    PluginContext {
        organization_id: 1,
        project_id: Some(10),
        config,
        secrets,
        ssrf_policy: SsrfPolicy::new(allowlist),
        tls: SelfHostedTlsConfig::default(),
    }
}

#[test]
fn plugin_descriptor_preserves_canonical_m6_id_and_actions() {
    let plugin = ChatOpsPlugin::new();
    let desc = plugin.descriptor();
    assert_eq!(desc.id, "slack-chatops");
    assert_eq!(desc.id, CHATOPS_PLUGIN_ID);
    assert_eq!(desc.category, PluginCategory::ChatOps);
    assert!(
        desc.automation_actions
            .iter()
            .any(|a| a.action_id == "send_chat_message")
    );
    assert!(
        desc.automation_actions
            .iter()
            .any(|a| a.action_id == "send_channel_message")
    );
}

#[test]
fn fail_closed_slack_signature_verification() {
    let secret = "slack-signing-secret-xyz";
    let ts = 1_733_860_000_i64;
    let body = br#"command=%2Fjira&text=mine&user_id=U123"#;

    let mut mac = <HmacSha256 as hmac::KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("v0:{ts}:").as_bytes());
    mac.update(body);
    let valid_sig = format!("v0={}", hex::encode(mac.finalize().into_bytes()));
    let ts_str = ts.to_string();

    assert!(verify_slack_signature(
        secret,
        Some(&ts_str),
        Some(&valid_sig),
        body,
        ts + 60
    ));
    assert!(verify_slack_signature(
        secret,
        Some(&ts_str),
        Some(&valid_sig),
        body,
        ts - 299
    ));

    // Fail-closed checks
    assert!(!verify_slack_signature("", Some(&ts_str), Some(&valid_sig), body, ts));
    assert!(!verify_slack_signature(
        "   ",
        Some(&ts_str),
        Some(&valid_sig),
        body,
        ts
    ));
    assert!(!verify_slack_signature(secret, None, Some(&valid_sig), body, ts));
    assert!(!verify_slack_signature(secret, Some(&ts_str), None, body, ts));
    assert!(!verify_slack_signature(
        secret,
        Some("not-a-number"),
        Some(&valid_sig),
        body,
        ts
    ));
    // Replay window exceeded (> 300s)
    assert!(!verify_slack_signature(
        secret,
        Some(&ts_str),
        Some(&valid_sig),
        body,
        ts + 301
    ));
    assert!(!verify_slack_signature(
        secret,
        Some(&ts_str),
        Some(&valid_sig),
        body,
        ts - 301
    ));
    // Tampered body / wrong signature
    assert!(!verify_slack_signature(
        secret,
        Some(&ts_str),
        Some(&valid_sig),
        b"tampered",
        ts
    ));
    assert!(!verify_slack_signature(
        secret,
        Some(&ts_str),
        Some("v0=0000"),
        body,
        ts
    ));
}

#[test]
fn fail_closed_teams_hmac_verification() {
    let raw_key = [0x42_u8; 32];
    let b64_secret = STANDARD.encode(raw_key);
    let body = br#"{"text":"<at>Jira</at> mine"}"#;

    let mut mac = <HmacSha256 as hmac::KeyInit>::new_from_slice(&raw_key).unwrap();
    mac.update(body);
    let b64_sig = STANDARD.encode(mac.finalize().into_bytes());
    let auth_hdr = format!("HMAC {b64_sig}");
    let auth_hdr_lower_scheme = format!("hmac {b64_sig}");

    assert!(verify_teams_hmac(&b64_secret, Some(&auth_hdr), body));
    assert!(verify_teams_hmac(&b64_secret, Some(&auth_hdr_lower_scheme), body));

    // Raw UTF-8 secret also supported
    let utf8_secret = "my-teams-raw-secret-1234";
    let mut mac2 = <HmacSha256 as hmac::KeyInit>::new_from_slice(utf8_secret.as_bytes()).unwrap();
    mac2.update(body);
    let auth_hdr2 = format!("HMAC {}", STANDARD.encode(mac2.finalize().into_bytes()));
    assert!(verify_teams_hmac(utf8_secret, Some(&auth_hdr2), body));

    // Fail-closed cases
    assert!(!verify_teams_hmac("", Some(&auth_hdr), body));
    assert!(!verify_teams_hmac(&b64_secret, None, body));
    assert!(!verify_teams_hmac(&b64_secret, Some("HMAC not_base64!"), body));
    assert!(!verify_teams_hmac(&b64_secret, Some(&auth_hdr), b"tampered"));
}

#[test]
fn fail_closed_mattermost_token_verification() {
    let token = "mm-secret-token-987";
    let body_form = b"token=mm-secret-token-987&command=%2Fjira&text=mine";
    let body_json = br#"{"token":"mm-secret-token-987","text":"mine"}"#;

    assert!(verify_mattermost_token(token, &[], body_form));
    assert!(verify_mattermost_token(token, &[], body_json));
    assert!(verify_mattermost_token(
        token,
        &[("Authorization".to_owned(), "Token mm-secret-token-987".to_owned())],
        b"{}"
    ));
    assert!(verify_mattermost_token(
        token,
        &[("X-Mattermost-Token".to_owned(), "mm-secret-token-987".to_owned())],
        b"{}"
    ));

    // Fail-closed
    assert!(!verify_mattermost_token("", &[], body_form));
    assert!(!verify_mattermost_token(token, &[], b"token=wrong"));
    assert!(!verify_mattermost_token(token, &[], b"{}"));
    assert!(!verify_mattermost_token(
        token,
        &[("Authorization".to_owned(), "Token wrong".to_owned())],
        body_form
    ));
}

#[test]
fn fail_closed_discord_ed25519_verification_v3() {
    let seed = [7_u8; 32];
    let signing_key = SigningKey::from_bytes(&seed);
    let verifying_key = signing_key.verifying_key();
    let pk_hex = hex::encode(verifying_key.to_bytes());

    let timestamp = "1733860000";
    let body = br#"{"type":1}"#;
    let mut msg = Vec::new();
    msg.extend_from_slice(timestamp.as_bytes());
    msg.extend_from_slice(body);
    let sig = signing_key.sign(&msg);
    let sig_hex = hex::encode(sig.to_bytes());

    assert!(verify_discord_ed25519(&pk_hex, Some(&sig_hex), Some(timestamp), body));

    // Fail-closed checks
    assert!(!verify_discord_ed25519("", Some(&sig_hex), Some(timestamp), body));
    assert!(!verify_discord_ed25519(
        "not-hex",
        Some(&sig_hex),
        Some(timestamp),
        body
    ));
    assert!(!verify_discord_ed25519(&pk_hex, None, Some(timestamp), body));
    assert!(!verify_discord_ed25519(&pk_hex, Some(&sig_hex), None, body));
    assert!(!verify_discord_ed25519(
        &pk_hex,
        Some(&sig_hex),
        Some("1733860001"),
        body
    ));
    assert!(!verify_discord_ed25519(
        &pk_hex,
        Some(&sig_hex),
        Some(timestamp),
        br#"{"type":2}"#
    ));

    // Unified platform dispatcher check
    let headers = vec![
        ("X-Signature-Ed25519".to_owned(), sig_hex),
        ("X-Signature-Timestamp".to_owned(), timestamp.to_owned()),
    ];
    assert!(verify_platform_webhook(
        ChatPlatform::Discord,
        None,
        Some(&pk_hex),
        &headers,
        body,
        1_733_860_010
    ));
    assert!(!verify_platform_webhook(
        ChatPlatform::Discord,
        None,
        None,
        &headers,
        body,
        1_733_860_010
    ));
}

#[test]
fn formatters_build_native_payloads_for_all_four_platforms() {
    let notif = ChatNotificationPayload {
        event_type: "issue_created".to_owned(),
        title: "New Issue ENG-42".to_owned(),
        body: "Fix OAuth redirect mismatch".to_owned(),
        issue_key: Some("ENG-42".to_owned()),
        issue_url: Some("https://jira.example.com/browse/ENG-42".to_owned()),
        status: Some("To Do".to_owned()),
        priority: Some("High".to_owned()),
        assignee: Some("Alice".to_owned()),
        actor: Some("Bob".to_owned()),
        color: None,
    };

    let slack = format_notification_payload(ChatPlatform::Slack, "#eng", &notif);
    assert_eq!(slack["channel"], "#eng");
    assert_eq!(slack["blocks"][0]["type"], "header");
    assert_eq!(slack["blocks"][2]["type"], "actions");
    assert_eq!(slack["blocks"][2]["elements"][0]["action_id"], "assign_to_me");

    let teams = format_notification_payload(ChatPlatform::MsTeams, "#eng", &notif);
    assert_eq!(teams["type"], "message");
    assert_eq!(
        teams["attachments"][0]["contentType"],
        "application/vnd.microsoft.card.adaptive"
    );
    assert_eq!(teams["attachments"][0]["content"]["version"], "1.4");
    assert_eq!(
        teams["attachments"][0]["content"]["actions"][1]["data"]["action"],
        "assign_to_me"
    );

    let mm = format_notification_payload(ChatPlatform::Mattermost, "town-square", &notif);
    assert_eq!(mm["channel"], "town-square");
    assert_eq!(mm["attachments"][0]["actions"][0]["id"], "assign_to_me");
    assert_eq!(
        mm["attachments"][0]["actions"][0]["integration"]["context"]["issue_key"],
        "ENG-42"
    );

    let discord = format_notification_payload(ChatPlatform::Discord, "123456", &notif);
    assert_eq!(discord["embeds"][0]["title"], "New Issue ENG-42");
    assert_eq!(
        discord["components"][0]["components"][0]["custom_id"],
        "compasify:assign_to_me:ENG-42"
    );

    let issue = ChatUnfurlIssue {
        issue_key: "ENG-42".to_owned(),
        title: "Fix OAuth redirect mismatch".to_owned(),
        status: "In Progress".to_owned(),
        priority: "High".to_owned(),
        assignee: Some("Alice".to_owned()),
        url: "https://jira.example.com/browse/ENG-42".to_owned(),
    };
    assert_eq!(
        format_unfurl_payload(ChatPlatform::Slack, &issue)["issue_key"],
        "ENG-42"
    );
    assert_eq!(
        format_command_response(ChatPlatform::Discord, true, "My Issues", &[issue], "Found 1")["data"]["flags"],
        64
    );
}

#[test]
fn slash_commands_interactions_and_unfurl_keys_parse_cleanly() {
    assert_eq!(
        parse_jira_command_text("create eng Fix login timeout").unwrap(),
        ChatCommandAction::Create {
            project_key: "ENG".to_owned(),
            summary: "Fix login timeout".to_owned(),
        }
    );
    assert_eq!(
        parse_jira_command_text("/jira search oauth pkce").unwrap(),
        ChatCommandAction::Search {
            query: "oauth pkce".to_owned(),
        }
    );
    assert_eq!(parse_jira_command_text("mine").unwrap(), ChatCommandAction::Mine);
    assert_eq!(parse_jira_command_text("link").unwrap(), ChatCommandAction::Link);
    assert_eq!(parse_jira_command_text("help").unwrap(), ChatCommandAction::Help);
    assert_eq!(parse_jira_command_text("").unwrap(), ChatCommandAction::Help);
    assert!(parse_jira_command_text("create ENG").is_err());
    assert!(parse_jira_command_text("search   ").is_err());

    // Slack form slash command
    let slack_cmd = parse_slash_command(
        ChatPlatform::Slack,
        &[],
        b"command=%2Fjira&text=create+OPS+Investigate+latency&user_id=U1&team_id=T1&channel_id=C1&response_url=https%3A%2F%2Fhooks.slack.com%2Fresp",
    )
    .unwrap();
    assert_eq!(
        slack_cmd.action,
        ChatCommandAction::Create {
            project_key: "OPS".to_owned(),
            summary: "Investigate latency".to_owned(),
        }
    );
    assert_eq!(slack_cmd.external_workspace_id, "T1");
    assert_eq!(slack_cmd.external_user_id, "U1");

    // Slack URL verification challenge
    let slack_verify = parse_slash_command(
        ChatPlatform::Slack,
        &[],
        br#"{"type":"url_verification","challenge":"ch-xyz-123"}"#,
    )
    .unwrap();
    assert!(slack_verify.is_ping);
    assert_eq!(slack_verify.challenge.as_deref(), Some("ch-xyz-123"));

    // MS Teams mention-prefixed command
    let teams_cmd = parse_slash_command(
        ChatPlatform::MsTeams,
        &[],
        br#"{"text":"<at>Compasify</at> /jira mine","from":{"id":"aad-user-1"},"conversation":{"id":"conv-1"},"channelData":{"team":{"id":"team-9"}}}"#,
    )
    .unwrap();
    assert_eq!(teams_cmd.action, ChatCommandAction::Mine);
    assert_eq!(teams_cmd.external_workspace_id, "team-9");

    // Discord PING & subcommand
    let discord_ping =
        parse_slash_command(ChatPlatform::Discord, &[], br#"{"type":1,"application_id":"app-1"}"#).unwrap();
    assert!(discord_ping.is_ping);

    let discord_cmd = parse_slash_command(
        ChatPlatform::Discord,
        &[],
        br#"{"type":2,"guild_id":"G1","channel_id":"CH1","member":{"user":{"id":"DU1"}},"data":{"name":"jira","options":[{"type":1,"name":"search","options":[{"name":"query","value":"redis lock"}]}]}}"#,
    )
    .unwrap();
    assert_eq!(
        discord_cmd.action,
        ChatCommandAction::Search {
            query: "redis lock".to_owned()
        }
    );
    assert_eq!(discord_cmd.external_user_id, "DU1");

    // Interactions across all 4 platforms
    let slack_inter_json = br#"{"type":"block_actions","user":{"id":"U1"},"team":{"id":"T1"},"channel":{"id":"C1"},"message":{"ts":"123.456"},"actions":[{"action_id":"assign_to_me","value":"ENG-42"}]}"#;
    let slack_form = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("payload", std::str::from_utf8(slack_inter_json).unwrap())
        .finish();
    let parsed_slack_inter = parse_interaction(ChatPlatform::Slack, slack_form.as_bytes()).unwrap();
    assert_eq!(
        parsed_slack_inter.action,
        ChatInteractionAction::AssignToMe {
            issue_key: "ENG-42".to_owned()
        }
    );

    let teams_inter = parse_interaction(
        ChatPlatform::MsTeams,
        br#"{"value":{"action":"transition","issue_key":"ENG-42","transition_name":"Done"},"from":{"id":"U2"},"conversation":{"id":"C2"}}"#,
    )
    .unwrap();
    assert_eq!(
        teams_inter.action,
        ChatInteractionAction::Transition {
            issue_key: "ENG-42".to_owned(),
            transition_name: Some("Done".to_owned()),
        }
    );

    let mm_inter = parse_interaction(
        ChatPlatform::Mattermost,
        br#"{"user_id":"M1","team_id":"TM1","channel_id":"CM1","context":{"action":"add_comment","issue_key":"ENG-42","comment":"Deployed!"}}"#,
    )
    .unwrap();
    assert_eq!(
        mm_inter.action,
        ChatInteractionAction::AddComment {
            issue_key: "ENG-42".to_owned(),
            comment: Some("Deployed!".to_owned()),
        }
    );

    let discord_inter = parse_interaction(
        ChatPlatform::Discord,
        br#"{"type":3,"guild_id":"G1","channel_id":"C1","member":{"user":{"id":"D1"}},"data":{"custom_id":"compasify:transition:ENG-42:In Review"}}"#,
    )
    .unwrap();
    assert_eq!(
        discord_inter.action,
        ChatInteractionAction::Transition {
            issue_key: "ENG-42".to_owned(),
            transition_name: Some("In Review".to_owned()),
        }
    );

    // Link unfurl extractor
    let keys = extract_unfurl_issue_keys(
        "Check ENG-42 and lowercase foo-1 and invalid XENG-1 vs SEC-9, plus ENG-42 again",
        &["https://jira.example.com/browse/OPS-105?focused=1".to_owned()],
    );
    assert_eq!(keys, vec!["ENG-42", "XENG-1", "SEC-9", "OPS-105"]);

    let slack_urls = extract_slack_link_shared_urls(
        br#"{"type":"event_callback","event":{"type":"link_shared","links":[{"url":"https://jira.example.com/browse/ENG-42"}]}}"#,
    );
    assert_eq!(slack_urls, vec!["https://jira.example.com/browse/ENG-42"]);
}

#[tokio::test]
async fn outbound_delivery_ssrf_and_slack_api_work_against_mock_server() {
    let (addr, state) = spawn_mock_chat_server().await;
    let plugin = ChatOpsPlugin::new();

    // 1. SSRF blocks 127.0.0.1 when not allowlisted & blocks cloud metadata even with wildcard allowlist
    let blocked_ctx = make_ctx(
        ChatPlatform::Slack,
        json!({ "webhook_url": format!("http://127.0.0.1:{}/webhook", addr.port()) }),
        &[],
        vec![],
    );
    let err = plugin
        .send_message(
            &blocked_ctx,
            ChatMessageInput {
                channel: "#eng".to_owned(),
                text: "blocked".to_owned(),
                thread_ts: None,
                blocks: None,
            },
        )
        .await
        .expect_err("loopback without allowlist must be SSRF blocked");
    assert!(matches!(err, SdkError::SsrfBlocked(_, _)));

    let metadata_ctx = make_ctx(
        ChatPlatform::Slack,
        json!({ "webhook_url": "http://169.254.169.254/latest/meta-data" }),
        &[],
        vec!["*".to_owned(), "169.254.0.0/16".to_owned()],
    );
    let err_meta = plugin
        .send_message(
            &metadata_ctx,
            ChatMessageInput {
                channel: "#eng".to_owned(),
                text: "meta".to_owned(),
                thread_ts: None,
                blocks: None,
            },
        )
        .await
        .expect_err("cloud metadata must always be blocked");
    assert!(matches!(err_meta, SdkError::SsrfBlocked(_, _)));

    // 2. Allowlisted delivery across webhook + automation action for Slack/Teams/Mattermost/Discord
    let webhook_url = format!("http://127.0.0.1:{}/webhook", addr.port());
    for platform in [
        ChatPlatform::Slack,
        ChatPlatform::MsTeams,
        ChatPlatform::Mattermost,
        ChatPlatform::Discord,
    ] {
        let ctx = make_ctx(
            platform,
            json!({ "default_channel": "#alerts" }),
            &[("webhook_url", &webhook_url)],
            vec!["127.0.0.1".to_owned()],
        );
        let res = plugin
            .execute_automation_action(
                &ctx,
                "send_chat_message",
                json!({
                    "title": "Alert Fired",
                    "text": "CPU > 95%",
                    "issue_key": "OPS-99",
                    "issue_url": "https://jira.example.com/browse/OPS-99",
                    "status": "Open",
                    "priority": "Critical"
                }),
            )
            .await
            .expect("automation action should deliver");
        assert_eq!(res.status, "success");
        assert_eq!(res.output["message_id"], "wh-msg-101");
    }

    // 3. Slack API bot_token delivery + users.info lookup
    let slack_api_ctx = make_ctx(
        ChatPlatform::Slack,
        json!({ "api_base_url": format!("http://127.0.0.1:{}/api", addr.port()) }),
        &[("bot_token", "xoxb-mock-token")],
        vec!["127.0.0.1".to_owned()],
    );
    let receipt = plugin
        .send_message(
            &slack_api_ctx,
            ChatMessageInput {
                channel: "C12345".to_owned(),
                text: "Hello via chat.postMessage".to_owned(),
                thread_ts: Some("1733859999.000010".to_owned()),
                blocks: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(receipt.message_id, "1733860000.000100");

    let profile = plugin.fetch_slack_user_profile(&slack_api_ctx, "U99999").await.unwrap();
    assert_eq!(profile.email.as_deref(), Some("alice@example.com"));
    assert!(profile.email_verified);
    assert_eq!(profile.workspace_id.as_deref(), Some("T12345"));

    // 4. Health check against /health
    let health_ctx = make_ctx(
        ChatPlatform::Slack,
        json!({ "webhook_url": format!("http://127.0.0.1:{}/health", addr.port()) }),
        &[],
        vec!["127.0.0.1".to_owned()],
    );
    let health = plugin.health_check(&health_ctx).await.unwrap();
    assert_eq!(health.state, PluginHealthState::Healthy);

    // 5. ChatProvider::unfurl_issue & handle_slash_command
    let unfurl = plugin
        .unfurl_issue(
            &slack_api_ctx,
            ChatUnfurlIssue {
                issue_key: "ENG-42".to_owned(),
                title: "OAuth Fix".to_owned(),
                status: "Done".to_owned(),
                priority: "High".to_owned(),
                assignee: None,
                url: "https://jira.example.com/browse/ENG-42".to_owned(),
            },
        )
        .await
        .unwrap();
    assert_eq!(unfurl["issue_key"], "ENG-42");

    let slash_resp = plugin
        .handle_slash_command(
            &slack_api_ctx,
            ChatSlashCommandInput {
                command: "/jira".to_owned(),
                text: "create ENG Fix TLS".to_owned(),
                user_id: "U99999".to_owned(),
                channel_id: "C12345".to_owned(),
                response_url: None,
            },
        )
        .await
        .unwrap();
    assert!(slash_resp.ephemeral);
    assert!(slash_resp.text.contains("ENG"));

    let recorded = state.requests.lock().unwrap();
    assert!(recorded.iter().any(|r| {
        r.path == "/api/chat.postMessage"
            && r.auth.as_deref() == Some("Bearer xoxb-mock-token")
            && r.body["channel"] == "C12345"
            && r.body["thread_ts"] == "1733859999.000010"
    }));
    assert!(
        recorded
            .iter()
            .any(|r| r.path == "/api/users.info" && r.auth.as_deref() == Some("Bearer xoxb-mock-token"))
    );
}

#[tokio::test]
async fn custom_ca_tls_works_for_self_hosted_chat_webhooks() {
    let (addr, captured, handle) = spawn_tls_webhook_server().await;
    let plugin = ChatOpsPlugin::new();
    let https_url = format!("https://localhost:{}/webhook", addr.port());

    // Strict TLS without custom CA fails
    let mut strict_ctx = make_ctx(
        ChatPlatform::Mattermost,
        json!({ "webhook_url": https_url }),
        &[],
        vec!["localhost".to_owned()],
    );
    strict_ctx.ssrf_policy = SsrfPolicy::new(vec!["localhost".to_owned(), "127.0.0.1".to_owned()]);
    assert!(
        plugin
            .send_message(
                &strict_ctx,
                ChatMessageInput {
                    channel: "ops".to_owned(),
                    text: "should fail strict TLS".to_owned(),
                    thread_ts: None,
                    blocks: None,
                }
            )
            .await
            .is_err()
    );

    // Custom CA PEM succeeds
    strict_ctx.tls = SelfHostedTlsConfig {
        custom_ca_pem: Some(TEST_CA_PEM.to_owned()),
        allow_insecure_tls: false,
        timeout_secs: 10,
    };
    let receipt = plugin
        .send_message(
            &strict_ctx,
            ChatMessageInput {
                channel: "ops".to_owned(),
                text: "custom CA works".to_owned(),
                thread_ts: None,
                blocks: None,
            },
        )
        .await
        .expect("custom CA TLS should succeed");
    assert_eq!(receipt.message_id, "1733860001.000200");
    assert_eq!(captured.lock().unwrap().len(), 1);

    handle.abort();
}
