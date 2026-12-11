use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use integration_gitlab::{
    CreateGitLabIssueInput, GITLAB_PLUGIN_ID, GitLabClient, GitLabPlugin, RegisterWebhookInput, UpdateGitLabIssueInput,
};
use integration_sdk::{
    CreateBranchInput, CreateMergeRequestInput, IntegrationPlugin, PluginCategory, PluginContext, PluginHealthState,
    ScmProvider, SdkError, SecretMap, SelfHostedTlsConfig, SsrfPolicy, UiSlotTarget,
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

#[derive(Clone)]
struct MockGitLabState {
    base_url: String,
    expected_pat: String,
    expected_oauth: String,
    calls: Arc<Mutex<Vec<String>>>,
}

fn check_auth(headers: &HeaderMap, state: &MockGitLabState) -> Result<(), (StatusCode, Json<Value>)> {
    if let Some(pat) = headers.get("PRIVATE-TOKEN").and_then(|v| v.to_str().ok())
        && pat == state.expected_pat
    {
        return Ok(());
    }
    if let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok())
        && auth == format!("Bearer {}", state.expected_oauth)
    {
        return Ok(());
    }
    Err((StatusCode::UNAUTHORIZED, Json(json!({ "message": "401 Unauthorized" }))))
}

async fn spawn_mock_gitlab_http() -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base_url = format!("http://127.0.0.1:{}", addr.port());
    let calls = Arc::new(Mutex::new(Vec::new()));
    let state = MockGitLabState {
        base_url: base_url.clone(),
        expected_pat: "glpat-valid-token".to_owned(),
        expected_oauth: "oauth-valid-access".to_owned(),
        calls: Arc::clone(&calls),
    };

    let app =
        Router::new()
            .route(
                "/oauth/token",
                post(|State(st): State<MockGitLabState>, body: String| async move {
                    st.calls.lock().unwrap().push(format!("POST /oauth/token {body}"));
                    let params: std::collections::HashMap<String, String> =
                        url::form_urlencoded::parse(body.as_bytes()).into_owned().collect();
                    let grant = params.get("grant_type").map(String::as_str).unwrap_or("");
                    if grant == "authorization_code" {
                        (
                            StatusCode::OK,
                            Json(json!({
                                "access_token": "oauth-valid-access",
                                "refresh_token": "oauth-refresh-1",
                                "token_type": "Bearer",
                                "expires_in": 7200,
                                "created_at": 1700000000
                            })),
                        )
                    } else {
                        (
                            StatusCode::OK,
                            Json(json!({
                                "access_token": "oauth-refreshed-access",
                                "refresh_token": "oauth-refresh-2",
                                "token_type": "Bearer",
                                "expires_in": 7200
                            })),
                        )
                    }
                }),
            )
            .route(
                "/api/v4/user",
                get(|State(st): State<MockGitLabState>, headers: HeaderMap| async move {
                    st.calls.lock().unwrap().push("GET /api/v4/user".to_owned());
                    if let Err(err) = check_auth(&headers, &st) {
                        return err;
                    }
                    (StatusCode::OK, Json(json!({ "id": 1, "username": "gitlab-bot" })))
                }),
            )
            .route(
                "/api/v4/version",
                get(|State(st): State<MockGitLabState>, headers: HeaderMap| async move {
                    if let Err(err) = check_auth(&headers, &st) {
                        return err;
                    }
                    (StatusCode::OK, Json(json!({ "version": "17.4.2-ee" })))
                }),
            )
            .route(
                "/api/v4/groups",
                get(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Query(q): Query<std::collections::HashMap<String, String>>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("GET /api/v4/groups {:?}", q.get("search")));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::OK,
                            Json(json!([{
                                "id": 10,
                                "name": "Engineering",
                                "full_path": "acme/eng",
                                "web_url": format!("{}/acme/eng", st.base_url)
                            }])),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/groups/{group_id}/projects",
                get(
                    |State(st): State<MockGitLabState>, headers: HeaderMap, Path(group_id): Path<String>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("GET /api/v4/groups/{group_id}/projects"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::OK,
                            Json(json!([{
                                "id": 101,
                                "name": "Core API",
                                "path_with_namespace": "acme/eng/core-api",
                                "default_branch": "main",
                                "web_url": format!("{}/acme/eng/core-api", st.base_url)
                            }])),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects",
                get(|State(st): State<MockGitLabState>, headers: HeaderMap| async move {
                    st.calls.lock().unwrap().push("GET /api/v4/projects".to_owned());
                    if let Err(err) = check_auth(&headers, &st) {
                        return err;
                    }
                    (
                        StatusCode::OK,
                        Json(json!([{
                            "id": 101,
                            "name": "Core API",
                            "path_with_namespace": "acme/eng/core-api",
                            "default_branch": "main",
                            "web_url": format!("{}/acme/eng/core-api", st.base_url)
                        }])),
                    )
                }),
            )
            .route(
                "/api/v4/projects/{project}/hooks",
                post(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Path(project): Path<String>,
                     Json(body): Json<Value>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("POST /api/v4/projects/{project}/hooks"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::CREATED,
                            Json(json!({
                                "id": 555,
                                "url": body["url"],
                                "push_events": body["push_events"],
                                "merge_requests_events": body["merge_requests_events"],
                                "pipeline_events": body["pipeline_events"],
                                "deployment_events": body["deployment_events"],
                                "issues_events": body["issues_events"]
                            })),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/hooks/{hook_id}",
                delete(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Path((project, hook_id)): Path<(String, u64)>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("DELETE /api/v4/projects/{project}/hooks/{hook_id}"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        if hook_id == 9999 {
                            return (StatusCode::NOT_FOUND, Json(json!({ "message": "404 Hook Not Found" })));
                        }
                        (StatusCode::NO_CONTENT, Json(Value::Null))
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/repository/branches",
                post(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Path(project): Path<String>,
                     Json(body): Json<Value>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("POST /api/v4/projects/{project}/repository/branches"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        let branch = body["branch"].as_str().unwrap_or("branch");
                        (
                            StatusCode::CREATED,
                            Json(json!({
                                "name": branch,
                                "commit": { "id": "deadbeef01" },
                                "web_url": format!("{}/acme/eng/core-api/-/tree/{branch}", st.base_url)
                            })),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/merge_requests",
                post(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Path(project): Path<String>,
                     Json(body): Json<Value>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("POST /api/v4/projects/{project}/merge_requests"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::CREATED,
                            Json(json!({
                                "id": 8801,
                                "iid": 15,
                                "title": body["title"],
                                "state": "opened",
                                "web_url": format!("{}/acme/eng/core-api/-/merge_requests/15", st.base_url)
                            })),
                        )
                    },
                )
                .get(
                    |State(st): State<MockGitLabState>, headers: HeaderMap, Path(project): Path<String>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("GET /api/v4/projects/{project}/merge_requests"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::OK,
                            Json(json!([
                                {
                                    "id": 8801,
                                    "iid": 15,
                                    "title": "Draft: PROJ-10 WIP feature",
                                    "state": "opened",
                                    "draft": true,
                                    "detailed_merge_status": "conflict",
                                    "has_conflicts": true,
                                    "approvals_before_merge": 2,
                                    "source_branch": "feature/PROJ-10",
                                    "target_branch": "main",
                                    "author": { "username": "alice" },
                                    "web_url": format!("{}/acme/eng/core-api/-/merge_requests/15", st.base_url),
                                    "updated_at": "2026-12-10T10:00:00Z"
                                },
                                {
                                    "id": 8800,
                                    "iid": 14,
                                    "title": "PROJ-9 Shipped fix",
                                    "state": "merged",
                                    "draft": false,
                                    "detailed_merge_status": "not_open",
                                    "has_conflicts": false,
                                    "approvals_required": 1,
                                    "approvals_count": 1,
                                    "source_branch": "fix/PROJ-9",
                                    "target_branch": "main",
                                    "author": { "username": "bob" },
                                    "web_url": format!("{}/acme/eng/core-api/-/merge_requests/14", st.base_url),
                                    "updated_at": "2026-12-09T10:00:00Z"
                                }
                            ])),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/merge_requests/{iid}/approvals",
                get(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Path((_project, iid)): Path<(String, u64)>| async move {
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::OK,
                            Json(json!({
                                "id": iid,
                                "approvals_required": 2,
                                "approvals_left": 1,
                                "approved_by": [{ "user": { "username": "reviewer1" } }]
                            })),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/pipelines",
                get(
                    |State(st): State<MockGitLabState>, headers: HeaderMap, Path(project): Path<String>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("GET /api/v4/projects/{project}/pipelines"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::OK,
                            Json(json!([{
                                "id": 701,
                                "iid": 21,
                                "ref": "main",
                                "sha": "abc701",
                                "status": "success",
                                "source": "push",
                                "web_url": format!("{}/acme/eng/core-api/-/pipelines/701", st.base_url),
                                "duration": 64,
                                "created_at": "2026-12-10T09:00:00Z",
                                "updated_at": "2026-12-10T09:01:04Z"
                            }])),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/pipelines/{pipeline_id}/jobs",
                get(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Path((project, pipeline_id)): Path<(String, u64)>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("GET /api/v4/projects/{project}/pipelines/{pipeline_id}/jobs"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::OK,
                            Json(json!([{
                                "id": 9001,
                                "name": "unit-tests",
                                "stage": "test",
                                "status": "success",
                                "web_url": format!("{}/acme/eng/core-api/-/jobs/9001", st.base_url),
                                "duration": 42.6
                            }])),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/environments",
                get(
                    |State(st): State<MockGitLabState>, headers: HeaderMap, Path(project): Path<String>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("GET /api/v4/projects/{project}/environments"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::OK,
                            Json(json!([{
                                "id": 3,
                                "name": "production",
                                "external_url": "https://api.example.com",
                                "state": "available"
                            }])),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/deployments",
                get(
                    |State(st): State<MockGitLabState>, headers: HeaderMap, Path(project): Path<String>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("GET /api/v4/projects/{project}/deployments"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::OK,
                            Json(json!([{
                                "id": 301,
                                "iid": 12,
                                "ref": "main",
                                "sha": "abc701",
                                "status": "success",
                                "environment": { "name": "production" },
                                "deployable": { "web_url": format!("{}/acme/eng/core-api/-/jobs/9002", st.base_url) },
                                "user": { "username": "deployer" },
                                "created_at": "2026-12-10T09:05:00Z"
                            }])),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/issues",
                post(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Path(project): Path<String>,
                     Json(body): Json<Value>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("POST /api/v4/projects/{project}/issues"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::CREATED,
                            Json(json!({
                                "id": 4001,
                                "iid": 8,
                                "title": body["title"],
                                "description": body["description"],
                                "state": "opened",
                                "labels": ["bug", "sync"],
                                "web_url": format!("{}/acme/eng/core-api/-/issues/8", st.base_url)
                            })),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/issues/{iid}",
                put(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Path((project, iid)): Path<(String, u64)>,
                     Json(body): Json<Value>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("PUT /api/v4/projects/{project}/issues/{iid}"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::OK,
                            Json(json!({
                                "id": 4001,
                                "iid": iid,
                                "title": body.get("title").and_then(Value::as_str).unwrap_or("Updated"),
                                "description": body.get("description"),
                                "state": "closed",
                                "labels": ["bug"],
                                "web_url": format!("{}/acme/eng/core-api/-/issues/{iid}", st.base_url)
                            })),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/issues/{iid}/notes",
                post(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Path((project, iid)): Path<(String, u64)>,
                     Json(body): Json<Value>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("POST /api/v4/projects/{project}/issues/{iid}/notes"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::CREATED,
                            Json(json!({
                                "id": 77,
                                "body": body["body"],
                                "author": { "username": "gitlab-bot" },
                                "created_at": "2026-12-10T10:15:00Z"
                            })),
                        )
                    },
                ),
            )
            .route(
                "/api/v4/projects/{project}/pipeline",
                post(
                    |State(st): State<MockGitLabState>,
                     headers: HeaderMap,
                     Path(project): Path<String>,
                     Json(body): Json<Value>| async move {
                        st.calls
                            .lock()
                            .unwrap()
                            .push(format!("POST /api/v4/projects/{project}/pipeline"));
                        if let Err(err) = check_auth(&headers, &st) {
                            return err;
                        }
                        (
                            StatusCode::CREATED,
                            Json(json!({ "id": 702, "ref": body["ref"], "status": "created" })),
                        )
                    },
                ),
            )
            .with_state(state);

    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    (addr, calls)
}

async fn spawn_mock_gitlab_https() -> (SocketAddr, tokio::task::JoinHandle<()>) {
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
                let mut buf = [0_u8; 4096];
                let n = tls_stream.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let authorized = req
                    .lines()
                    .any(|l| l.eq_ignore_ascii_case("private-token: glpat-tls-token"));

                let (status, body) = if !authorized {
                    ("401 Unauthorized", "{\"message\":\"unauthorized\"}")
                } else if first_line.contains("/api/v4/user") {
                    ("200 OK", "{\"id\":1,\"username\":\"tls-admin\"}")
                } else if first_line.contains("/api/v4/version") {
                    ("200 OK", "{\"version\":\"17.5.0-ee\"}")
                } else {
                    ("404 Not Found", "{\"message\":\"not found\"}")
                };

                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tls_stream.write_all(resp.as_bytes()).await;
                let _ = tls_stream.shutdown().await;
            });
        }
    });

    (addr, handle)
}

fn make_ctx(base_url: &str, auth_mode: &str, token: &str, allowlist: Vec<String>) -> PluginContext {
    let mut secrets = SecretMap::new();
    if auth_mode == "oauth" {
        secrets.insert("oauth_access_token", token);
    } else {
        secrets.insert("api_token", token);
    }
    secrets.insert("webhook_secret", "gitlab-wh-secret");

    PluginContext {
        organization_id: 1,
        project_id: Some(10),
        config: json!({
            "base_url": base_url,
            "auth_mode": auth_mode,
            "default_repo": "acme/eng/core-api"
        }),
        secrets,
        ssrf_policy: SsrfPolicy::new(allowlist),
        tls: SelfHostedTlsConfig::default(),
    }
}

#[tokio::test]
async fn gitlab_client_enforces_custom_ca_tls_insecure_flag_and_ssrf_policy() {
    let (addr, handle) = spawn_mock_gitlab_https().await;
    let base_url = format!("https://127.0.0.1:{}", addr.port());
    let client = GitLabClient::new();

    // 1. SSRF blocks 127.0.0.1 without allowlist
    let strict_ctx = make_ctx(&base_url, "pat", "glpat-tls-token", vec![]);
    assert!(matches!(
        client.test_connection(&strict_ctx).await,
        Err(SdkError::SsrfBlocked(_, _))
    ));

    // 2. Cloud metadata is unconditionally blocked even with allowlist
    let mut meta_ctx = make_ctx(
        "http://169.254.169.254",
        "pat",
        "glpat-tls-token",
        vec!["169.254.0.0/16".to_owned()],
    );
    assert!(matches!(
        client.test_connection(&meta_ctx).await,
        Err(SdkError::SsrfBlocked(_, _))
    ));
    meta_ctx.config["base_url"] = json!(base_url.clone());

    // 3. Untrusted self-signed cert is rejected when custom_ca_pem is None and allow_insecure_tls is false
    let untrusted_ctx = make_ctx(&base_url, "pat", "glpat-tls-token", vec!["127.0.0.1".to_owned()]);
    assert!(matches!(
        client.test_connection(&untrusted_ctx).await,
        Err(SdkError::Transport(_))
    ));

    // 4. Custom CA PEM trusts the local HTTPS server
    let mut ca_ctx = untrusted_ctx.clone();
    ca_ctx.tls.custom_ca_pem = Some(TEST_CA_PEM.to_owned());
    let report = client.test_connection(&ca_ctx).await.unwrap();
    assert!(report.reachable);
    assert!(report.authenticated);
    assert_eq!(report.username.as_deref(), Some("tls-admin"));
    assert_eq!(report.version.as_deref(), Some("17.5.0-ee"));

    // 5. allow_insecure_tls succeeds without custom CA
    let mut insecure_ctx = untrusted_ctx;
    insecure_ctx.tls.allow_insecure_tls = true;
    let report2 = client.test_connection(&insecure_ctx).await.unwrap();
    assert!(report2.reachable && report2.authenticated);

    handle.abort();
}

#[tokio::test]
async fn gitlab_client_api_v4_pat_oauth_and_all_endpoints_work_against_mock_server() {
    let (addr, calls) = spawn_mock_gitlab_http().await;
    let base_url = format!("http://127.0.0.1:{}", addr.port());
    let client = GitLabClient::new();

    // 1. Bad PAT reports reachable=true, authenticated=false
    let bad_ctx = make_ctx(&base_url, "pat", "wrong-token", vec!["127.0.0.1".to_owned()]);
    let bad_report = client.test_connection(&bad_ctx).await.unwrap();
    assert!(bad_report.reachable);
    assert!(!bad_report.authenticated);

    // 2. OAuth code exchange + refresh + Bearer auth
    let pat_ctx = make_ctx(&base_url, "pat", "glpat-valid-token", vec!["127.0.0.1".to_owned()]);
    let oauth_tok = client
        .exchange_oauth_code(
            &pat_ctx,
            &base_url,
            "client-id",
            "client-secret",
            "auth-code-1",
            "https://jira.example.com/cb",
        )
        .await
        .unwrap();
    assert_eq!(oauth_tok.access_token, "oauth-valid-access");
    assert_eq!(oauth_tok.refresh_token.as_deref(), Some("oauth-refresh-1"));

    let refreshed = client
        .refresh_oauth_token(&pat_ctx, &base_url, "client-id", "client-secret", "oauth-refresh-1")
        .await
        .unwrap();
    assert_eq!(refreshed.access_token, "oauth-refreshed-access");

    let oauth_ctx = make_ctx(&base_url, "oauth", "oauth-valid-access", vec!["127.0.0.1".to_owned()]);
    let oauth_report = client.test_connection(&oauth_ctx).await.unwrap();
    assert!(oauth_report.authenticated);
    assert_eq!(oauth_report.username.as_deref(), Some("gitlab-bot"));
    assert_eq!(oauth_report.version.as_deref(), Some("17.4.2-ee"));

    // 3. Groups & projects (including nested group path)
    let groups = client.list_groups(&pat_ctx, Some("eng"), 20).await.unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].full_path, "acme/eng");

    let group_projects = client
        .list_projects(&pat_ctx, Some("acme/eng"), None, 50)
        .await
        .unwrap();
    assert_eq!(group_projects.len(), 1);
    assert_eq!(group_projects[0].path_with_namespace, "acme/eng/core-api");

    // 4. Webhooks register & remove (including 404 idempotency)
    let hook = client
        .register_webhook(
            &pat_ctx,
            "acme/eng/core-api",
            RegisterWebhookInput::new(
                "https://jira.example.com/webhooks/gitlab/instance/1",
                Some("wh-secret".to_owned()),
            ),
        )
        .await
        .unwrap();
    assert_eq!(hook.id, 555);
    assert!(hook.deployment_events);
    assert!(hook.issues_events);

    client.remove_webhook(&pat_ctx, "acme/eng/core-api", 555).await.unwrap();
    client
        .remove_webhook(&pat_ctx, "acme/eng/core-api", 9999)
        .await
        .unwrap();

    // 5. Branches & Merge Requests (Draft, Conflicts, Approvals, Merged)
    let branch = client
        .create_branch(
            &pat_ctx,
            CreateBranchInput {
                repo: "acme/eng/core-api".to_owned(),
                branch_name: "feature/PROJ-10".to_owned(),
                source_ref: "main".to_owned(),
            },
        )
        .await
        .unwrap();
    assert_eq!(branch.name, "feature/PROJ-10");
    assert_eq!(branch.commit_sha, "deadbeef01");

    let mr = client
        .create_merge_request(
            &pat_ctx,
            CreateMergeRequestInput {
                repo: "acme/eng/core-api".to_owned(),
                title: "PROJ-10 Implement integration".to_owned(),
                description: Some("Details".to_owned()),
                source_branch: "feature/PROJ-10".to_owned(),
                target_branch: "main".to_owned(),
            },
        )
        .await
        .unwrap();
    assert_eq!(mr.number, 15);

    let mrs = client
        .list_merge_requests(&pat_ctx, "acme/eng/core-api", Some("all"), 20)
        .await
        .unwrap();
    assert_eq!(mrs.len(), 2);
    assert!(mrs[0].draft);
    assert!(mrs[0].has_conflicts);
    assert_eq!(mrs[0].merge_status, "conflict");
    assert_eq!(mrs[0].approvals_required, 2);
    assert_eq!(mrs[0].approvals_count, 1);
    assert_eq!(mrs[1].state, "merged");
    assert_eq!(mrs[1].approvals_count, 1);

    // 6. Pipelines, Jobs, Environments, Deployments
    let pipelines = client
        .list_pipelines(&pat_ctx, "acme/eng/core-api", Some("main"), 10)
        .await
        .unwrap();
    assert_eq!(pipelines.len(), 1);
    assert_eq!(pipelines[0].duration_secs, Some(64));

    let jobs = client
        .list_pipeline_jobs(&pat_ctx, "acme/eng/core-api", 701, 50)
        .await
        .unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].duration_secs, Some(43));

    let envs = client
        .list_environments(&pat_ctx, "acme/eng/core-api", 20)
        .await
        .unwrap();
    assert_eq!(envs[0].name, "production");

    let deployments = client
        .list_deployments(&pat_ctx, "acme/eng/core-api", Some("production"), 20)
        .await
        .unwrap();
    assert_eq!(deployments[0].environment_name, "production");
    assert_eq!(deployments[0].creator_username.as_deref(), Some("deployer"));

    // 7. Issues & Notes (bi-directional sync primitives)
    let created_issue = client
        .create_issue(
            &pat_ctx,
            "acme/eng/core-api",
            CreateGitLabIssueInput {
                title: "Sync test issue".to_owned(),
                description: Some("From Compasify".to_owned()),
                labels: vec!["bug".to_owned(), "sync".to_owned()],
            },
        )
        .await
        .unwrap();
    assert_eq!(created_issue.iid, 8);

    let updated_issue = client
        .update_issue(
            &pat_ctx,
            "acme/eng/core-api",
            8,
            UpdateGitLabIssueInput {
                title: Some("Updated sync issue".to_owned()),
                state_event: Some("close".to_owned()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(updated_issue.state, "closed");

    let note = client
        .add_issue_note(&pat_ctx, "acme/eng/core-api", 8, "Synced from PROJ-10")
        .await
        .unwrap();
    assert_eq!(note.body, "Synced from PROJ-10");

    assert!(!calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn gitlab_plugin_implements_integration_plugin_and_scm_provider_preserving_m6_id() {
    let (addr, _calls) = spawn_mock_gitlab_http().await;
    let base_url = format!("http://127.0.0.1:{}", addr.port());
    let plugin = GitLabPlugin::new();

    let desc = plugin.descriptor();
    assert_eq!(desc.id, GITLAB_PLUGIN_ID);
    assert_eq!(desc.id, "dev-gitlab");
    assert_eq!(desc.category, PluginCategory::ScmCicd);
    assert!(desc.ui_slots.iter().any(|s| s.slot_id == "gitlab-issue-panel"));
    assert!(desc.ui_slots.iter().any(|s| s.slot_id == "gitlab-create-branch"));
    assert!(desc.ui_slots.iter().any(|s| s.slot_id == "gitlab-project-tab"));
    assert!(
        desc.automation_actions
            .iter()
            .any(|a| a.action_id == "trigger_gitlab_pipeline")
    );

    // Health check: unconfigured -> Unknown, valid -> Healthy, bad auth -> Degraded
    let empty_ctx = make_ctx("", "pat", "", vec![]);
    assert_eq!(
        plugin.health_check(&empty_ctx).await.unwrap().state,
        PluginHealthState::Unknown
    );

    let ok_ctx = make_ctx(&base_url, "pat", "glpat-valid-token", vec!["127.0.0.1".to_owned()]);
    assert_eq!(
        plugin.health_check(&ok_ctx).await.unwrap().state,
        PluginHealthState::Healthy
    );

    let bad_ctx = make_ctx(&base_url, "pat", "wrong", vec!["127.0.0.1".to_owned()]);
    assert_eq!(
        plugin.health_check(&bad_ctx).await.unwrap().state,
        PluginHealthState::Degraded
    );

    // UI slots
    let issue_target = UiSlotTarget::Issue {
        issue_id: 1,
        issue_key: "PROJ-1".to_owned(),
        project_id: 10,
        project_key: "PROJ".to_owned(),
    };
    let panel = plugin
        .render_ui_slot(&ok_ctx, "gitlab-issue-panel", issue_target.clone())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(panel.plugin_id, "dev-gitlab");
    assert_eq!(panel.items.len(), 1);

    let create_branch_slot = plugin
        .render_ui_slot(&ok_ctx, "gitlab-create-branch", issue_target)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(create_branch_slot.badge.as_deref(), Some("feature/PROJ-1"));

    let proj_tab = plugin
        .render_ui_slot(
            &ok_ctx,
            "gitlab-project-tab",
            UiSlotTarget::Project {
                project_id: 10,
                project_key: "PROJ".to_owned(),
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(proj_tab.action_url.as_deref(), Some("/projects/10/apps/dev-gitlab"));

    // Automation action
    let action_res = plugin
        .execute_automation_action(
            &ok_ctx,
            "trigger_gitlab_pipeline",
            json!({ "project": "acme/eng/core-api", "ref": "main" }),
        )
        .await
        .unwrap();
    assert_eq!(action_res.status, "success");
    assert!(matches!(
        plugin
            .execute_automation_action(&ok_ctx, "unknown_action", json!({}))
            .await,
        Err(SdkError::UnsupportedAction { .. })
    ));

    // ScmProvider methods
    let repos = plugin.list_repositories(&ok_ctx).await.unwrap();
    assert_eq!(repos[0].full_name, "acme/eng/core-api");

    let pipe_status = plugin
        .fetch_pipeline_status(&ok_ctx, "acme/eng/core-api", "main")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pipe_status.pipeline_id, "701");
    assert_eq!(pipe_status.status, "success");

    let push_body = serde_json::to_vec(&json!({
        "object_kind": "push",
        "ref": "refs/heads/feature/PROJ-77",
        "project": { "path_with_namespace": "acme/eng/core-api" },
        "user_username": "alice",
        "commits": [{ "id": "111", "message": "PROJ-77 #done" }]
    }))
    .unwrap();

    // Wrong webhook token fails closed
    assert!(matches!(
        plugin
            .verify_and_normalize_webhook(
                &ok_ctx,
                &[
                    ("X-Gitlab-Event".to_owned(), "Push Hook".to_owned()),
                    ("X-Gitlab-Token".to_owned(), "wrong".to_owned()),
                ],
                &push_body,
            )
            .await,
        Err(SdkError::AuthFailed(_))
    ));

    let scm_event = plugin
        .verify_and_normalize_webhook(
            &ok_ctx,
            &[
                ("X-Gitlab-Event".to_owned(), "Push Hook".to_owned()),
                ("X-Gitlab-Token".to_owned(), "gitlab-wh-secret".to_owned()),
            ],
            &push_body,
        )
        .await
        .unwrap();
    assert_eq!(scm_event.issue_keys, vec!["PROJ-77"]);
    assert_eq!(scm_event.branch.as_deref(), Some("feature/PROJ-77"));
}
