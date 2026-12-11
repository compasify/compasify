use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use integration_mail_ingest::{
    ImapClient, ImapConfig, MailIngestPlugin, MailTlsMode, SmartLinkKind, classify_smart_link, resolve_smart_link,
};
use integration_sdk::{
    IntegrationPlugin, MailIngestProvider, PluginCategory, PluginContext, PluginHealthState, SdkError, SecretMap,
    SelfHostedTlsConfig, SsrfPolicy,
};
use rustls::ServerConfig;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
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

fn build_test_tls_acceptor() -> TlsAcceptor {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(TEST_LEAF_CERT_PEM.as_bytes())
        .map(|r| r.expect("valid leaf cert"))
        .collect();
    let key = PrivateKeyDer::from_pem_slice(TEST_LEAF_KEY_PEM.as_bytes()).expect("valid leaf key");
    let server_config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .expect("server TLS config");
    TlsAcceptor::from(Arc::new(server_config))
}

#[derive(Clone)]
struct MockImapMessage {
    uid: u32,
    raw_rfc5322: Vec<u8>,
    seen: bool,
}

#[derive(Default)]
struct MockImapState {
    messages: Vec<MockImapMessage>,
    commands_log: Vec<String>,
}

async fn spawn_mock_imap_server(
    mode: MailTlsMode,
    state: Arc<Mutex<MockImapState>>,
) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let acceptor = build_test_tls_acceptor();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock IMAP");
    let addr = listener.local_addr().unwrap();

    let handle = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            let state = Arc::clone(&state);
            tokio::spawn(async move {
                match mode {
                    MailTlsMode::ImplicitTls => {
                        let Ok(tls_stream) = acceptor.accept(stream).await else {
                            return;
                        };
                        drive_mock_imap_session(tls_stream, None, state).await;
                    }
                    MailTlsMode::StartTls => {
                        drive_mock_imap_session(stream, Some(acceptor), state).await;
                    }
                    MailTlsMode::Plain => {
                        drive_mock_imap_session(stream, None, state).await;
                    }
                }
            });
        }
    });

    (addr, handle)
}

async fn drive_mock_imap_session<S>(stream: S, starttls_acceptor: Option<TlsAcceptor>, state: Arc<Mutex<MockImapState>>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut reader = BufReader::new(stream);
    if reader
        .get_mut()
        .write_all(b"* OK [CAPABILITY IMAP4rev1 STARTTLS] Mock IMAP ready\r\n")
        .await
        .is_err()
    {
        return;
    }

    let mut authed = false;
    let mut selected = false;
    let mut line = String::new();

    loop {
        line.clear();
        let Ok(n) = reader.read_line(&mut line).await else {
            break;
        };
        if n == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let Some((tag, rest)) = trimmed.split_once(' ') else {
            continue;
        };
        let cmd_upper = rest.trim().to_ascii_uppercase();
        state.lock().unwrap().commands_log.push(rest.trim().to_owned());

        if cmd_upper == "STARTTLS" {
            if let Some(acceptor) = starttls_acceptor {
                let _ = reader
                    .get_mut()
                    .write_all(format!("{tag} OK Begin TLS negotiation\r\n").as_bytes())
                    .await;
                let _ = reader.get_mut().flush().await;
                let inner_tcp = reader.into_inner();
                let Ok(tls_stream) = acceptor.accept(inner_tcp).await else {
                    return;
                };
                // Continue on upgraded TLS stream (already greeted)
                drive_mock_imap_authed_loop(tls_stream, state).await;
                return;
            } else {
                let _ = reader
                    .get_mut()
                    .write_all(format!("{tag} BAD STARTTLS unsupported\r\n").as_bytes())
                    .await;
                continue;
            }
        }

        if handle_imap_command(reader.get_mut(), tag, rest.trim(), &mut authed, &mut selected, &state).await {
            break;
        }
    }
}

async fn drive_mock_imap_authed_loop<S>(stream: S, state: Arc<Mutex<MockImapState>>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let mut reader = BufReader::new(stream);
    let mut authed = false;
    let mut selected = false;
    let mut line = String::new();

    loop {
        line.clear();
        let Ok(n) = reader.read_line(&mut line).await else {
            break;
        };
        if n == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let Some((tag, rest)) = trimmed.split_once(' ') else {
            continue;
        };
        state.lock().unwrap().commands_log.push(rest.trim().to_owned());
        if handle_imap_command(reader.get_mut(), tag, rest.trim(), &mut authed, &mut selected, &state).await {
            break;
        }
    }
}

async fn handle_imap_command<W: AsyncWrite + Unpin>(
    writer: &mut W,
    tag: &str,
    cmd: &str,
    authed: &mut bool,
    selected: &mut bool,
    state: &Arc<Mutex<MockImapState>>,
) -> bool {
    let upper = cmd.to_ascii_uppercase();
    if upper.starts_with("LOGIN ") {
        if cmd.contains("\"bot@example.com\"") && cmd.contains("\"s3cr3t!\"") {
            *authed = true;
            let _ = writer
                .write_all(format!("{tag} OK LOGIN completed\r\n").as_bytes())
                .await;
        } else {
            let _ = writer
                .write_all(format!("{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n").as_bytes())
                .await;
        }
        return false;
    }

    if upper.starts_with("SELECT ") {
        if !*authed {
            let _ = writer
                .write_all(format!("{tag} NO not authenticated\r\n").as_bytes())
                .await;
            return false;
        }
        *selected = true;
        let (total, unseen) = {
            let guard = state.lock().unwrap();
            (guard.messages.len(), guard.messages.iter().filter(|m| !m.seen).count())
        };
        let _ = writer
            .write_all(
                format!("* {total} EXISTS\r\n* OK [UNSEEN {unseen}]\r\n{tag} OK [READ-WRITE] SELECT completed\r\n")
                    .as_bytes(),
            )
            .await;
        return false;
    }

    if upper == "UID SEARCH UNSEEN" {
        if !*selected {
            let _ = writer
                .write_all(format!("{tag} NO no mailbox selected\r\n").as_bytes())
                .await;
            return false;
        }
        let uids: Vec<String> = {
            let guard = state.lock().unwrap();
            guard
                .messages
                .iter()
                .filter(|m| !m.seen)
                .map(|m| m.uid.to_string())
                .collect()
        };
        let search_line = if uids.is_empty() {
            "* SEARCH\r\n".to_owned()
        } else {
            format!("* SEARCH {}\r\n", uids.join(" "))
        };
        let _ = writer.write_all(search_line.as_bytes()).await;
        let _ = writer
            .write_all(format!("{tag} OK UID SEARCH completed\r\n").as_bytes())
            .await;
        return false;
    }

    if upper.starts_with("UID FETCH ") {
        let uid_str = cmd["UID FETCH ".len()..].split_whitespace().next().unwrap_or("0");
        let uid = uid_str.parse::<u32>().unwrap_or(0);
        let msg_bytes = {
            let guard = state.lock().unwrap();
            guard
                .messages
                .iter()
                .find(|m| m.uid == uid)
                .map(|m| m.raw_rfc5322.clone())
        };
        if let Some(raw) = msg_bytes {
            let hdr = format!("* 1 FETCH (UID {uid} BODY[] {{{}}}\r\n", raw.len());
            let _ = writer.write_all(hdr.as_bytes()).await;
            let _ = writer.write_all(&raw).await;
            let _ = writer
                .write_all(format!(")\r\n{tag} OK UID FETCH completed\r\n").as_bytes())
                .await;
        } else {
            let _ = writer.write_all(format!("{tag} NO UID not found\r\n").as_bytes()).await;
        }
        return false;
    }

    if upper.starts_with("UID STORE ") {
        let uid_str = cmd["UID STORE ".len()..].split_whitespace().next().unwrap_or("0");
        let uid = uid_str.parse::<u32>().unwrap_or(0);
        {
            let mut guard = state.lock().unwrap();
            if let Some(msg) = guard.messages.iter_mut().find(|m| m.uid == uid) {
                msg.seen = true;
            }
        }
        let _ = writer
            .write_all(format!("* 1 FETCH (UID {uid} FLAGS (\\Seen))\r\n{tag} OK UID STORE completed\r\n").as_bytes())
            .await;
        return false;
    }

    if upper == "LOGOUT" {
        let _ = writer
            .write_all(format!("* BYE Mock IMAP logging out\r\n{tag} OK LOGOUT completed\r\n").as_bytes())
            .await;
        return true;
    }

    let _ = writer
        .write_all(format!("{tag} BAD Unknown command\r\n").as_bytes())
        .await;
    false
}

fn sample_multipart_eml(msg_id: &str, subject: &str, body_text: &str, attachment_text: &str) -> Vec<u8> {
    let att_b64 = STANDARD.encode(attachment_text.as_bytes());
    format!(
        concat!(
            "Message-ID: <{msg_id}>\r\n",
            "In-Reply-To: <parent-issue-77@compasify.local>\r\n",
            "From: \"Alice Tester\" <alice@acme.com>\r\n",
            "To: ingest@compasify.local\r\n",
            "Subject: {subject}\r\n",
            "Date: Thu, 10 Dec 2026 21:18:11 +0000\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/mixed; boundary=\"MOCK_PART\"\r\n",
            "\r\n",
            "--MOCK_PART\r\n",
            "Content-Type: text/plain; charset=utf-8\r\n",
            "\r\n",
            "{body_text}\r\n",
            "\r\n",
            "-- \r\n",
            "Alice Signature\r\n",
            "--MOCK_PART\r\n",
            "Content-Type: text/plain; name=\"diag.log\"\r\n",
            "Content-Disposition: attachment; filename=\"diag.log\"\r\n",
            "Content-Transfer-Encoding: base64\r\n",
            "\r\n",
            "{att_b64}\r\n",
            "--MOCK_PART--\r\n"
        ),
        msg_id = msg_id,
        subject = subject,
        body_text = body_text,
        att_b64 = att_b64
    )
    .into_bytes()
}

#[tokio::test]
async fn imap_client_enforces_ssrf_and_custom_ca_tls_across_implicit_starttls_and_plain() {
    let state = Arc::new(Mutex::new(MockImapState {
        messages: vec![
            MockImapMessage {
                uid: 101,
                raw_rfc5322: sample_multipart_eml(
                    "imap-101@acme.com",
                    "Re: [PROJ-77] Payment webhook 502",
                    "Retried and still failing.\r\n\r\nNote: tagged A999 OK inside body!",
                    "error=502 upstream",
                ),
                seen: false,
            },
            MockImapMessage {
                uid: 102,
                raw_rfc5322: sample_multipart_eml("imap-102@acme.com", "Already seen", "Old", "old"),
                seen: true,
            },
        ],
        commands_log: Vec::new(),
    }));

    let (addr, server_handle) = spawn_mock_imap_server(MailTlsMode::ImplicitTls, Arc::clone(&state)).await;

    let cfg = ImapConfig {
        host: "127.0.0.1".to_owned(),
        port: addr.port(),
        tls_mode: MailTlsMode::ImplicitTls,
        username: "bot@example.com".to_owned(),
        password: "s3cr3t!".to_owned(),
        mailbox: "INBOX".to_owned(),
        mark_seen: true,
    };

    // Debug output MUST redact password.
    let debug_str = format!("{cfg:?}");
    assert!(!debug_str.contains("s3cr3t!"));
    assert!(debug_str.contains("[REDACTED]"));

    // 1. Strict SSRF policy blocks loopback/private/metadata before dialing.
    let client = ImapClient::new();
    let strict_err = client
        .fetch_unseen(&cfg, &SsrfPolicy::strict(), &SelfHostedTlsConfig::default(), 10)
        .await
        .expect_err("strict SSRF policy must block 127.0.0.1");
    assert!(matches!(strict_err, SdkError::SsrfBlocked(_, _)));

    // Cloud metadata is ALWAYS blocked even with wildcard allowlist.
    let mut meta_cfg = cfg.clone();
    meta_cfg.host = "169.254.169.254".to_owned();
    let meta_err = client
        .fetch_unseen(
            &meta_cfg,
            &SsrfPolicy::new(vec!["169.254.0.0/16".to_owned(), "*".to_owned()]),
            &SelfHostedTlsConfig::default(),
            10,
        )
        .await
        .expect_err("metadata IP must always be blocked");
    assert!(matches!(meta_err, SdkError::SsrfBlocked(_, _)));

    let allow_local = SsrfPolicy::new(vec!["127.0.0.1".to_owned(), "localhost".to_owned()]);

    // 2. Strict TLS rejects untrusted self-signed CA.
    let tls_err = client
        .fetch_unseen(&cfg, &allow_local, &SelfHostedTlsConfig::default(), 10)
        .await
        .expect_err("untrusted CA must be rejected");
    assert!(matches!(tls_err, SdkError::TlsError(_)));

    // 3. Custom Root CA PEM succeeds, fetches UNSEEN UID 101 via BODY.PEEK[] WITHOUT marking \Seen prematurely.
    let ca_tls = SelfHostedTlsConfig {
        custom_ca_pem: Some(TEST_CA_PEM.to_owned()),
        allow_insecure_tls: false,
        timeout_secs: 10,
    };
    let fetched = client
        .fetch_unseen(&cfg, &allow_local, &ca_tls, 10)
        .await
        .expect("custom CA PEM should connect and fetch");
    assert_eq!(fetched.len(), 1);
    assert_eq!(fetched[0].uid, Some(101));
    assert_eq!(fetched[0].message_id, "imap-101@acme.com");
    assert_eq!(
        fetched[0].in_reply_to.as_deref(),
        Some("parent-issue-77@compasify.local")
    );
    assert_eq!(fetched[0].issue_key_hint.as_deref(), Some("PROJ-77"));
    assert_eq!(
        fetched[0].stripped_text_body,
        "Retried and still failing.\n\nNote: tagged A999 OK inside body!"
    );
    assert_eq!(fetched[0].attachments.len(), 1);
    assert_eq!(fetched[0].attachments[0].filename, "diag.log");
    assert_eq!(fetched[0].attachments[0].bytes, b"error=502 upstream");

    {
        let guard = state.lock().unwrap();
        assert!(
            !guard.messages[0].seen,
            "fetch_unseen must NOT mark UID 101 \\Seen before caller commits DB changes"
        );
        assert!(guard.commands_log.iter().any(|c| c == "UID SEARCH UNSEEN"));
        assert!(guard.commands_log.iter().any(|c| c == "UID FETCH 101 BODY.PEEK[]"));
        assert!(
            !guard.commands_log.iter().any(|c| c.starts_with("UID STORE ")),
            "fetch_unseen must not issue UID STORE"
        );
        assert!(guard.commands_log.iter().any(|c| c == "LOGOUT"));
    }

    // Empty slice is a no-op; non-empty mark_seen marks UID 101 \Seen post-commit.
    client
        .mark_seen(&cfg, &allow_local, &ca_tls, &[])
        .await
        .expect("mark_seen with empty uids should be a no-op");
    client
        .mark_seen(&cfg, &allow_local, &ca_tls, &[101, 101])
        .await
        .expect("mark_seen should mark UID 101 \\Seen");

    {
        let guard = state.lock().unwrap();
        assert!(guard.messages[0].seen, "UID 101 must be marked \\Seen after mark_seen");
        let store_count = guard
            .commands_log
            .iter()
            .filter(|c| *c == "UID STORE 101 +FLAGS (\\Seen)")
            .count();
        assert_eq!(store_count, 1, "duplicate UIDs should only send one UID STORE");
    }

    // 4. allow_insecure_tls succeeds without custom CA PEM.
    let insecure_tls = SelfHostedTlsConfig {
        custom_ca_pem: None,
        allow_insecure_tls: true,
        timeout_secs: 10,
    };
    let report = client
        .test_connection(&cfg, &allow_local, &insecure_tls)
        .await
        .expect("allow_insecure_tls test_connection");
    assert!(report.reachable);
    assert!(report.authenticated);
    assert!(report.tls_active);
    assert_eq!(report.exists_count, Some(2));

    // 5. Wrong password returns AuthFailed without leaking password.
    let mut bad_cfg = cfg.clone();
    bad_cfg.password = "wrong-pass-999".to_owned();
    let bad_report = client
        .test_connection(&bad_cfg, &allow_local, &ca_tls)
        .await
        .expect("test_connection reports auth failure cleanly");
    assert!(!bad_report.authenticated);
    assert!(!bad_report.message.contains("wrong-pass-999"));

    let bad_fetch = client
        .fetch_unseen(&bad_cfg, &allow_local, &ca_tls, 5)
        .await
        .expect_err("fetch_unseen with bad password must return AuthFailed");
    assert!(matches!(bad_fetch, SdkError::AuthFailed(_)));

    server_handle.abort();

    // 6. StartTls mode upgrades plain TCP to TLS using Custom CA PEM.
    let starttls_state = Arc::new(Mutex::new(MockImapState {
        messages: vec![MockImapMessage {
            uid: 201,
            raw_rfc5322: sample_multipart_eml("starttls-201@acme.com", "[SEC-9] StartTLS works", "Body ok", "att"),
            seen: false,
        }],
        commands_log: Vec::new(),
    }));
    let (st_addr, st_handle) = spawn_mock_imap_server(MailTlsMode::StartTls, Arc::clone(&starttls_state)).await;
    let st_cfg = ImapConfig {
        host: "localhost".to_owned(),
        port: st_addr.port(),
        tls_mode: MailTlsMode::StartTls,
        username: "bot@example.com".to_owned(),
        password: "s3cr3t!".to_owned(),
        mailbox: "INBOX".to_owned(),
        mark_seen: false,
    };
    let st_msgs = client
        .fetch_unseen(&st_cfg, &allow_local, &ca_tls, 5)
        .await
        .expect("StartTls fetch should succeed");
    assert_eq!(st_msgs.len(), 1);
    assert_eq!(st_msgs[0].issue_key_hint.as_deref(), Some("SEC-9"));
    assert!(!starttls_state.lock().unwrap().messages[0].seen);
    st_handle.abort();

    // 7. Plain mode works when explicitly configured.
    let plain_state = Arc::new(Mutex::new(MockImapState {
        messages: vec![MockImapMessage {
            uid: 301,
            raw_rfc5322: sample_multipart_eml("plain-301@acme.com", "Plain mode", "Plain body", "p"),
            seen: false,
        }],
        commands_log: Vec::new(),
    }));
    let (pl_addr, pl_handle) = spawn_mock_imap_server(MailTlsMode::Plain, Arc::clone(&plain_state)).await;
    let pl_cfg = ImapConfig {
        host: "127.0.0.1".to_owned(),
        port: pl_addr.port(),
        tls_mode: MailTlsMode::Plain,
        username: "bot@example.com".to_owned(),
        password: "s3cr3t!".to_owned(),
        mailbox: "INBOX".to_owned(),
        mark_seen: true,
    };
    let pl_msgs = client
        .fetch_unseen(&pl_cfg, &allow_local, &SelfHostedTlsConfig::default(), 5)
        .await
        .expect("Plain fetch should succeed");
    assert_eq!(pl_msgs.len(), 1);
    assert_eq!(pl_msgs[0].message_id, "plain-301@acme.com");
    pl_handle.abort();
}

#[tokio::test]
async fn mail_ingest_plugin_preserves_canonical_id_and_implements_provider_traits() {
    let plugin = MailIngestPlugin::new();
    let desc = plugin.descriptor();
    assert_eq!(desc.id, "email-ingest");
    assert_eq!(desc.category, PluginCategory::Email);

    // Webhook-only health check (no imap_host) reports Healthy.
    let webhook_ctx = PluginContext {
        organization_id: 1,
        project_id: Some(10),
        config: json!({ "ingest_address": "support@compasify.local" }),
        secrets: SecretMap::new(),
        ssrf_policy: SsrfPolicy::strict(),
        tls: SelfHostedTlsConfig::default(),
    };
    let hc = plugin.health_check(&webhook_ctx).await.expect("webhook health check");
    assert_eq!(hc.state, PluginHealthState::Healthy);

    // MailIngestProvider::parse_inbound_webhook
    let ingested = plugin
        .parse_inbound_webhook(
            &webhook_ctx,
            &[("Content-Type".to_owned(), "application/json".to_owned())],
            br#"{"message_id":"<wh-1@example.com>","from":"User <u@example.com>","subject":"[SUP-4] Help","text":"Cannot log in\n\n-- \nSig"}"#,
        )
        .await
        .expect("parse_inbound_webhook");
    assert_eq!(ingested.message_id, "wh-1@example.com");
    assert_eq!(ingested.from_email, "u@example.com");
    assert_eq!(ingested.text_body, "Cannot log in");

    // MailIngestProvider::poll_mailbox against mock TLS IMAP server
    let state = Arc::new(Mutex::new(MockImapState {
        messages: vec![MockImapMessage {
            uid: 11,
            raw_rfc5322: sample_multipart_eml("plug-11@acme.com", "[SUP-5] IMAP Poll", "Need help", "log"),
            seen: false,
        }],
        commands_log: Vec::new(),
    }));
    let (addr, server_handle) = spawn_mock_imap_server(MailTlsMode::ImplicitTls, state).await;

    let mut secrets = SecretMap::new();
    secrets.insert("imap_password", "s3cr3t!");
    let imap_ctx = PluginContext {
        organization_id: 1,
        project_id: Some(10),
        config: json!({
            "imap_host": "localhost",
            "imap_port": addr.port(),
            "imap_tls_mode": "implicit_tls",
            "imap_username": "bot@example.com",
            "imap_mailbox": "INBOX"
        }),
        secrets,
        ssrf_policy: SsrfPolicy::new(vec!["localhost".to_owned()]),
        tls: SelfHostedTlsConfig {
            custom_ca_pem: Some(TEST_CA_PEM.to_owned()),
            allow_insecure_tls: false,
            timeout_secs: 10,
        },
    };

    let hc_imap = plugin.health_check(&imap_ctx).await.expect("IMAP health check");
    assert_eq!(hc_imap.state, PluginHealthState::Healthy);

    let polled = plugin.poll_mailbox(&imap_ctx, 5).await.expect("poll_mailbox");
    assert_eq!(polled.len(), 1);
    assert_eq!(polled[0].message_id, "plug-11@acme.com");
    assert_eq!(polled[0].text_body, "Need help");

    server_handle.abort();
}

#[test]
fn smart_link_classifier_covers_all_seven_kinds() {
    assert_eq!(
        classify_smart_link("https://confluence.example.com/pages/viewpage.action?pageId=101"),
        SmartLinkKind::Confluence
    );
    assert_eq!(
        classify_smart_link("https://acme.atlassian.net/wiki/spaces/ENG/pages/42/Architecture"),
        SmartLinkKind::Confluence
    );
    assert_eq!(
        classify_smart_link("https://gitlab.example.com/platform/compasify/-/merge_requests/17"),
        SmartLinkKind::GitLabMr
    );
    assert_eq!(
        classify_smart_link("https://github.com/acme/project/pull/1234"),
        SmartLinkKind::GitHubPr
    );
    assert_eq!(
        classify_smart_link("https://www.figma.com/file/xyz987/Design-Tokens"),
        SmartLinkKind::Figma
    );
    assert_eq!(
        classify_smart_link("https://grafana.internal.corp/d/api-slo/api-latency?orgId=1"),
        SmartLinkKind::Grafana
    );
    assert_eq!(
        classify_smart_link("https://sentry.io/organizations/acme/issues/998877/"),
        SmartLinkKind::Sentry
    );
    assert_eq!(
        classify_smart_link("https://example.com/blog/release-notes"),
        SmartLinkKind::Generic
    );
}

async fn spawn_mock_http_axum_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let app = Router::new()
        .route(
            "/group/repo/-/merge_requests/1",
            get(|| async {
                Html(
                    r#"<!doctype html>
<html>
<head>
  <title>Fallback Title</title>
  <meta property="og:title" content="feat(m7): Enterprise Integrations &amp; Mail" />
  <meta property="og:description" content="Adds Confluence, GitLab &amp; Mail Ingest" />
  <meta property="og:site_name" content="GitLab ACME" />
  <meta property="og:image" content="/assets/mr-preview.png" />
  <link rel="shortcut icon" href="/favicon.ico" />
</head>
<body>hello</body>
</html>"#,
                )
            }),
        )
        .route(
            "/title-only",
            get(|| async { Html("<html><head><title>Only   Title &mdash; Docs</title></head></html>") }),
        )
        .route(
            "/huge",
            get(|| async {
                let mut body = String::from("<html><head><title>Capped Page</title></head><body>");
                body.push_str(&"A".repeat(400 * 1024));
                body.push_str("</body></html>");
                Html(body)
            }),
        )
        .route(
            "/redirect-metadata",
            get(|| async {
                Response::builder()
                    .status(StatusCode::FOUND)
                    .header(
                        header::LOCATION,
                        HeaderValue::from_static("http://169.254.169.254/latest"),
                    )
                    .body(axum::body::Body::empty())
                    .unwrap()
                    .into_response()
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock axum HTTP");
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    (addr, handle)
}

async fn spawn_mock_https_smart_link_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let acceptor = build_test_tls_acceptor();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock HTTPS");
    let addr = listener.local_addr().unwrap();

    let handle = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                use tokio::io::AsyncReadExt;
                let Ok(mut tls_stream) = acceptor.accept(stream).await else {
                    return;
                };
                let mut buf = [0u8; 4096];
                let n = tls_stream.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");

                let (status, body) = match path {
                    "/wiki/spaces/ENG/pages/42" => (
                        "200 OK",
                        r#"<html><head><meta property="og:title" content="Architecture Spec" /><meta property="og:site_name" content="Confluence" /></head></html>"#.to_owned(),
                    ),
                    _ => ("404 Not Found", "not found".to_owned()),
                };

                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tls_stream.write_all(resp.as_bytes()).await;
                let _ = tls_stream.shutdown().await;
            });
        }
    });

    (addr, handle)
}

#[tokio::test]
async fn resolve_smart_link_enforces_ssrf_custom_ca_256kb_cap_and_extracts_og_metadata() {
    let (http_addr, http_handle) = spawn_mock_http_axum_server().await;
    let (https_addr, https_handle) = spawn_mock_https_smart_link_server().await;

    // 1. Non-HTTP schemes rejected.
    let err_scheme = resolve_smart_link(
        "file:///etc/passwd",
        &SsrfPolicy::new(vec!["*".to_owned()]),
        &SelfHostedTlsConfig::default(),
    )
    .await
    .expect_err("file:// must be rejected");
    assert!(matches!(err_scheme, SdkError::InvalidConfig(_)));

    // 2. Strict SSRF blocks loopback & cloud metadata.
    let strict_err = resolve_smart_link(
        &format!("http://127.0.0.1:{}/gitlab-mr", http_addr.port()),
        &SsrfPolicy::strict(),
        &SelfHostedTlsConfig::default(),
    )
    .await
    .expect_err("strict SSRF must block 127.0.0.1");
    assert!(matches!(strict_err, SdkError::SsrfBlocked(_, _)));

    let meta_err = resolve_smart_link(
        "http://169.254.169.254/latest/meta-data",
        &SsrfPolicy::new(vec!["169.254.0.0/16".to_owned(), "*".to_owned()]),
        &SelfHostedTlsConfig::default(),
    )
    .await
    .expect_err("metadata IP must always be blocked");
    assert!(matches!(meta_err, SdkError::SsrfBlocked(_, _)));

    let allow_local = SsrfPolicy::new(vec!["127.0.0.1".to_owned(), "localhost".to_owned()]);

    // 3. Extracts OpenGraph metadata, decodes HTML entities, and resolves relative URLs.
    let og_url = format!("http://127.0.0.1:{}/group/repo/-/merge_requests/1", http_addr.port());
    let og_meta = resolve_smart_link(&og_url, &allow_local, &SelfHostedTlsConfig::default())
        .await
        .expect("OG metadata resolution");
    assert_eq!(og_meta.kind, SmartLinkKind::GitLabMr);
    assert_eq!(og_meta.provider_label, "GitLab MR");
    assert_eq!(
        og_meta.title.as_deref(),
        Some("feat(m7): Enterprise Integrations & Mail")
    );
    assert_eq!(
        og_meta.description.as_deref(),
        Some("Adds Confluence, GitLab & Mail Ingest")
    );
    assert_eq!(og_meta.site_name.as_deref(), Some("GitLab ACME"));
    assert_eq!(
        og_meta.image_url.as_deref(),
        Some(format!("http://127.0.0.1:{}/assets/mr-preview.png", http_addr.port()).as_str())
    );
    assert_eq!(
        og_meta.icon_url.as_deref(),
        Some(format!("http://127.0.0.1:{}/favicon.ico", http_addr.port()).as_str())
    );

    // 4. Falls back to <title> when og:title is absent.
    let title_meta = resolve_smart_link(
        &format!("http://127.0.0.1:{}/title-only", http_addr.port()),
        &allow_local,
        &SelfHostedTlsConfig::default(),
    )
    .await
    .expect("title fallback");
    assert_eq!(title_meta.title.as_deref(), Some("Only Title — Docs"));

    // 5. Caps body read at 256 KB while still extracting <head><title>.
    let huge_meta = resolve_smart_link(
        &format!("http://127.0.0.1:{}/huge", http_addr.port()),
        &allow_local,
        &SelfHostedTlsConfig::default(),
    )
    .await
    .expect("huge body capped at 256 KB");
    assert_eq!(huge_meta.title.as_deref(), Some("Capped Page"));

    // 6. Redirects (302 to metadata) are NOT followed.
    let redir_err = resolve_smart_link(
        &format!("http://127.0.0.1:{}/redirect-metadata", http_addr.port()),
        &allow_local,
        &SelfHostedTlsConfig::default(),
    )
    .await
    .expect_err("302 redirect must not be followed");
    assert!(matches!(redir_err, SdkError::Transport(_)));

    // 7. HTTPS with Custom Root CA PEM succeeds (and strict TLS rejects).
    let https_url = format!("https://localhost:{}/wiki/spaces/ENG/pages/42", https_addr.port());
    let untrusted_err = resolve_smart_link(&https_url, &allow_local, &SelfHostedTlsConfig::default())
        .await
        .expect_err("untrusted HTTPS CA must fail");
    assert!(matches!(untrusted_err, SdkError::Transport(_)));

    let ca_tls = SelfHostedTlsConfig {
        custom_ca_pem: Some(TEST_CA_PEM.to_owned()),
        allow_insecure_tls: false,
        timeout_secs: 10,
    };
    let https_meta = resolve_smart_link(&https_url, &allow_local, &ca_tls)
        .await
        .expect("HTTPS Smart Link with Custom CA PEM");
    assert_eq!(https_meta.kind, SmartLinkKind::Confluence);
    assert_eq!(https_meta.title.as_deref(), Some("Architecture Spec"));
    assert_eq!(https_meta.site_name.as_deref(), Some("Confluence"));

    http_handle.abort();
    https_handle.abort();
}
