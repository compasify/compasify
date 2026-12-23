use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use integration_confluence::{
    CONFLUENCE_PLUGIN_ID, ConfluenceAuthMode, ConfluenceClient, ConfluenceEnvDefaults, ConfluencePlugin,
};
use integration_sdk::{
    CreateWikiPageInput, IntegrationPlugin, PluginCategory, PluginContext, PluginHealthState, RemoteIssueLinkInput,
    SdkError, SecretMap, SelfHostedTlsConfig, SsrfPolicy, UiSlotTarget, WikiProvider,
};
use rustls::ServerConfig;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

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

#[derive(Default)]
struct MockConfluenceState {
    expected_auth: String,
    seen_auth_headers: Vec<String>,
    seen_cql_queries: Vec<String>,
    created_pages: Vec<Value>,
    properties: HashMap<(String, String), (i64, Value)>,
}

async fn spawn_mock_confluence_http(
    expected_auth: &str,
) -> (SocketAddr, Arc<Mutex<MockConfluenceState>>, tokio::task::JoinHandle<()>) {
    let state = Arc::new(Mutex::new(MockConfluenceState {
        expected_auth: expected_auth.to_owned(),
        ..Default::default()
    }));

    let app = Router::new()
        .route("/rest/api/space", get(handle_spaces))
        .route("/rest/api/content/search", get(handle_search))
        .route(
            "/rest/api/content",
            get(handle_list_content).post(handle_create_content),
        )
        .route("/rest/api/content/{id}", get(handle_get_content))
        .route(
            "/rest/api/content/{id}/property/{key}",
            get(handle_get_property)
                .put(handle_put_property)
                .delete(handle_delete_property),
        )
        .route("/download/attachments/{id}/{filename}", get(handle_download_attachment))
        .with_state(Arc::clone(&state));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    (addr, state, handle)
}

fn check_auth(headers: &HeaderMap, state: &Arc<Mutex<MockConfluenceState>>) -> Result<(), StatusCode> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let mut guard = state.lock().unwrap();
    guard.seen_auth_headers.push(auth.clone());
    if auth == guard.expected_auth {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

async fn handle_spaces(
    State(state): State<Arc<Mutex<MockConfluenceState>>>,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    check_auth(&headers, &state)?;
    Ok(Json(json!({
        "results": [
            { "key": "ENG", "name": "Engineering", "type": "global", "_links": { "webui": "/display/ENG" } },
            { "key": "OPS", "name": "Operations", "type": "global", "_links": { "webui": "/display/OPS" } }
        ]
    })))
}

async fn handle_search(
    State(state): State<Arc<Mutex<MockConfluenceState>>>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, StatusCode> {
    check_auth(&headers, &state)?;
    let cql = params.get("cql").cloned().unwrap_or_default();
    state.lock().unwrap().seen_cql_queries.push(cql);
    Ok(Json(json!({
        "results": [
            {
                "id": "101",
                "title": "Runbook",
                "space": { "key": "ENG" },
                "version": { "number": 3, "when": "2026-12-01T10:00:00Z" },
                "_links": { "webui": "/display/ENG/Runbook" }
            }
        ]
    })))
}

async fn handle_list_content(
    State(state): State<Arc<Mutex<MockConfluenceState>>>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, StatusCode> {
    check_auth(&headers, &state)?;
    let space_key = params.get("spaceKey").cloned().unwrap_or_else(|| "ENG".to_owned());
    Ok(Json(json!({
        "results": [
            {
                "id": "101",
                "title": "Runbook",
                "space": { "key": space_key },
                "version": { "number": 3, "when": "2026-12-01T10:00:00Z" },
                "body": { "storage": { "value": "<p>Restart service cleanly.</p>" } },
                "_links": { "webui": "/display/ENG/Runbook" }
            }
        ]
    })))
}

async fn handle_get_content(
    State(state): State<Arc<Mutex<MockConfluenceState>>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    check_auth(&headers, &state)?;
    if id == "missing" {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(Json(json!({
        "id": id,
        "title": "Architecture Spec",
        "space": { "key": "ENG" },
        "version": { "number": 5, "when": "2026-12-05T12:30:00Z" },
        "ancestors": [{ "id": "50" }],
        "body": {
            "storage": { "value": "<h2>Overview</h2><p>Uses <strong>Rust</strong> and <ac:image><ri:attachment ri:filename=\"arch.png\"/></ac:image>.</p>" },
            "view": { "value": "<h2>Overview</h2><p>Uses <strong>Rust</strong>.</p>" }
        },
        "children": {
            "attachment": {
                "results": [
                    {
                        "title": "arch.png",
                        "metadata": { "mediaType": "image/png" },
                        "_links": { "download": format!("/download/attachments/{id}/arch.png") }
                    }
                ]
            }
        },
        "_links": { "webui": "/display/ENG/Architecture+Spec" }
    })))
}

async fn handle_create_content(
    State(state): State<Arc<Mutex<MockConfluenceState>>>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Result<(StatusCode, Json<Value>), StatusCode> {
    check_auth(&headers, &state)?;
    state.lock().unwrap().created_pages.push(payload.clone());
    let title = payload["title"].as_str().unwrap_or("Untitled").to_owned();
    let space_key = payload["space"]["key"].as_str().unwrap_or("ENG").to_owned();
    let storage = payload["body"]["storage"]["value"]
        .as_str()
        .unwrap_or("<p></p>")
        .to_owned();
    Ok((
        StatusCode::OK,
        Json(json!({
            "id": "9001",
            "title": title,
            "space": { "key": space_key },
            "version": { "number": 1, "when": "2026-12-10T00:00:00Z" },
            "body": { "storage": { "value": storage } },
            "_links": { "webui": "/pages/viewpage.action?pageId=9001" }
        })),
    ))
}

async fn handle_get_property(
    State(state): State<Arc<Mutex<MockConfluenceState>>>,
    headers: HeaderMap,
    Path((id, key)): Path<(String, String)>,
) -> Result<Json<Value>, StatusCode> {
    check_auth(&headers, &state)?;
    let guard = state.lock().unwrap();
    match guard.properties.get(&(id, key.clone())) {
        Some((ver, val)) => Ok(Json(json!({
            "key": key,
            "value": val,
            "version": { "number": ver }
        }))),
        None => Err(StatusCode::NOT_FOUND),
    }
}

async fn handle_put_property(
    State(state): State<Arc<Mutex<MockConfluenceState>>>,
    headers: HeaderMap,
    Path((id, key)): Path<(String, String)>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, StatusCode> {
    check_auth(&headers, &state)?;
    let ver = payload["version"]["number"].as_i64().unwrap_or(1);
    let val = payload["value"].clone();
    state
        .lock()
        .unwrap()
        .properties
        .insert((id, key.clone()), (ver, val.clone()));
    Ok(Json(json!({
        "key": key,
        "value": val,
        "version": { "number": ver }
    })))
}

async fn handle_delete_property(
    State(state): State<Arc<Mutex<MockConfluenceState>>>,
    headers: HeaderMap,
    Path((id, key)): Path<(String, String)>,
) -> Result<StatusCode, StatusCode> {
    check_auth(&headers, &state)?;
    let removed = state.lock().unwrap().properties.remove(&(id, key)).is_some();
    if removed {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

async fn handle_download_attachment(
    State(state): State<Arc<Mutex<MockConfluenceState>>>,
    headers: HeaderMap,
    Path((_id, _filename)): Path<(String, String)>,
) -> Result<([(axum::http::header::HeaderName, &'static str); 1], Vec<u8>), StatusCode> {
    check_auth(&headers, &state)?;
    Ok((
        [(axum::http::header::CONTENT_TYPE, "image/png")],
        b"\x89PNG\r\n\x1a\nmock-png".to_vec(),
    ))
}

async fn spawn_mock_tls_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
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

    let handle = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls_stream) = acceptor.accept(stream).await else {
                    return;
                };
                let mut buf = [0_u8; 2048];
                let _ = tls_stream.read(&mut buf).await;
                let body = r#"{"results":[{"key":"SEC","name":"Security","type":"global"}]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tls_stream.write_all(resp.as_bytes()).await;
                let _ = tls_stream.shutdown().await;
            });
        }
    });

    (addr, handle)
}

fn make_ctx(base_url: &str, auth_mode: ConfluenceAuthMode, username: Option<&str>, token: &str) -> PluginContext {
    let mut secrets = SecretMap::new();
    if !token.is_empty() {
        secrets.insert("api_token", token.to_owned());
    }
    PluginContext {
        organization_id: 1,
        project_id: Some(10),
        config: json!({
            "base_url": base_url,
            "auth_mode": auth_mode,
            "username": username,
            "default_space_key": "ENG"
        }),
        secrets,
        ssrf_policy: SsrfPolicy::new(vec!["127.0.0.1".to_owned(), "localhost".to_owned()]),
        tls: SelfHostedTlsConfig::default(),
    }
}

#[test]
fn env_defaults_redacts_token_and_builds_sanitized_json_and_context() {
    let defaults = ConfluenceEnvDefaults::from_lookup(|k| match k {
        "CONFLUENCE_URL" => Some("https://confluence.example.com/".to_owned()),
        "CONFLUENCE_TOKEN" => Some("super-secret-pat-999".to_owned()),
        "CONFLUENCE_USERNAME" => Some("svc_compasify".to_owned()),
        "CONFLUENCE_CA_CERT_PEM" => Some(TEST_CA_PEM.to_owned()),
        "CONFLUENCE_ALLOW_INSECURE_TLS" => Some("false".to_owned()),
        "CONFLUENCE_SSRF_ALLOWLIST" => Some("10.10.0.0/16, confluence.example.com".to_owned()),
        _ => None,
    });

    assert!(defaults.is_configured());
    assert_eq!(defaults.resolved_auth_mode(), ConfluenceAuthMode::BasicAuth);

    let debug_str = format!("{defaults:?}");
    assert!(!debug_str.contains("super-secret-pat-999"));
    assert!(debug_str.contains("[REDACTED]"));

    let sanitized = defaults.to_sanitized_json();
    assert_eq!(sanitized["configured"], true);
    assert_eq!(sanitized["has_token"], true);
    assert_eq!(sanitized["has_custom_ca_pem"], true);
    assert_eq!(sanitized["auth_mode"], "basic");
    assert!(!sanitized.to_string().contains("super-secret-pat-999"));

    let ctx = defaults.to_plugin_context(vec!["extra.internal".to_owned()]);
    assert_eq!(ctx.secrets.get("api_token"), Some("super-secret-pat-999"));
    assert_eq!(
        ctx.ssrf_policy.allowlist,
        vec!["10.10.0.0/16", "confluence.example.com", "extra.internal"]
    );
    assert!(ctx.tls.custom_ca_pem.is_some());
}

#[tokio::test]
async fn tls_custom_ca_insecure_mode_and_ssrf_checks() {
    let (addr, tls_handle) = spawn_mock_tls_server().await;
    let client = ConfluenceClient::new();
    let https_url = format!("https://127.0.0.1:{}", addr.port());

    // 1. Strict TLS rejects untrusted self-signed CA -> reachable: false
    let strict_ctx = make_ctx(&https_url, ConfluenceAuthMode::PatBearer, None, "pat-123");
    let strict_report = client.test_connection(&strict_ctx).await.unwrap();
    assert!(!strict_report.reachable);

    // 2. Custom CA PEM trusts the mock HTTPS server
    let mut ca_ctx = strict_ctx.clone();
    ca_ctx.tls.custom_ca_pem = Some(TEST_CA_PEM.to_owned());
    let ca_report = client.test_connection(&ca_ctx).await.unwrap();
    assert!(ca_report.reachable);
    assert!(ca_report.authenticated);
    assert_eq!(ca_report.space_count, 1);

    // 3. allow_insecure_tls bypasses CA verification when explicitly enabled
    let mut insecure_ctx = strict_ctx.clone();
    insecure_ctx.tls.allow_insecure_tls = true;
    let insecure_report = client.test_connection(&insecure_ctx).await.unwrap();
    assert!(insecure_report.reachable);
    assert!(insecure_report.authenticated);

    // 4. Invalid custom CA PEM fails closed with TlsError
    let mut bad_ca_ctx = strict_ctx.clone();
    bad_ca_ctx.tls.custom_ca_pem = Some("invalid-pem".to_owned());
    assert!(matches!(
        client.test_connection(&bad_ca_ctx).await,
        Err(SdkError::TlsError(_))
    ));

    // 5. Strict SSRF policy blocks private/loopback/metadata IPs
    let mut ssrf_ctx = make_ctx("http://127.0.0.1:8080", ConfluenceAuthMode::PatBearer, None, "pat");
    ssrf_ctx.ssrf_policy = SsrfPolicy::strict();
    assert!(matches!(
        client.test_connection(&ssrf_ctx).await,
        Err(SdkError::SsrfBlocked(_, _))
    ));

    let metadata_ctx = make_ctx(
        "http://169.254.169.254/latest",
        ConfluenceAuthMode::PatBearer,
        None,
        "pat",
    );
    assert!(matches!(
        client.test_connection(&metadata_ctx).await,
        Err(SdkError::SsrfBlocked(_, _))
    ));

    // 6. download_attachment enforces same-origin host
    assert!(matches!(
        client
            .download_attachment(&ca_ctx, "https://evil.example.com/secret.png")
            .await,
        Err(SdkError::SsrfBlocked(_, _))
    ));

    tls_handle.abort();
}

#[tokio::test]
async fn pat_and_basic_auth_crud_search_links_and_plugin_contract() {
    let (addr, state, handle) = spawn_mock_confluence_http("Bearer pat-secret-token").await;
    let base_url = format!("http://127.0.0.1:{}", addr.port());
    let client = ConfluenceClient::new();
    let plugin = ConfluencePlugin::new();

    let ctx = make_ctx(&base_url, ConfluenceAuthMode::PatBearer, None, "pat-secret-token");

    // 1. Descriptor & M6 compatibility invariants
    let desc = plugin.descriptor();
    assert_eq!(desc.id, CONFLUENCE_PLUGIN_ID);
    assert_eq!(desc.id, "confluence-wiki");
    assert_eq!(desc.category, PluginCategory::Wiki);
    let slot_ids: Vec<&str> = desc.ui_slots.iter().map(|s| s.slot_id.as_str()).collect();
    assert!(slot_ids.contains(&"confluence-issue-panel"));
    assert!(slot_ids.contains(&"confluence-create-page"));
    assert!(slot_ids.contains(&"confluence-project-tab"));
    assert!(
        desc.automation_actions
            .iter()
            .any(|a| a.action_id == "create_confluence_page")
    );

    // 2. test_connection + health_check
    let report = client.test_connection(&ctx).await.unwrap();
    assert!(report.reachable && report.authenticated);
    assert_eq!(report.space_count, 2);

    let health = plugin.health_check(&ctx).await.unwrap();
    assert_eq!(health.state, PluginHealthState::Healthy);

    // Wrong credentials -> reachable=true, authenticated=false, health=Degraded
    let bad_ctx = make_ctx(&base_url, ConfluenceAuthMode::PatBearer, None, "wrong-token");
    let bad_report = client.test_connection(&bad_ctx).await.unwrap();
    assert!(bad_report.reachable && !bad_report.authenticated);
    assert_eq!(
        plugin.health_check(&bad_ctx).await.unwrap().state,
        PluginHealthState::Degraded
    );

    // 3. list_spaces
    let spaces = client.list_spaces(&ctx, 25, 0).await.unwrap();
    assert_eq!(spaces.len(), 2);
    assert_eq!(spaces[0].key, "ENG");

    // 4. search_cql: plain text wraps into CQL; explicit CQL passes through
    let found_plain = plugin.search_pages(&ctx, "runbook \"v2\"", 10).await.unwrap();
    assert_eq!(found_plain.len(), 1);
    assert_eq!(found_plain[0].id, "101");

    let _found_cql = client
        .search_cql(&ctx, r#"space = "ENG" AND type = page"#, 10)
        .await
        .unwrap();
    {
        let cqls = &state.lock().unwrap().seen_cql_queries;
        assert_eq!(cqls[0], r#"title ~ "runbook \"v2\"" OR text ~ "runbook \"v2\"""#);
        assert_eq!(cqls[1], r#"space = "ENG" AND type = page"#);
    }

    // 5. get_page_detail + get_page + list_space_pages + download_attachment
    let detail = client.get_page_detail(&ctx, "42").await.unwrap();
    assert_eq!(detail.id, "42");
    assert_eq!(detail.parent_id.as_deref(), Some("50"));
    assert_eq!(detail.attachments.len(), 1);
    assert_eq!(detail.attachments[0].title, "arch.png");

    let page = plugin.get_page(&ctx, "42").await.unwrap();
    assert!(page.content_markdown.contains("## Overview"));
    assert!(page.content_markdown.contains("**Rust**"));

    let space_pages = client.list_space_pages(&ctx, "ENG", 10, 0).await.unwrap().pages;
    assert_eq!(space_pages.len(), 1);

    let (mime, bytes) = client
        .download_attachment(&ctx, &detail.attachments[0].download_path)
        .await
        .unwrap();
    assert_eq!(mime, "image/png");
    assert!(bytes.starts_with(b"\x89PNG"));

    // 6. create_page + automation actions (both create_confluence_page & legacy create_wiki_page)
    let created = plugin
        .create_page(
            &ctx,
            CreateWikiPageInput {
                space_key: "ENG".to_owned(),
                parent_id: Some("42".to_owned()),
                title: "Design Doc".to_owned(),
                content_markdown: "# Intro\n\nHello **world**".to_owned(),
            },
        )
        .await
        .unwrap();
    assert_eq!(created.id, "9001");

    let act1 = plugin
        .execute_automation_action(
            &ctx,
            "create_confluence_page",
            json!({
                "space_key": "ENG",
                "title": "Retro Page",
                "content_markdown": "- Action item 1"
            }),
        )
        .await
        .unwrap();
    assert_eq!(act1.status, "success");

    let act2 = plugin
        .execute_automation_action(
            &ctx,
            "create_wiki_page",
            json!({
                "space_key": "ENG",
                "title": "Legacy Alias Page",
                "content_markdown": "Body"
            }),
        )
        .await
        .unwrap();
    assert_eq!(act2.status, "success");

    assert!(matches!(
        plugin
            .execute_automation_action(&ctx, "unknown_action", json!({}))
            .await,
        Err(SdkError::UnsupportedAction { .. })
    ));

    // 7. add_remote_issue_link (create v1 -> update v2) + remove_remote_issue_link (delete + 404 idempotent)
    let link_input = RemoteIssueLinkInput {
        page_id: "42".to_owned(),
        issue_key: "ENG-7".to_owned(),
        issue_title: "Migrate Confluence".to_owned(),
        issue_url: "https://jira.example.com/browse/ENG-7".to_owned(),
    };
    plugin.add_remote_issue_link(&ctx, link_input.clone()).await.unwrap();
    plugin.add_remote_issue_link(&ctx, link_input).await.unwrap();
    {
        let guard = state.lock().unwrap();
        let (ver, val) = guard
            .properties
            .get(&("42".to_owned(), "compasify-ENG-7".to_owned()))
            .unwrap();
        assert_eq!(*ver, 2);
        assert_eq!(val["issue_key"], "ENG-7");
    }

    client.remove_remote_issue_link(&ctx, "42", "ENG-7").await.unwrap();
    // Second remove hits 404 -> must succeed idempotently
    client.remove_remote_issue_link(&ctx, "42", "ENG-7").await.unwrap();

    // 8. UI slots render cleanly
    let issue_target = UiSlotTarget::Issue {
        issue_id: 1,
        issue_key: "ENG-7".to_owned(),
        project_id: 10,
        project_key: "ENG".to_owned(),
    };
    assert!(
        plugin
            .render_ui_slot(&ctx, "confluence-issue-panel", issue_target.clone())
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        plugin
            .render_ui_slot(&ctx, "confluence-create-page", issue_target)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        plugin
            .render_ui_slot(
                &ctx,
                "confluence-project-tab",
                UiSlotTarget::Project {
                    project_id: 10,
                    project_key: "ENG".to_owned(),
                },
            )
            .await
            .unwrap()
            .is_some()
    );

    handle.abort();

    // 9. Basic Auth header verification
    let (basic_addr, basic_state, basic_handle) = spawn_mock_confluence_http("Basic YWxpY2U6bXktcGFzc3dvcmQ=").await;
    let basic_ctx = make_ctx(
        &format!("http://127.0.0.1:{}", basic_addr.port()),
        ConfluenceAuthMode::BasicAuth,
        Some("alice"),
        "my-password",
    );
    let basic_report = client.test_connection(&basic_ctx).await.unwrap();
    assert!(basic_report.reachable && basic_report.authenticated);
    assert!(
        basic_state
            .lock()
            .unwrap()
            .seen_auth_headers
            .contains(&"Basic YWxpY2U6bXktcGFzc3dvcmQ=".to_owned())
    );
    basic_handle.abort();
}

#[tokio::test]
#[ignore = "Manual strictly read-only connectivity check requiring CONFLUENCE_URL & CONFLUENCE_TOKEN in env"]
async fn optional_env_confluence_readonly_probe() {
    let defaults = ConfluenceEnvDefaults::from_env();
    if !defaults.is_configured() {
        return;
    }
    let ctx = defaults.to_plugin_context(Vec::new());
    let client = ConfluenceClient::new();
    let report = client.test_connection(&ctx).await.expect("test_connection");
    assert!(report.reachable, "Confluence should be reachable: {}", report.message);
    let _spaces = client.list_spaces(&ctx, 5, 0).await.expect("list_spaces");
}
