use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    ChatUserLink, CiAlertReceiver, Comment, ConfluenceInstance, EmailMessageThread, GranteeType, Issue,
    IssueConfluenceLink, IssueDevLink, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, IssueType,
    OrgRole, OrganizationMember, PermissionScheme, PermissionSchemeGrant, Project, ProjectPermission, ProjectRole,
    ProjectRoleAssignment, SecurityMemberType, SubjectType, User, Worklog,
};
use app::services::enterprise_integrations::SmartLinkService;
use hmac::{Hmac, KeyInit, Mac};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type HmacSha256 = Hmac<Sha256>;

// Test-only localhost leaf cert/key signed by an untrusted test CA (valid 2026-2095, SAN: localhost, 127.0.0.1).
const TEST_UNTRUSTED_LEAF_CERT_PEM: &str = "\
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

const TEST_UNTRUSTED_LEAF_KEY_PEM: &str = "\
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

struct ChildGuard(Option<Child>);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn spawn_local_tls_smart_page_server(title: &str) -> (u16, ChildGuard) {
    let script = r#"
const https = require('node:https');
const title = process.env.PAGE_TITLE || 'Mock TLS';
const srv = https.createServer({ key: process.env.TLS_KEY, cert: process.env.TLS_CERT }, (req, res) => {
  res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
  res.end(`<!doctype html><html><head><title>${title}</title></head><body>ok</body></html>`);
});
srv.listen(0, '127.0.0.1', () => {
  const addr = srv.address();
  console.log('PORT:' + addr.port);
});
"#;

    let mut child = Command::new("node")
        .arg("-e")
        .arg(script)
        .env("TLS_CERT", TEST_UNTRUSTED_LEAF_CERT_PEM)
        .env("TLS_KEY", TEST_UNTRUSTED_LEAF_KEY_PEM)
        .env("PAGE_TITLE", title)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn local node TLS mock server");

    let stdout = child.stdout.take().expect("node stdout");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    reader.read_line(&mut line).expect("read bound port from node");
    let port: u16 = line
        .trim()
        .strip_prefix("PORT:")
        .expect("expected PORT:<n>")
        .parse()
        .expect("valid port u16");

    (port, ChildGuard(Some(child)))
}

fn sign_slack(secret: &str, ts: i64, body: &[u8]) -> String {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(b"v0:");
    mac.update(ts.to_string().as_bytes());
    mac.update(b":");
    mac.update(body);
    format!("v0={}", hex::encode(mac.finalize().into_bytes()))
}

fn sign_hmac_hex(secret: &str, body: &[u8]) -> String {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

async fn read_http_request(stream: &mut tokio::net::TcpStream) -> (String, String, String) {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0_u8; 4096];
    let mut expected_total = None;
    let mut header_end = None;

    loop {
        let n = stream.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if header_end.is_none()
            && let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n")
        {
            let h_end = pos + 4;
            header_end = Some(h_end);
            let head_str = String::from_utf8_lossy(&buf[..pos]);
            let content_len = head_str
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        v.trim().parse::<usize>().ok()
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            expected_total = Some(h_end + content_len);
        }
        if let Some(total) = expected_total
            && buf.len() >= total
        {
            break;
        }
    }

    let raw = String::from_utf8_lossy(&buf).to_string();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let first_line = head.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET").to_owned();
    let target = parts.next().unwrap_or("/").to_owned();
    (method, target, body.to_owned())
}

async fn spawn_mock_http_sink() -> (SocketAddr, Arc<Mutex<Vec<(String, String, String)>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock sink");
    let addr = listener.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(Vec::new()));
    let captured_clone = Arc::clone(&captured);

    tokio::spawn(async move {
        let base_url = format!("http://127.0.0.1:{}", addr.port());
        while let Ok((mut stream, _)) = listener.accept().await {
            let cap = Arc::clone(&captured_clone);
            let base_inner = base_url.clone();
            tokio::spawn(async move {
                let (method, target, body) = read_http_request(&mut stream).await;
                let path = target.split('?').next().unwrap_or("/").to_owned();
                cap.lock().unwrap().push((method.clone(), path.clone(), body.clone()));

                let (status, content_type, body_bytes): (&str, &str, Vec<u8>) = match (method.as_str(), path.as_str()) {
                    ("GET", "/rest/api/content/456") => (
                        "200 OK",
                        "application/json",
                        json!({
                            "id": "456",
                            "title": "Reporter Spec",
                            "space": { "key": "ENG" },
                            "version": { "number": 1, "when": "2026-12-10T10:00:00Z" },
                            "body": { "storage": { "value": "<p>Reporter spec body</p>" } },
                            "_links": { "webui": "/spaces/ENG/pages/456" }
                        })
                        .to_string()
                        .into_bytes(),
                    ),
                    ("PUT", p) if p.starts_with("/rest/api/content/") && p.contains("/property/") => {
                        ("200 OK", "application/json", b"{\"ok\":true}".to_vec())
                    }
                    ("POST", "/api/v4/projects/42/repository/branches") => {
                        let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                        let bname = v["branch"].as_str().unwrap_or("feat/x");
                        (
                            "201 Created",
                            "application/json",
                            json!({
                                "name": bname,
                                "commit": { "id": "deadbeef1234" },
                                "web_url": format!("{base_inner}/group/repo-a/-/tree/{bname}")
                            })
                            .to_string()
                            .into_bytes(),
                        )
                    }
                    ("POST", "/api/v4/projects/42/merge_requests") => {
                        let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                        (
                            "201 Created",
                            "application/json",
                            json!({
                                "id": 500,
                                "iid": 19,
                                "title": v["title"].as_str().unwrap_or("MR"),
                                "state": "opened",
                                "web_url": format!("{base_inner}/group/repo-a/-/merge_requests/19")
                            })
                            .to_string()
                            .into_bytes(),
                        )
                    }
                    ("GET", "/plain-page") => (
                        "200 OK",
                        "text/html; charset=utf-8",
                        b"<html><head><title>Plain Page</title></head><body>ok</body></html>".to_vec(),
                    ),
                    _ => ("200 OK", "application/json", b"{\"ok\":true}".to_vec()),
                };

                let hdr = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body_bytes.len()
                );
                let _ = stream.write_all(hdr.as_bytes()).await;
                let _ = stream.write_all(&body_bytes).await;
            });
        }
    });

    (addr, captured)
}

#[laravel::test]
async fn chat_user_link_cross_org_hijack_manual_guard_suspended_user_and_delete(
    app: Application,
) -> laravel::Result<()> {
    let owner_a = User::factory().create().await?;
    let member_a = User::factory().create().await?;
    let owner_b = User::factory().create().await?;

    let org_a = create_organization_with_defaults(&owner_a, "ChatSec Org A", Some("chatsec-a")).await?;
    let _org_b = create_organization_with_defaults(&owner_b, "ChatSec Org B", Some("chatsec-b")).await?;

    create!(OrganizationMember {
        organization_id: org_a.id,
        user_id: member_a.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let (sink_addr, _) = spawn_mock_http_sink().await;
    let sink_url = format!("http://127.0.0.1:{}/slack", sink_addr.port());

    let conn_a: Value = app
        .post("/admin/chat-connections")
        .acting_as(&owner_a)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Slack A",
            "platform": "slack",
            "webhook_url": &sink_url,
            "signing_secret": "secret-org-a",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let conn_a_id = conn_a["id"].as_u64().unwrap();

    let conn_b: Value = app
        .post("/admin/chat-connections")
        .acting_as(&owner_b)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Slack B",
            "platform": "slack",
            "webhook_url": &sink_url,
            "signing_secret": "secret-org-b",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let conn_b_id = conn_b["id"].as_u64().unwrap();

    // 1. Non-admin member cannot perform unverified manual chat-link binding (403)
    app.post("/profile/chat-link")
        .acting_as(&member_a)
        .header("Accept", "application/json")
        .json(json!({
            "chat_connection_id": conn_a_id,
            "external_workspace_id": "T-SHARED",
            "external_user_id": "U-TARGET",
        }))
        .await
        .assert_forbidden();

    // 2. Org A admin manually binds (T-SHARED, U-TARGET) -> 201
    let link_a_dto: Value = app
        .post("/profile/chat-link")
        .acting_as(&owner_a)
        .header("Accept", "application/json")
        .json(json!({
            "chat_connection_id": conn_a_id,
            "external_workspace_id": "T-SHARED",
            "external_user_id": "U-TARGET",
        }))
        .await
        .assert_status(201)
        .json();
    let link_a_id = link_a_dto["id"].as_u64().unwrap();

    // 3. Org B admin binding the same external IDs creates an isolated Org B row and NEVER hijacks Org A's link
    let link_b_dto: Value = app
        .post("/profile/chat-link")
        .acting_as(&owner_b)
        .header("Accept", "application/json")
        .json(json!({
            "chat_connection_id": conn_b_id,
            "external_workspace_id": "T-SHARED",
            "external_user_id": "U-TARGET",
        }))
        .await
        .assert_status(201)
        .json();
    let link_b_id = link_b_dto["id"].as_u64().unwrap();
    assert_ne!(link_a_id, link_b_id);

    let link_a_row = ChatUserLink::find_or_fail(link_a_id).await?;
    assert_eq!(link_a_row.organization_id, org_a.id);
    assert_eq!(link_a_row.user_id, owner_a.id);

    // 4. Signed token minted in Org A cannot be redeemed by Org B user (403)
    let now_secs = laravel::time::Timestamp::now().as_second();
    let link_cmd_body = b"team_id=T-SHARED&user_id=U-TOKEN&command=%2Fjira&text=link".to_vec();
    let link_cmd_sig = sign_slack("secret-org-a", now_secs, &link_cmd_body);
    let link_cmd_resp: Value = app
        .post(format!("/webhooks/chat/slack/{conn_a_id}/commands"))
        .header("content-type", "application/x-www-form-urlencoded")
        .header("x-slack-request-timestamp", now_secs.to_string())
        .header("x-slack-signature", &link_cmd_sig)
        .body(link_cmd_body)
        .await
        .assert_status(200)
        .json();
    let text = link_cmd_resp["text"].as_str().unwrap();
    let tok_start = text.find("?token=").unwrap() + 7;
    let org_a_token = text[tok_start..].split_whitespace().next().unwrap().to_owned();

    app.post("/profile/chat-link")
        .acting_as(&owner_b)
        .header("Accept", "application/json")
        .json(json!({ "token": org_a_token }))
        .await
        .assert_forbidden();

    // 5. Suspended user is blocked in ChatOpsService::resolve_linked_user
    let mut owner_a_mut = owner_a.clone();
    update!(owner_a_mut {
        suspended_at: Some(laravel::now()),
    })
    .await?;

    let mine_body = b"team_id=T-SHARED&user_id=U-TARGET&command=%2Fjira&text=mine".to_vec();
    let mine_sig = sign_slack("secret-org-a", now_secs, &mine_body);
    let mine_resp: Value = app
        .post(format!("/webhooks/chat/slack/{conn_a_id}/commands"))
        .header("content-type", "application/x-www-form-urlencoded")
        .header("x-slack-request-timestamp", now_secs.to_string())
        .header("x-slack-signature", &mine_sig)
        .body(mine_body)
        .await
        .assert_status(200)
        .json();
    assert!(
        mine_resp["text"].as_str().unwrap_or("").contains("not linked"),
        "suspended user must not resolve in ChatOps: {mine_resp}"
    );

    // 6. DELETE /profile/chat-link/{id} deletes own link and rejects cross-org/other-user link with 404
    app.delete(format!("/profile/chat-link/{link_a_id}"))
        .acting_as(&owner_b)
        .header("Accept", "application/json")
        .await
        .assert_not_found();

    let del_resp: Value = app
        .delete(format!("/profile/chat-link/{link_b_id}"))
        .acting_as(&owner_b)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(del_resp["deleted"], true);
    assert!(ChatUserLink::find(link_b_id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn project_ci_alert_receivers_rbac_and_settings_visibility(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let proj_admin = User::factory().create().await?;
    let proj_viewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "ProjCI Org", Some("projci-org")).await?;

    for u in [&proj_admin, &proj_viewer] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "CIA", "name": "CI Alert Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("CIA"))
        .await?
        .unwrap();

    let admins_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Administrators"))
            .await?
            .unwrap();
    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();

    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: admins_role.id,
        subject_type: SubjectType::User,
        subject_id: proj_admin.id,
    })
    .await?;
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers_role.id,
        subject_type: SubjectType::User,
        subject_id: proj_viewer.id,
    })
    .await?;

    // 1. Non-Org-Admin Project Admin creates and deletes project-scoped CI/Alert receiver without 403
    let rec_dto: Value = app
        .post(format!("/projects/{}/ci-alert-receivers", project.id))
        .acting_as(&proj_admin)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Proj Sentry",
            "kind": "alert",
            "provider": "sentry",
            "secret": "proj-sentry-secret",
        }))
        .await
        .assert_status(201)
        .json();
    let rec_id = rec_dto["id"].as_u64().unwrap();
    assert_eq!(rec_dto["project_id"], project.id);

    // 2. Project Admin sees receiver in Settings Inertia props
    app.get(format!("/projects/{}/settings", project.id))
        .acting_as(&proj_admin)
        .await
        .assert_inertia()
        .component("Projects/Settings")
        .equals("canAdminister", true)
        .has_count("ciAlertReceivers", 1);

    // 3. Browse-only Viewer receives empty ciAlertReceivers on Settings and gets 403 on create/delete
    app.get(format!("/projects/{}/settings", project.id))
        .acting_as(&proj_viewer)
        .await
        .assert_inertia()
        .component("Projects/Settings")
        .equals("canAdminister", false)
        .has_count("ciAlertReceivers", 0);

    app.post(format!("/projects/{}/ci-alert-receivers", project.id))
        .acting_as(&proj_viewer)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Viewer Attempt",
            "kind": "alert",
            "provider": "sentry",
        }))
        .await
        .assert_forbidden();

    app.delete(format!("/projects/{}/ci-alert-receivers/{}", project.id, rec_id))
        .acting_as(&proj_viewer)
        .header("Accept", "application/json")
        .await
        .assert_forbidden();

    // 4. Project Admin deletes receiver cleanly
    let del_dto: Value = app
        .delete(format!("/projects/{}/ci-alert-receivers/{}", project.id, rec_id))
        .acting_as(&proj_admin)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(del_dto["deleted"], true);
    assert!(CiAlertReceiver::find(rec_id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn reporter_scoped_issue_policy_update_and_devpanel_mapping_alias(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let reporter_member = User::factory().create().await?;
    let other_member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "RepScope Org", Some("repscope-org")).await?;

    for u in [&reporter_member, &other_member] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    let scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Reporter Only Edit",
        is_default: false,
    })
    .await?;
    for perm in [ProjectPermission::BrowseProjects, ProjectPermission::CreateIssues] {
        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission: perm,
            grantee_type: GranteeType::AnyLoggedIn,
        })
        .await?;
    }
    create!(PermissionSchemeGrant {
        permission_scheme_id: scheme.id,
        permission: ProjectPermission::EditIssues,
        grantee_type: GranteeType::Reporter,
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "REP", "name": "Reporter Scoped", "template": "scrum" }))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("REP"))
        .await?
        .unwrap();
    update!(project {
        permission_scheme_id: scheme.id,
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: reporter_member.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Reporter Owned Issue".to_owned(),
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

    let (sink_addr, _) = spawn_mock_http_sink().await;
    let base_url = format!("http://127.0.0.1:{}", sink_addr.port());

    let conf_dto: Value = app
        .post("/admin/confluence-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Mock Conf",
            "base_url": &base_url,
            "auth_mode": "pat",
            "token": "conf-tok",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let conf_id = conf_dto["id"].as_u64().unwrap();

    let gl_dto: Value = app
        .post("/admin/gitlab-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Mock GL",
            "base_url": &base_url,
            "auth_mode": "pat",
            "token": "gl-tok",
            "webhook_secret": "gl-sec",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let gl_id = gl_dto["id"].as_u64().unwrap();

    let map_dto: Value = app
        .post(format!("/projects/{}/gitlab/repo-mappings", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "gitlab_instance_id": gl_id,
            "gitlab_project_id": "42",
            "path_with_namespace": "group/repo-a",
            "default_branch": "main",
        }))
        .await
        .assert_status(201)
        .json();
    let mapping_id = map_dto["id"].as_u64().unwrap();

    // 1. Reporter (with EditIssues granted only to GranteeType::Reporter) succeeds on M7 issue endpoints
    app.post(format!("/issues/{}/confluence-links", issue.id))
        .acting_as(&reporter_member)
        .header("Accept", "application/json")
        .json(json!({
            "confluence_instance_id": conf_id,
            "page_id": "456",
        }))
        .await
        .assert_status(201);

    // 2. Both `mapping_id` and legacy `gitlab_repo_mapping_id` alias succeed
    app.post(format!("/issues/{}/gitlab/branches", issue.id))
        .acting_as(&reporter_member)
        .header("Accept", "application/json")
        .json(json!({
            "mapping_id": mapping_id,
            "branch_name": "feat/rep-1-canonical",
            "source_ref": "main",
        }))
        .await
        .assert_status(201);

    app.post(format!("/issues/{}/gitlab/branches", issue.id))
        .acting_as(&reporter_member)
        .header("Accept", "application/json")
        .json(json!({
            "gitlab_repo_mapping_id": mapping_id,
            "branch_name": "feat/rep-1-alias",
            "source_ref": "main",
        }))
        .await
        .assert_status(201);

    app.post(format!("/issues/{}/gitlab/merge-requests", issue.id))
        .acting_as(&reporter_member)
        .header("Accept", "application/json")
        .json(json!({
            "gitlab_repo_mapping_id": mapping_id,
            "title": "REP-1 MR",
            "source_branch": "feat/rep-1-canonical",
        }))
        .await
        .assert_status(201);

    // 3. Non-reporter member lacks IssuePolicy::update and receives 403
    app.post(format!("/issues/{}/confluence-links", issue.id))
        .acting_as(&other_member)
        .header("Accept", "application/json")
        .json(json!({
            "confluence_instance_id": conf_id,
            "page_id": "456",
        }))
        .await
        .assert_forbidden();

    app.post(format!("/issues/{}/gitlab/branches", issue.id))
        .acting_as(&other_member)
        .header("Accept", "application/json")
        .json(json!({
            "mapping_id": mapping_id,
            "branch_name": "feat/unauthorized",
        }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn project_confluence_hides_security_restricted_issues(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let viewer = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "ConfSec Org", Some("confsec-org")).await?;

    create!(OrganizationMember {
        organization_id: org.id,
        user_id: viewer.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "CFS", "name": "Confluence Security", "template": "scrum" }))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("CFS"))
        .await?
        .unwrap();

    let viewers_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Viewers"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: viewers_role.id,
        subject_type: SubjectType::User,
        subject_id: viewer.id,
    })
    .await?;

    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Restricted Docs",
        description: None,
    })
    .await?;
    let level = create!(IssueSecurityLevel {
        issue_security_scheme_id: scheme.id,
        name: "Owner Only",
        description: None,
        is_default: false,
    })
    .await?;
    create!(IssueSecurityLevelMember {
        issue_security_level_id: level.id,
        member_type: SecurityMemberType::User,
        member_id: Some(owner.id),
    })
    .await?;
    update!(project {
        issue_security_scheme_id: Some(scheme.id),
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let public_issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Public Issue".to_owned(),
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
    let mut secret_issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Secret Issue".to_owned(),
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
    update!(secret_issue {
        security_level_id: Some(level.id),
    })
    .await?;

    let inst = create!(ConfluenceInstance {
        organization_id: org.id,
        name: "Conf",
        base_url: "https://confluence.example.com",
        auth_mode: "pat",
        is_active: true,
    })
    .await?;

    create!(IssueConfluenceLink {
        organization_id: org.id,
        issue_id: public_issue.id,
        confluence_instance_id: inst.id,
        page_id: "100",
        space_key: "ENG",
        title: "Public Spec",
        page_url: "https://confluence.example.com/pages/100",
        created_by: owner.id,
    })
    .await?;
    create!(IssueConfluenceLink {
        organization_id: org.id,
        issue_id: secret_issue.id,
        confluence_instance_id: inst.id,
        page_id: "200",
        space_key: "SEC",
        title: "Top Secret Spec",
        page_url: "https://confluence.example.com/pages/200",
        created_by: owner.id,
    })
    .await?;

    // Viewer sees only Public Spec, never Top Secret Spec
    app.get(format!("/projects/{}/confluence", project.id))
        .acting_as(&viewer)
        .await
        .assert_inertia()
        .component("Projects/Confluence")
        .has_count("linkedPages", 1)
        .first("linkedPages", |lp| {
            lp.equals("issue_key", &public_issue.key)
                .equals("title", "Public Spec")
                .etc()
        });

    // Owner sees both linked pages
    app.get(format!("/projects/{}/confluence", project.id))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("Projects/Confluence")
        .has_count("linkedPages", 2);

    Ok(())
}

#[laravel::test]
async fn smart_link_tls_and_ssrf_isolation_across_hosts(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "SmartTLS Org", Some("smarttls-org")).await?;

    let (tls_insecure_port, _guard_a) = spawn_local_tls_smart_page_server("Insecure Instance Doc");
    let (tls_strict_port, _guard_b) = spawn_local_tls_smart_page_server("Strict Instance Doc");
    let (plain_addr, _) = spawn_mock_http_sink().await;

    // Instance A enables allow_insecure_tls=true for port_a
    app.post("/admin/confluence-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Insecure Conf A",
            "base_url": format!("https://127.0.0.1:{tls_insecure_port}"),
            "auth_mode": "pat",
            "token": "tok-a",
            "allow_insecure_tls": true,
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201);

    // Instance B keeps allow_insecure_tls=false for port_b (both serve untrusted self-signed CA cert)
    app.post("/admin/gitlab-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Strict GL B",
            "base_url": format!("https://127.0.0.1:{tls_strict_port}"),
            "auth_mode": "pat",
            "token": "tok-b",
            "allow_insecure_tls": false,
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201);

    // 1. Target matching Instance A resolves cleanly (200)
    let ok_url = format!("https://127.0.0.1:{tls_insecure_port}/doc");
    let ok_meta: Value = app
        .get(format!(
            "/smart-links/resolve?url={}",
            url::form_urlencoded::byte_serialize(ok_url.as_bytes()).collect::<String>()
        ))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(ok_meta["title"], "Insecure Instance Doc");

    // 2. Target matching Instance B MUST NOT inherit Instance A's allow_insecure_tls=true -> fails TLS verification (502)
    let strict_url = format!("https://127.0.0.1:{tls_strict_port}/doc");
    let strict_err = SmartLinkService::resolve_for_org(org.id, &strict_url)
        .await
        .expect_err("strict TLS host must reject untrusted cert despite insecure sibling instance");
    assert_eq!(strict_err.status(), StatusCode::BAD_GATEWAY);
    app.get(format!(
        "/smart-links/resolve?url={}",
        url::form_urlencoded::byte_serialize(strict_url.as_bytes()).collect::<String>()
    ))
    .acting_as(&owner)
    .header("Accept", "application/json")
    .await
    .assert_status(422);

    // 3. Unrelated port on 127.0.0.1 MUST NOT inherit 127.0.0.1/32 allowlist -> blocked with 422 SSRF
    let unrelated_url = format!("http://127.0.0.1:{}/plain-page", plain_addr.port());
    let ssrf_err = SmartLinkService::resolve_for_org(org.id, &unrelated_url)
        .await
        .expect_err("unrelated port must be blocked by SSRF policy");
    assert_eq!(ssrf_err.status(), StatusCode::UNPROCESSABLE_ENTITY);
    app.get(format!(
        "/smart-links/resolve?url={}",
        url::form_urlencoded::byte_serialize(unrelated_url.as_bytes()).collect::<String>()
    ))
    .acting_as(&owner)
    .header("Accept", "application/json")
    .await
    .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn cross_project_mail_smart_commit_isolation_and_url_scheme_validation(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Iso Org", Some("iso-org")).await?;

    for (key, name) in [("PRJA", "Project A"), ("PRJB", "Project B")] {
        app.post("/projects")
            .acting_as(&owner)
            .json(json!({ "key": key, "name": name, "template": "scrum" }))
            .await
            .assert_redirect();
    }
    let proj_a = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("PRJA"))
        .await?
        .unwrap();
    let proj_b = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("PRJB"))
        .await?
        .unwrap();

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue_a = create_issue(CreateIssueParams {
        project: proj_a.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Project A Issue".to_owned(),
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
    let issue_b = create_issue(CreateIssueParams {
        project: proj_b.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Project B Issue".to_owned(),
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

    // 1. Cross-project Mail-to-Issue isolation ([PRJB-1] + EmailMessageThread pointing to PRJB-1)
    let mail_dto: Value = app
        .post("/admin/mail-ingest")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Proj A Mail",
            "project_id": proj_a.id,
            "ingest_address": "proja@compasify.local",
            "mode": "webhook",
            "webhook_secret": "mail-iso-secret",
        }))
        .await
        .assert_status(201)
        .json();
    let mail_token = mail_dto["webhook_token"].as_str().unwrap();

    create!(EmailMessageThread {
        organization_id: org.id,
        issue_id: issue_b.id,
        message_id: "projb-thread-1@compasify.local",
        subject: Some("Proj B Thread"),
        sender_email: Some(&owner.email),
        created_at: laravel::now(),
    })
    .await?;

    let mail_payload = serde_json::to_vec(&json!({
        "message_id": "<attack-cross-proj@external.test>",
        "in_reply_to": "<projb-thread-1@compasify.local>",
        "from": "attacker@external.test",
        "to": ["proja@compasify.local"],
        "subject": format!("Re: [{}] Cross Project Injection", issue_b.key),
        "text": "Should never attach to Project B.",
    }))
    .unwrap();
    let mail_sig = sign_hmac_hex("mail-iso-secret", &mail_payload);
    let mail_resp: Value = app
        .post(format!("/webhooks/mail/{mail_token}"))
        .header("content-type", "application/json")
        .header("x-hub-signature-256", &mail_sig)
        .body(mail_payload)
        .await
        .assert_status(200)
        .json();
    assert_eq!(mail_resp["action"], "created_issue");
    assert_eq!(
        Comment::query()
            .filter(Comment::issue_id.eq(issue_b.id))
            .count()
            .await?,
        0
    );
    let created_mail_issue = Issue::find_or_fail(mail_resp["issue_id"].as_u64().unwrap()).await?;
    assert_eq!(created_mail_issue.project_id, proj_a.id);

    // 2. Cross-project GitLab Smart Commit & single-mapping unmapped repo isolation
    let (sink_addr, _) = spawn_mock_http_sink().await;
    let base_url = format!("http://127.0.0.1:{}", sink_addr.port());
    let gl_dto: Value = app
        .post("/admin/gitlab-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "GL Iso",
            "base_url": &base_url,
            "auth_mode": "pat",
            "token": "gl-tok",
            "webhook_secret": "gl-iso-secret",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let gl_id = gl_dto["id"].as_u64().unwrap();

    // Only ONE mapping on this instance (for Project A)
    app.post(format!("/projects/{}/gitlab/repo-mappings", proj_a.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "gitlab_instance_id": gl_id,
            "gitlab_project_id": "101",
            "path_with_namespace": "group/repo-a",
            "smart_commits_enabled": true,
        }))
        .await
        .assert_status(201);

    let hook_url = format!("/webhooks/gitlab/instance/{gl_id}");
    // A commit in Project A's repo that mentions PRJB-1 links it, and must NOT modify PRJB-1
    let cross_push = json!({
        "object_kind": "push",
        "ref": "refs/heads/main",
        "project": { "id": 101, "path_with_namespace": "group/repo-a" },
        "commits": [{
            "id": "deadbeef0001",
            "message": format!("{} #time 1h #comment cross-project attempt", issue_b.key),
            "url": format!("{base_url}/group/repo-a/-/commit/deadbeef0001"),
            "author": { "name": "Owner", "email": &owner.email }
        }]
    });
    let cross_resp: Value = app
        .post(&hook_url)
        .header("x-gitlab-token", "gl-iso-secret")
        .header("x-gitlab-event", "Push Hook")
        .json(cross_push)
        .await
        .assert_status(200)
        .json();
    assert_eq!(cross_resp["smart_worklogs"], 0);
    assert_eq!(cross_resp["smart_comments"], 0);
    assert_eq!(
        IssueDevLink::query()
            .filter(IssueDevLink::issue_id.eq(issue_b.id))
            .count()
            .await?,
        1
    );
    assert_eq!(
        Worklog::query()
            .filter(Worklog::issue_id.eq(issue_b.id))
            .count()
            .await?,
        0
    );
    assert_eq!(
        Comment::query()
            .filter(Comment::issue_id.eq(issue_b.id))
            .count()
            .await?,
        0
    );

    // Unmapped repo on single-mapping instance must NOT fall back to Project A
    let unmapped_push = json!({
        "object_kind": "push",
        "ref": "refs/heads/main",
        "project": { "id": 999, "path_with_namespace": "group/unmapped-repo" },
        "commits": [{
            "id": "deadbeef0002",
            "message": format!("{} #comment unmapped repo attempt", issue_a.key),
            "url": format!("{base_url}/group/unmapped-repo/-/commit/deadbeef0002"),
            "author": { "name": "Owner", "email": &owner.email }
        }]
    });
    let unmapped_resp: Value = app
        .post(&hook_url)
        .header("x-gitlab-token", "gl-iso-secret")
        .header("x-gitlab-event", "Push Hook")
        .json(unmapped_push)
        .await
        .assert_status(200)
        .json();
    assert_eq!(unmapped_resp["links_upserted"], 0);
    assert_eq!(unmapped_resp["smart_comments"], 0);
    assert_eq!(
        IssueDevLink::query()
            .filter(IssueDevLink::issue_id.eq(issue_a.id))
            .count()
            .await?,
        0
    );
    assert_eq!(
        Comment::query()
            .filter(Comment::issue_id.eq(issue_a.id))
            .count()
            .await?,
        0
    );

    // 3. Invalid `javascript:` URLs in page_url / web_url rejected with 422
    let conf_dto: Value = app
        .post("/admin/confluence-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Conf XSS Check",
            "base_url": &base_url,
            "auth_mode": "pat",
            "token": "conf-tok",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let conf_id = conf_dto["id"].as_u64().unwrap();

    app.post(format!("/issues/{}/confluence-links", issue_a.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "confluence_instance_id": conf_id,
            "page_id": "xss-1",
            "space_key": "ENG",
            "title": "XSS Link",
            "page_url": "javascript:alert(1)",
        }))
        .await
        .assert_status(422);

    app.post(format!("/projects/{}/gitlab/repo-mappings", proj_a.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "gitlab_instance_id": gl_id,
            "gitlab_project_id": "102",
            "path_with_namespace": "group/xss-repo",
            "web_url": "javascript:alert(1)",
        }))
        .await
        .assert_status(422);

    Ok(())
}
