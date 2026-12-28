use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::console::dispatch_due_mail_polls;
use app::events::IssueCommented;
use app::jobs::PollMailIngestJob;
use app::listeners::automation_triggers::dispatch_single_automation_rule;
use app::mail::IssueNotificationMail;
use app::models::{
    Attachment, AutomationRule, AutomationRuleRun, AutomationRunStatus, ChatUserLink, Comment, EmailMessageThread,
    IntegrationDeliveryLog, Issue, IssueSecurityLevel, IssueSecurityLevelMember, IssueSecurityScheme, IssueType,
    MailIngestConfig, NotificationEventType, NotificationRecipientType, NotificationScheme, NotificationSchemeRule,
    OrgRole, OrganizationMember, Project, SecurityMemberType, SystemSetting, User,
};
use app::services::tiptap;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use hmac::{Hmac, KeyInit, Mac};
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sha2::Sha256;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

type HmacSha256 = Hmac<Sha256>;

fn sign_slack(secret: &str, ts: i64, body: &[u8]) -> String {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(b"v0:");
    mac.update(ts.to_string().as_bytes());
    mac.update(b":");
    mac.update(body);
    format!("v0={}", hex::encode(mac.finalize().into_bytes()))
}

fn sign_teams_b64(secret: &str, body: &[u8]) -> String {
    let mut mac = <HmacSha256 as KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(body);
    format!("HMAC {}", STANDARD.encode(mac.finalize().into_bytes()))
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
            let base = base_url.clone();
            tokio::spawn(async move {
                let (method, target, body) = read_http_request(&mut stream).await;
                cap.lock().unwrap().push((method.clone(), target.clone(), body.clone()));
                let path = target.split('?').next().unwrap_or("/");

                let (ctype, resp_body) = if path == "/smart-page" {
                    (
                        "text/html; charset=utf-8",
                        r#"<!doctype html><html><head>
                            <title>Design Doc — Smart Links</title>
                            <meta property="og:title" content="Architecture RFC #42" />
                            <meta property="og:description" content="Zero-trust integration gateway spec" />
                            <meta property="og:site_name" content="Internal Docs" />
                        </head><body><h1>Hello</h1></body></html>"#
                            .to_owned(),
                    )
                } else if path == "/rest/api/content" {
                    let req_val: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                    (
                        "application/json",
                        json!({
                            "id": "999",
                            "title": req_val["title"].as_str().unwrap_or("Automated Page"),
                            "space": { "key": req_val.pointer("/space/key").and_then(Value::as_str).unwrap_or("ENG") },
                            "version": { "number": 1 },
                            "_links": { "base": base, "webui": "/spaces/ENG/pages/999" }
                        })
                        .to_string(),
                    )
                } else {
                    (
                        "application/json",
                        json!({ "ok": true, "ts": "1700000000.000100" }).to_string(),
                    )
                };

                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp_body.len()
                );
                let _ = stream.write_all(header.as_bytes()).await;
                let _ = stream.write_all(resp_body.as_bytes()).await;
            });
        }
    });

    (addr, captured)
}

async fn spawn_mock_plain_imap(raw_eml: Vec<u8>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock imap");
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let eml = raw_eml.clone();
            tokio::spawn(async move {
                let (reader_half, mut writer) = stream.into_split();
                let mut reader = BufReader::new(reader_half);
                let _ = writer
                    .write_all(b"* OK [CAPABILITY IMAP4rev1 AUTH=PLAIN] Mock IMAP ready\r\n")
                    .await;

                let mut line = String::new();
                while reader.read_line(&mut line).await.unwrap_or(0) > 0 {
                    let trimmed = line.trim();
                    let Some((tag, rest)) = trimmed.split_once(' ') else {
                        line.clear();
                        continue;
                    };
                    let upper = rest.to_ascii_uppercase();
                    if upper.starts_with("LOGIN ") {
                        let _ = writer
                            .write_all(format!("{tag} OK LOGIN completed\r\n").as_bytes())
                            .await;
                    } else if upper.starts_with("SELECT ") {
                        let _ = writer
                            .write_all(
                                format!(
                                    "* 1 EXISTS\r\n* 1 RECENT\r\n* OK [UNSEEN 1] First unseen\r\n{tag} OK [READ-WRITE] SELECT completed\r\n"
                                )
                                .as_bytes(),
                            )
                            .await;
                    } else if upper.starts_with("SEARCH UNSEEN") || upper.starts_with("UID SEARCH UNSEEN") {
                        let _ = writer
                            .write_all(format!("* SEARCH 101\r\n{tag} OK SEARCH completed\r\n").as_bytes())
                            .await;
                    } else if upper.starts_with("UID FETCH ") || upper.starts_with("FETCH ") {
                        let head = format!("* 1 FETCH (UID 101 RFC822 {{{}}}\r\n", eml.len());
                        let _ = writer.write_all(head.as_bytes()).await;
                        let _ = writer.write_all(&eml).await;
                        let _ = writer
                            .write_all(format!("\r\n)\r\n{tag} OK FETCH completed\r\n").as_bytes())
                            .await;
                    } else if upper.starts_with("UID STORE ") || upper.starts_with("STORE ") {
                        let _ = writer
                            .write_all(format!("{tag} OK STORE completed\r\n").as_bytes())
                            .await;
                    } else if upper.starts_with("LOGOUT") {
                        let _ = writer
                            .write_all(
                                format!("* BYE Mock IMAP logging out\r\n{tag} OK LOGOUT completed\r\n").as_bytes(),
                            )
                            .await;
                        break;
                    } else {
                        let _ = writer.write_all(format!("{tag} OK completed\r\n").as_bytes()).await;
                    }
                    line.clear();
                }
            });
        }
    });

    addr
}

#[laravel::test]
async fn chatops_fail_closed_webhooks_linking_unfurl_acl_and_outbound_notifications(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "ChatOps Org", Some("chat-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    let (sink_addr, sink_captured) = spawn_mock_http_sink().await;
    let sink_url = format!("http://127.0.0.1:{}/webhook", sink_addr.port());

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "CHT", "name": "Chat Project", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("CHT"))
        .await?
        .unwrap();

    // 1. Create Slack, Teams, Mattermost, Discord connections
    let slack_dto: Value = app
        .post("/admin/chat-connections")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Acme Slack",
            "platform": "slack",
            "webhook_url": sink_url,
            "signing_secret": "slack-signing-secret-xyz",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let slack_id = slack_dto["id"].as_u64().unwrap();

    let teams_dto: Value = app
        .post("/admin/chat-connections")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Acme Teams",
            "platform": "teams",
            "webhook_url": sink_url,
            "signing_secret": "teams-hmac-secret",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let teams_id = teams_dto["id"].as_u64().unwrap();

    let mm_dto: Value = app
        .post("/admin/chat-connections")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Acme Mattermost",
            "platform": "mattermost",
            "webhook_url": sink_url,
            "signing_secret": "mm-hook-token-123",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let mm_id = mm_dto["id"].as_u64().unwrap();

    let discord_dto: Value = app
        .post("/admin/chat-connections")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Acme Discord",
            "platform": "discord",
            "public_key_hex": "01".repeat(32),
        }))
        .await
        .assert_status(201)
        .json();
    let discord_id = discord_dto["id"].as_u64().unwrap();

    // 2. Fail-closed verification BEFORE Slack url_verification or Discord PING
    app.post(format!("/webhooks/chat/slack/{slack_id}/events"))
        .json(json!({ "type": "url_verification", "challenge": "abc-challenge" }))
        .await
        .assert_status(401);

    app.post(format!("/webhooks/chat/discord/{discord_id}/interactions"))
        .header("x-signature-ed25519", "00".repeat(64))
        .header("x-signature-timestamp", "1700000000")
        .json(json!({ "type": 1 }))
        .await
        .assert_status(401);

    app.post(format!("/webhooks/chat/teams/{teams_id}/commands"))
        .header("authorization", "HMAC invalid==")
        .json(json!({ "text": "help" }))
        .await
        .assert_status(401);

    app.post(format!("/webhooks/chat/mattermost/{mm_id}/commands"))
        .header("x-mattermost-token", "wrong-mm-token")
        .json(json!({ "text": "help" }))
        .await
        .assert_status(401);

    // Valid Teams HMAC check succeeds
    let teams_body = serde_json::to_vec(&json!({
        "text": "help",
        "from": { "id": "teams-u1", "name": "Teams User" },
        "channelId": "teams-ch1"
    }))
    .unwrap();
    let teams_sig = sign_teams_b64("teams-hmac-secret", &teams_body);
    app.post(format!("/webhooks/chat/teams/{teams_id}/commands"))
        .header("content-type", "application/json")
        .header("authorization", &teams_sig)
        .body(teams_body)
        .await
        .assert_status(200);

    // Valid Mattermost token check succeeds
    app.post(format!("/webhooks/chat/mattermost/{mm_id}/commands"))
        .header("x-mattermost-token", "mm-hook-token-123")
        .json(json!({ "text": "help", "user_id": "mm-u1", "team_id": "mm-t1" }))
        .await
        .assert_status(200);

    // 3. Valid Slack url_verification + `/jira link` + signed profile verification + `/jira create`
    let now_secs = laravel::time::Timestamp::now().as_second();
    let challenge_bytes = serde_json::to_vec(&json!({
        "type": "url_verification",
        "challenge": "valid-challenge-ok"
    }))
    .unwrap();
    let challenge_sig = sign_slack("slack-signing-secret-xyz", now_secs, &challenge_bytes);
    let ch_resp: Value = app
        .post(format!("/webhooks/chat/slack/{slack_id}/events"))
        .header("content-type", "application/json")
        .header("x-slack-request-timestamp", now_secs.to_string())
        .header("x-slack-signature", &challenge_sig)
        .body(challenge_bytes)
        .await
        .assert_status(200)
        .json();
    assert_eq!(ch_resp["challenge"], "valid-challenge-ok");

    // Stale Slack timestamp (> 5 min) fails closed!
    let stale_ts = now_secs - 600;
    let stale_body = b"team_id=T1&user_id=U_OWNER&text=help";
    let stale_sig = sign_slack("slack-signing-secret-xyz", stale_ts, stale_body);
    app.post(format!("/webhooks/chat/slack/{slack_id}/commands"))
        .header("content-type", "application/x-www-form-urlencoded")
        .header("x-slack-request-timestamp", stale_ts.to_string())
        .header("x-slack-signature", &stale_sig)
        .body(stale_body.to_vec())
        .await
        .assert_status(401);

    // `/jira link` issues signed verification token for owner
    let link_cmd_body = b"team_id=T1&user_id=U_OWNER&command=%2Fjira&text=link".to_vec();
    let link_cmd_sig = sign_slack("slack-signing-secret-xyz", now_secs, &link_cmd_body);
    let link_cmd_resp: Value = app
        .post(format!("/webhooks/chat/slack/{slack_id}/commands"))
        .header("content-type", "application/x-www-form-urlencoded")
        .header("x-slack-request-timestamp", now_secs.to_string())
        .header("x-slack-signature", &link_cmd_sig)
        .body(link_cmd_body)
        .await
        .assert_status(200)
        .json();
    let resp_text = link_cmd_resp["text"].as_str().unwrap();
    let tok_start = resp_text.find("?token=").unwrap() + 7;
    let signed_token = resp_text[tok_start..].split_whitespace().next().unwrap().to_owned();

    // Owner confirms signed token on `/profile/chat-link`
    let linked_dto: Value = app
        .post("/profile/chat-link")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "token": signed_token }))
        .await
        .assert_status(200)
        .json();
    assert_eq!(linked_dto["external_user_id"], "U_OWNER");

    // Owner executes `/jira create CHT Ship ChatOps`
    let create_cmd_body = b"team_id=T1&user_id=U_OWNER&command=%2Fjira&text=create+CHT+Ship+ChatOps".to_vec();
    let create_cmd_sig = sign_slack("slack-signing-secret-xyz", now_secs, &create_cmd_body);
    let create_cmd_resp: Value = app
        .post(format!("/webhooks/chat/slack/{slack_id}/commands"))
        .header("content-type", "application/x-www-form-urlencoded")
        .header("x-slack-request-timestamp", now_secs.to_string())
        .header("x-slack-signature", &create_cmd_sig)
        .body(create_cmd_body)
        .await
        .assert_status(200)
        .json();
    assert!(create_cmd_resp["text"].as_str().unwrap().contains("CHT-1"));

    // 4. Restricted Issue Unfurl ACL Check:
    // Create a restricted issue viewable ONLY by `owner`, NOT `member`!
    let scheme = create!(IssueSecurityScheme {
        organization_id: org.id,
        name: "Secret Ops",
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
    let mut proj_mut = project.clone();
    update!(proj_mut {
        issue_security_scheme_id: Some(scheme.id),
    })
    .await?;
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let secret_issue = create_issue(CreateIssueParams {
        project: proj_mut.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "TOP SECRET INCIDENT".to_owned(),
        description_json: None,
        assignee_id: Some(owner.id),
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
    let mut sec_mut = secret_issue.clone();
    update!(sec_mut {
        security_level_id: Some(level.id),
    })
    .await?;

    // Link `member` as U_MEMBER
    create!(ChatUserLink {
        organization_id: org.id,
        chat_connection_id: slack_id,
        provider: "slack",
        external_workspace_id: "T1",
        external_user_id: "U_MEMBER",
        user_id: member.id,
        verified_at: laravel::now(),
    })
    .await?;

    // Member posts link_shared for secret issue -> unfurls MUST be empty!
    let member_unfurl_body = serde_json::to_vec(&json!({
        "team_id": "T1",
        "event": {
            "type": "link_shared",
            "user": "U_MEMBER",
            "text": format!("Check http://localhost/browse/{}", secret_issue.key),
            "links": [{ "url": format!("http://localhost/browse/{}", secret_issue.key) }]
        }
    }))
    .unwrap();
    let member_unfurl_sig = sign_slack("slack-signing-secret-xyz", now_secs, &member_unfurl_body);
    let member_unfurl_resp: Value = app
        .post(format!("/webhooks/chat/slack/{slack_id}/events"))
        .header("content-type", "application/json")
        .header("x-slack-request-timestamp", now_secs.to_string())
        .header("x-slack-signature", &member_unfurl_sig)
        .body(member_unfurl_body)
        .await
        .assert_status(200)
        .json();
    assert!(member_unfurl_resp["unfurls"].as_object().unwrap().is_empty());

    // Owner posts link_shared for secret issue -> unfurled!
    let owner_unfurl_body = serde_json::to_vec(&json!({
        "team_id": "T1",
        "event": {
            "type": "link_shared",
            "user": "U_OWNER",
            "text": format!("Check http://localhost/browse/{}", secret_issue.key),
            "links": [{ "url": format!("http://localhost/browse/{}", secret_issue.key) }]
        }
    }))
    .unwrap();
    let owner_unfurl_sig = sign_slack("slack-signing-secret-xyz", now_secs, &owner_unfurl_body);
    let owner_unfurl_resp: Value = app
        .post(format!("/webhooks/chat/slack/{slack_id}/events"))
        .header("content-type", "application/json")
        .header("x-slack-request-timestamp", now_secs.to_string())
        .header("x-slack-signature", &owner_unfurl_sig)
        .body(owner_unfurl_body)
        .await
        .assert_status(200)
        .json();
    assert!(!owner_unfurl_resp["unfurls"].as_object().unwrap().is_empty());

    // 5. Link project channel & send test message
    app.post(format!("/projects/{}/chat-channels", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "chat_connection_id": slack_id,
            "channel_id": "#eng-alerts",
            "channel_name": "eng-alerts",
            "notify_events": ["issue_created"],
        }))
        .await
        .assert_status(201);

    let test_msg_resp: Value = app
        .post(format!("/admin/chat-connections/{slack_id}/test-message"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "channel": "#eng-alerts", "message": "Hello ChatOps!" }))
        .await
        .assert_status(200)
        .json();
    assert_eq!(test_msg_resp["ok"], true);
    assert!(!sink_captured.lock().unwrap().is_empty());

    Ok(())
}

#[laravel::test]
async fn email_ingest_webhook_threading_advisory_lock_poll_job_and_scheduler(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let mut sender = User::factory().create().await?;
    update!(sender {
        email: "customer@acme.test"
    })
    .await?;
    let org = create_organization_with_defaults(&owner, "Mail Org", Some("mail-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: sender.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "SUP", "name": "Support Desk", "template": "kanban" }))
        .await
        .assert_redirect();
    let mut project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("SUP"))
        .await?
        .unwrap();

    // Ensure project has a notification scheme so outbound IssueNotificationMail registers Message-ID
    let notif_scheme = create!(NotificationScheme {
        organization_id: org.id,
        name: "Mail Thread Scheme",
        description: None,
    })
    .await?;
    create!(NotificationSchemeRule {
        notification_scheme_id: notif_scheme.id,
        event_type: NotificationEventType::IssueCommented,
        recipient_type: NotificationRecipientType::Reporter,
        recipient_id: None,
        channel: app::models::NotificationChannel::Email,
    })
    .await?;
    update!(project {
        notification_scheme_id: Some(notif_scheme.id),
    })
    .await?;

    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Login timeout on VPN".to_owned(),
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

    // 1. Spawn local mock plain IMAP server + create MailIngestConfig
    let raw_eml = concat!(
        "From: Customer <customer@acme.test>\r\n",
        "To: support@compasify.local\r\n",
        "Subject: IMAP Imported Ticket\r\n",
        "Message-ID: <imap-msg-001@acme.test>\r\n",
        "Content-Type: text/plain; charset=utf-8\r\n",
        "\r\n",
        "Created directly via IMAP polling.\r\n"
    )
    .as_bytes()
    .to_vec();
    let imap_addr = spawn_mock_plain_imap(raw_eml).await;

    let mail_dto: Value = app
        .post("/admin/mail-ingest")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Support IMAP + Webhook",
            "project_id": project.id,
            "ingest_address": "support@compasify.local",
            "mode": "both",
            "imap_host": "127.0.0.1",
            "imap_port": imap_addr.port() as i32,
            "imap_tls_mode": "plain",
            "imap_username": "support@compasify.local",
            "imap_password": "imap-password-secret",
            "imap_mailbox": "INBOX",
            "ssrf_allowlist": ["127.0.0.1/32"],
            "webhook_secret": "mail-webhook-secret",
            "poll_cron": "*/5 * * * *",
        }))
        .await
        .assert_status(201)
        .json();
    let cfg_id = mail_dto["id"].as_u64().unwrap();
    let webhook_token = mail_dto["webhook_token"].as_str().unwrap().to_owned();

    let mail = laravel::mail::fake();
    let cmt = create!(Comment {
        issue_id: issue.id,
        author_id: sender.id,
        body_json: tiptap::plain_text_to_doc("Investigating now."),
        body_text: "Investigating now.".to_owned(),
    })
    .await?;
    IssueCommented {
        issue_id: issue.id,
        comment_id: cmt.id,
        organization_id: org.id,
        project_id: project.id,
        actor_id: sender.id,
        issue_key: issue.key.clone(),
        excerpt: "Investigating now.".to_owned(),
        mentioned_user_ids: vec![],
        mentioned_team_ids: vec![],
        automation_depth: 0,
    }
    .dispatch()
    .await?;
    mail.assert_sent_where::<IssueNotificationMail>(|sent| {
        sent.has_to(&owner.email)
            && sent
                .reply_to()
                .iter()
                .any(|address| address.email() == "support@compasify.local")
            && sent.subject().contains(&format!("[{}]", issue.key))
    });
    let outbound_thread = EmailMessageThread::first_where(EmailMessageThread::issue_id.eq(issue.id))
        .await?
        .expect("outbound Message-ID registered in email_message_threads");

    // 2. Test IMAP connection & poll via HTTP endpoint
    let imap_test: Value = app
        .post(format!("/admin/mail-ingest/{cfg_id}/test-connection"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({}))
        .await
        .assert_status(200)
        .json();
    assert_eq!(imap_test["reachable"], true);
    assert_eq!(imap_test["authenticated"], true);
    assert_eq!(imap_test["unseen_count"], 1);

    let poll_resp: Value = app
        .post(format!("/admin/mail-ingest/{cfg_id}/poll"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({ "max_messages": 10 }))
        .await
        .assert_status(200)
        .json();
    assert_eq!(poll_resp["ok"], true);
    assert_eq!(poll_resp["created_issues"], 1);

    // 3. Fail-closed webhook + In-Reply-To comment threading with attachment + quote stripping
    app.post(format!("/webhooks/mail/{webhook_token}"))
        .json(json!({ "from": "customer@acme.test", "subject": "Unauthenticated" }))
        .await
        .assert_status(401);

    let _local = storage::fake("local")?;
    let s3_disk = storage::fake("s3")?;
    let mut settings = SystemSetting::current().await?;
    update!(settings { storage_driver: "s3" }).await?;
    let reply_body = serde_json::to_vec(&json!({
        "message_id": "<reply-001@acme.test>",
        "in_reply_to": format!("<{}>", outbound_thread.message_id),
        "from": "customer@acme.test",
        "to": ["support@compasify.local"],
        "subject": "Re: [Compasify] SUP-1",
        "text_body": "Here are the logs.\n\nOn Tue, Support wrote:\n> Investigating now.\n--\nSent from mobile",
        "attachments": [
            {
                "filename": "vpn.log",
                "content_type": "text/plain",
                "content_base64": STANDARD.encode(b"TLS handshake ok")
            }
        ]
    }))
    .unwrap();
    let reply_sig = sign_hmac_hex("mail-webhook-secret", &reply_body);
    let reply_resp: Value = app
        .post(format!("/webhooks/mail/{webhook_token}"))
        .header("content-type", "application/json")
        .header("x-hub-signature-256", &reply_sig)
        .body(reply_body)
        .await
        .assert_status(200)
        .json();
    assert_eq!(reply_resp["action"], "created_comment");

    let comment_id = reply_resp["comment_id"].as_u64().unwrap();
    let reply_cmt = Comment::find_or_fail(comment_id).await?;
    assert_eq!(reply_cmt.issue_id, issue.id);
    assert!(reply_cmt.body_text.contains("Here are the logs."));
    assert!(!reply_cmt.body_text.contains("Investigating now."));
    let mail_files = Attachment::query()
        .filter(Attachment::issue_id.eq(issue.id))
        .get()
        .await?;
    assert_eq!(mail_files.len(), 1);
    assert_eq!(mail_files[0].storage_disk, "s3");
    s3_disk.assert_exists(&mail_files[0].storage_path).await;

    // 4. 3 concurrent duplicate inbound emails with identical Message-ID -> strictly 1 created!
    let dup_body = serde_json::to_vec(&json!({
        "message_id": "<concurrent-dup-99@acme.test>",
        "from": "customer@acme.test",
        "to": ["support@compasify.local"],
        "subject": "Concurrent Duplicate Test",
        "text_body": "Should create strictly one issue"
    }))
    .unwrap();
    let dup_sig = sign_hmac_hex("mail-webhook-secret", &dup_body);

    let (d1, d2, d3) = tokio::join!(
        app.post(format!("/webhooks/mail/{webhook_token}"))
            .header("content-type", "application/json")
            .header("x-hub-signature-256", &dup_sig)
            .body(dup_body.clone()),
        app.post(format!("/webhooks/mail/{webhook_token}"))
            .header("content-type", "application/json")
            .header("x-hub-signature-256", &dup_sig)
            .body(dup_body.clone()),
        app.post(format!("/webhooks/mail/{webhook_token}"))
            .header("content-type", "application/json")
            .header("x-hub-signature-256", &dup_sig)
            .body(dup_body),
    );
    d1.assert_status(200);
    d2.assert_status(200);
    d3.assert_status(200);

    let dup_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::summary.eq("Concurrent Duplicate Test"))
        .count()
        .await?;
    assert_eq!(dup_issues, 1);

    // 5. Scheduler & Job execution
    let mut cfg_model = MailIngestConfig::find_or_fail(cfg_id).await?;
    update!(cfg_model { last_polled_at: None }).await?;
    dispatch_due_mail_polls().await?;
    PollMailIngestJob {
        mail_ingest_config_id: cfg_id,
        max_messages: 10,
    }
    .handle()
    .await?;

    Ok(())
}

#[laravel::test]
async fn automation_chat_confluence_smart_links_and_tiptap_fts(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&owner, "Auto M7 Org", Some("autom7-org")).await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "AUT", "name": "Automation M7", "template": "scrum" }))
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("AUT"))
        .await?
        .unwrap();

    let (sink_addr, sink_captured) = spawn_mock_http_sink().await;
    let base_url = format!("http://127.0.0.1:{}", sink_addr.port());

    // 1. Smart Link SSRF rejection + OpenGraph metadata resolution
    app.get("/smart-links/resolve?url=file:///etc/passwd")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(422);
    app.get("/smart-links/resolve?url=http://127.0.0.1/internal")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(422);
    app.get("/smart-links/resolve?url=http://169.254.169.254/latest/meta-data")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(422);

    // Register an active ConfluenceInstance with allowlist ["127.0.0.1/32"] so local mock smart-page resolves
    let conf_dto: Value = app
        .post("/admin/confluence-instances")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Local Docs",
            "base_url": base_url,
            "token": "conf-tok",
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let conf_id = conf_dto["id"].as_u64().unwrap();

    let chat_dto: Value = app
        .post("/admin/chat-connections")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Local Slack",
            "platform": "slack",
            "webhook_url": format!("{base_url}/chat-hook"),
            "ssrf_allowlist": ["127.0.0.1/32"],
        }))
        .await
        .assert_status(201)
        .json();
    let chat_id = chat_dto["id"].as_u64().unwrap();

    let smart_meta: Value = app
        .get(format!("/smart-links/resolve?url={base_url}/smart-page"))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_status(200)
        .json();
    assert_eq!(smart_meta["title"], "Architecture RFC #42");
    assert_eq!(smart_meta["site_name"], "Internal Docs");

    // 2. TipTap `smartLink` extraction for FTS
    let doc = json!({
        "type": "doc",
        "content": [
            {
                "type": "paragraph",
                "content": [
                    { "type": "text", "text": "See specification:" },
                    {
                        "type": "smartLink",
                        "attrs": {
                            "url": "https://confluence.example.com/pages/42",
                            "title": "Architecture RFC #42",
                            "site_name": "Internal Docs"
                        }
                    }
                ]
            }
        ]
    });
    let extracted = tiptap::extract_text(&doc);
    assert!(extracted.contains("Architecture RFC #42"));
    assert!(extracted.contains("Internal Docs"));
    assert!(extracted.contains("https://confluence.example.com/pages/42"));

    // 3. Automation rule URL validation blocks unsafe action URLs
    app.post(format!("/projects/{}/automation", project.id))
        .acting_as(&owner)
        .header("Accept", "application/json")
        .json(json!({
            "name": "Blocked Chat Rule",
            "trigger_type": "issue_created",
            "rule_tree": {
                "trigger": { "type": "issue_created" },
                "conditions": [],
                "actions": [
                    { "type": "send_chat_message", "url": "http://169.254.169.254/latest/meta-data", "text": "boom" }
                ]
            }
        }))
        .await
        .assert_status(422);

    // 4. Execute automation rule with `send_chat_message` + `create_confluence_page`
    let task_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter: owner.clone(),
        issue_type_id: task_type.id,
        status_id: None,
        priority_id: None,
        summary: "Automate Runbook".to_owned(),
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

    let rule = create!(AutomationRule {
        organization_id: org.id,
        project_id: Some(project.id),
        name: "Notify & Document",
        trigger_type: "issue_created",
        is_enabled: true,
        actor_user_id: owner.id,
        rule_tree: json!({
            "trigger": { "type": "issue_created" },
            "conditions": [],
            "actions": [
                {
                    "type": "send_chat_message",
                    "params": {
                        "chat_connection_id": chat_id,
                        "channel": "#ops",
                        "title": "New Issue {{issue.key}}",
                        "text": "Summary: {{issue.summary}}"
                    }
                },
                {
                    "type": "create_confluence_page",
                    "params": {
                        "confluence_instance_id": conf_id,
                        "space_key": "ENG",
                        "title": "Runbook {{issue.key}}",
                        "content_markdown": "# {{issue.summary}}"
                    }
                }
            ]
        }),
    })
    .await?;

    dispatch_single_automation_rule(&rule, Some(issue.id), "issue_created", json!({}), 0).await?;

    let run = AutomationRuleRun::first_where(AutomationRuleRun::automation_rule_id.eq(rule.id))
        .await?
        .unwrap();
    assert_eq!(run.status, AutomationRunStatus::Success);
    assert!(sink_captured.lock().unwrap().iter().any(|(_, p, _)| p == "/chat-hook"));
    assert!(
        sink_captured
            .lock()
            .unwrap()
            .iter()
            .any(|(_, p, _)| p == "/rest/api/content")
    );
    for event in ["automation.send_chat_message", "automation.create_confluence_page"] {
        let delivery = IntegrationDeliveryLog::first_where(
            IntegrationDeliveryLog::organization_id.eq(org.id) & IntegrationDeliveryLog::event_name.eq(event),
        )
        .await?
        .unwrap();
        assert!(delivery.target_url.is_none());
        assert_eq!(delivery.payload_excerpt, json!({}));
        assert!(delivery.error_message.is_none());
    }

    Ok(())
}
