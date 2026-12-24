use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::http::client;
use laravel::mail::{Email, SentMessage, Transport};
use rustls::ClientConfig;
use rustls::RootCertStore;
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, ServerName};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::config::deployment;
use crate::config::services::app_secret_cipher;
use crate::models::SystemSetting;

const RESEND_KEY_AAD: &[u8] = b"system_settings:mail_resend_api_key";
const SMTP_PASSWORD_AAD: &[u8] = b"system_settings:mail_smtp_password";
/// The mark that the mail header shows as `cid:compasify-mark`. It travels inside the email because mail
/// clients cannot load images from a private or local server.
const BRAND_MARK_ID: &str = "compasify-mark";
const BRAND_MARK: &[u8] = include_bytes!("../../public/brand/compasify-mark.png");
const SMTP_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailDriver {
    Env,
    Log,
    Resend,
    Smtp,
}

impl MailDriver {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "log" => Self::Log,
            "resend" => Self::Resend,
            "smtp" => Self::Smtp,
            _ => Self::Env,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Env => "env",
            Self::Log => "log",
            Self::Resend => "resend",
            Self::Smtp => "smtp",
        }
    }
}

fn mail_err(msg: impl Into<String>) -> laravel::Error {
    laravel::Error::msg(msg)
}

pub fn encrypt_resend_api_key(plain: &str) -> laravel::Result<String> {
    let cipher = app_secret_cipher().map_err(|e| mail_err(format!("Secret cipher unavailable: {e}")))?;
    cipher
        .encrypt_str(plain, RESEND_KEY_AAD)
        .map_err(|e| mail_err(format!("Failed to encrypt Resend API key: {e}")))
}

pub fn decrypt_resend_api_key(encrypted: &str) -> laravel::Result<String> {
    let cipher = app_secret_cipher().map_err(|e| mail_err(format!("Secret cipher unavailable: {e}")))?;
    cipher
        .decrypt_str(encrypted, RESEND_KEY_AAD)
        .map_err(|e| mail_err(format!("Failed to decrypt Resend API key: {e}")))
}

pub fn encrypt_smtp_password(plain: &str) -> laravel::Result<String> {
    let cipher = app_secret_cipher().map_err(|e| mail_err(format!("Secret cipher unavailable: {e}")))?;
    cipher
        .encrypt_str(plain, SMTP_PASSWORD_AAD)
        .map_err(|e| mail_err(format!("Failed to encrypt SMTP password: {e}")))
}

pub fn decrypt_smtp_password(encrypted: &str) -> laravel::Result<String> {
    let cipher = app_secret_cipher().map_err(|e| mail_err(format!("Secret cipher unavailable: {e}")))?;
    cipher
        .decrypt_str(encrypted, SMTP_PASSWORD_AAD)
        .map_err(|e| mail_err(format!("Failed to decrypt SMTP password: {e}")))
}

struct SmtpServer {
    host: Option<String>,
    port: u16,
    encryption: String,
    username: Option<String>,
    password: Option<String>,
    custom_ca_pem: Option<String>,
}

impl SmtpServer {
    fn from_env() -> laravel::Result<Self> {
        let var = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
        let encryption = var("MAIL_ENCRYPTION").unwrap_or_else(|| "starttls".to_owned());
        if !matches!(
            encryption.trim().to_ascii_lowercase().as_str(),
            "starttls" | "tls" | "none"
        ) {
            return Err(mail_err("MAIL_ENCRYPTION must be starttls, tls or none."));
        }
        Ok(Self {
            host: var("MAIL_HOST"),
            port: match var("MAIL_PORT") {
                Some(port) => port
                    .trim()
                    .parse()
                    .map_err(|_| mail_err("MAIL_PORT is not a valid port."))?,
                None => 587,
            },
            encryption,
            username: var("MAIL_USERNAME"),
            password: var("MAIL_PASSWORD"),
            custom_ca_pem: None,
        })
    }

    fn from_settings(settings: &SystemSetting) -> laravel::Result<Self> {
        Ok(Self {
            host: settings.mail_smtp_host.clone(),
            port: u16::try_from(settings.mail_smtp_port).unwrap_or(587),
            encryption: settings.mail_smtp_encryption.clone(),
            username: settings.mail_smtp_username.clone(),
            password: settings
                .mail_smtp_password_encrypted
                .as_deref()
                .map(decrypt_smtp_password)
                .transpose()?,
            custom_ca_pem: settings.mail_smtp_custom_ca_pem.clone(),
        })
    }
}

#[derive(Clone, Debug)]
pub struct SystemMailTransport {
    env_fallback_driver: String,
    env_resend_key: Option<String>,
}

impl SystemMailTransport {
    pub fn from_env() -> Self {
        let env_fallback_driver = std::env::var("MAIL_MAILER")
            .ok()
            .map(|v| v.trim().to_ascii_lowercase())
            .filter(|v| !v.is_empty() && v != "system")
            .unwrap_or_else(|| "log".to_owned());
        let env_resend_key = std::env::var("RESEND_API_KEY")
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        Self {
            env_fallback_driver,
            env_resend_key,
        }
    }
}

impl Transport for SystemMailTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let settings = SystemSetting::find(1).await?;
        let driver = settings
            .as_ref()
            .map(|s| MailDriver::parse(&s.mail_driver))
            .unwrap_or(MailDriver::Env);

        let effective_from = resolve_effective_from(settings.as_ref(), email);

        // One unlisted recipient holds back the whole message, so its headers never name them either.
        let config = laravel::config();
        let recipients = email.to().iter().chain(email.cc()).chain(email.bcc());
        if recipients
            .into_iter()
            .any(|to| !deployment::may_email(&config, to.email()))
        {
            tracing::warn!("Email not sent: a recipient is not in MAIL_ALLOWED_RECIPIENTS");
            return Ok(log_email(email, &effective_from));
        }

        match driver {
            MailDriver::Env => match self.env_fallback_driver.as_str() {
                "resend" => {
                    let key = self
                        .env_resend_key
                        .as_deref()
                        .ok_or_else(|| mail_err("RESEND_API_KEY is not configured."))?;
                    send_via_resend(email, &effective_from, key).await
                }
                "smtp" => send_via_smtp(email, &effective_from, SmtpServer::from_env()?).await,
                _ => Ok(log_email(email, &effective_from)),
            },
            MailDriver::Log => Ok(log_email(email, &effective_from)),
            MailDriver::Resend => {
                let db_key = settings
                    .as_ref()
                    .and_then(|s| s.mail_resend_api_key_encrypted.as_deref())
                    .map(decrypt_resend_api_key)
                    .transpose()?;
                let key = db_key
                    .or_else(|| self.env_resend_key.clone())
                    .ok_or_else(|| mail_err("Resend API key is not configured in System Settings."))?;
                send_via_resend(email, &effective_from, &key).await
            }
            MailDriver::Smtp => {
                let s = settings
                    .as_ref()
                    .ok_or_else(|| mail_err("SMTP settings are not configured."))?;
                send_via_smtp(email, &effective_from, SmtpServer::from_settings(s)?).await
            }
        }
    }
}

fn resolve_effective_from(settings: Option<&SystemSetting>, email: &Email) -> (String, Option<String>) {
    let custom_addr = settings
        .and_then(|s| s.mail_from_address.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let custom_name = settings
        .and_then(|s| s.mail_from_name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| settings.map(SystemSetting::effective_app_name));

    match custom_addr {
        Some(addr) => (addr.to_owned(), custom_name),
        None => (
            email.from().email().to_owned(),
            custom_name.or_else(|| email.from().name().map(str::to_owned)),
        ),
    }
}

fn format_from_header(addr: &str, name: Option<&str>) -> String {
    match name.map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => {
            let escaped = n.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{escaped}\" <{addr}>")
        }
        None => addr.to_owned(),
    }
}

fn log_email(email: &Email, effective_from: &(String, Option<String>)) -> SentMessage {
    let from = format_from_header(&effective_from.0, effective_from.1.as_deref());
    let to: Vec<String> = email.to().iter().map(ToString::to_string).collect();
    tracing::info!(
        from = %from,
        to = %to.join(", "),
        subject = %email.subject(),
        text = %email.text().unwrap_or(""),
        "System mail (log driver)"
    );
    SentMessage::new(format!("log-{}", email.id()))
}

async fn send_via_resend(
    email: &Email,
    effective_from: &(String, Option<String>),
    api_key: &str,
) -> laravel::Result<SentMessage> {
    let from = format_from_header(&effective_from.0, effective_from.1.as_deref());
    let to: Vec<String> = email.to().iter().map(ToString::to_string).collect();
    let cc: Vec<String> = email.cc().iter().map(ToString::to_string).collect();
    let bcc: Vec<String> = email.bcc().iter().map(ToString::to_string).collect();
    let reply_to: Vec<String> = email.reply_to().iter().map(ToString::to_string).collect();

    let mut body = Map::new();
    body.insert("from".into(), json!(from));
    body.insert("to".into(), json!(to));
    if !cc.is_empty() {
        body.insert("cc".into(), json!(cc));
    }
    if !bcc.is_empty() {
        body.insert("bcc".into(), json!(bcc));
    }
    if !reply_to.is_empty() {
        body.insert("reply_to".into(), json!(reply_to));
    }
    body.insert("subject".into(), json!(email.subject()));
    if let Some(html) = email.html() {
        body.insert("html".into(), json!(html));
    }
    if let Some(text) = email.text() {
        body.insert("text".into(), json!(text));
    }
    if shows_brand_mark(email) {
        body.insert(
            "attachments".into(),
            json!([{
                "filename": "compasify-mark.png",
                "content": STANDARD.encode(BRAND_MARK),
                "content_type": "image/png",
                "content_id": BRAND_MARK_ID,
            }]),
        );
    }

    let response = client::post("https://api.resend.com/emails")
        .token(api_key)
        .header("Idempotency-Key", email.id())
        .json(Value::Object(body))
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| mail_err(format!("Resend request failed: {e}")))?;

    if !response.successful() {
        let status = response.status();
        let err_body = response.text();
        return Err(mail_err(format!("Resend returned HTTP {status}: {err_body}")));
    }

    let parsed: Value = response.json().unwrap_or(Value::Null);
    let id = parsed
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_else(|| email.id())
        .to_owned();
    Ok(SentMessage::new(id))
}

async fn send_via_smtp(
    email: &Email,
    effective_from: &(String, Option<String>),
    server: SmtpServer,
) -> laravel::Result<SentMessage> {
    let host = server
        .host
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| mail_err("SMTP host is not configured."))?;
    let port = server.port;
    let encryption = server.encryption.trim().to_ascii_lowercase();
    let username = server
        .username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let password = server.password;
    let encrypted = matches!(encryption.as_str(), "tls" | "smtps" | "starttls");
    if username.is_some() && !encrypted {
        return Err(mail_err(
            "SMTP sign-in needs an encrypted connection. Choose STARTTLS or TLS, or remove the username.",
        ));
    }
    let custom_ca_pem = server.custom_ca_pem;

    let mut raw_mime = email.to_mime().await?;
    if effective_from.0 != email.from().email() || effective_from.1.as_deref() != email.from().name() {
        raw_mime = replace_from_header(
            &raw_mime,
            &format_from_header(&effective_from.0, effective_from.1.as_deref()),
        );
    }

    if shows_brand_mark(email) {
        raw_mime = embed_brand_mark(&raw_mime, email.id());
    }

    let mut recipients: Vec<String> = Vec::new();
    for addr in email.to().iter().chain(email.cc()).chain(email.bcc()) {
        recipients.push(addr.email().to_owned());
    }
    if recipients.is_empty() {
        return Err(mail_err("Email has no recipients."));
    }

    let from_addr = effective_from.0.clone();
    let host_owned = host.to_owned();

    tokio::time::timeout(SMTP_TIMEOUT, async move {
        let tcp = TcpStream::connect((host_owned.as_str(), port))
            .await
            .map_err(|e| mail_err(format!("Could not connect to SMTP server {host_owned}:{port}: {e}")))?;

        match encryption.as_str() {
            "tls" | "smtps" => {
                let tls_stream = upgrade_tls(tcp, &host_owned, custom_ca_pem.as_deref()).await?;
                smtp_dialogue(
                    tls_stream,
                    &host_owned,
                    username.as_deref(),
                    password.as_deref(),
                    &from_addr,
                    &recipients,
                    &raw_mime,
                )
                .await
            }
            "starttls" => {
                let mut reader = BufReader::new(tcp);
                expect_code(&mut reader, 220).await?;
                send_cmd(&mut reader, "EHLO compasify.local").await?;
                expect_code(&mut reader, 250).await?;
                send_cmd(&mut reader, "STARTTLS").await?;
                expect_code(&mut reader, 220).await?;
                let tcp = reader.into_inner();
                let tls_stream = upgrade_tls(tcp, &host_owned, custom_ca_pem.as_deref()).await?;
                smtp_dialogue_post_banner(
                    tls_stream,
                    username.as_deref(),
                    password.as_deref(),
                    &from_addr,
                    &recipients,
                    &raw_mime,
                )
                .await
            }
            _ => {
                smtp_dialogue(
                    tcp,
                    &host_owned,
                    username.as_deref(),
                    password.as_deref(),
                    &from_addr,
                    &recipients,
                    &raw_mime,
                )
                .await
            }
        }
    })
    .await
    .map_err(|_| mail_err("SMTP connection timed out."))??;

    Ok(SentMessage::new(format!("smtp-{}", email.id())))
}

fn shows_brand_mark(email: &Email) -> bool {
    email
        .html()
        .is_some_and(|html| html.contains(&format!("cid:{BRAND_MARK_ID}")))
}

/// Wraps the message body in `multipart/related` together with the brand mark. The transport adds the
/// image, rather than each mailable, so the framework's own account emails show it too.
pub fn embed_brand_mark(mime: &[u8], email_id: &str) -> Vec<u8> {
    let Some(split) = mime.windows(4).position(|window| window == b"\r\n\r\n") else {
        return mime.to_vec();
    };
    let headers = String::from_utf8_lossy(&mime[..split + 2]);
    let (mut outer, mut inner) = (String::new(), String::new());
    let mut describes_body = false;
    for line in headers.split_inclusive('\n') {
        if !line.starts_with([' ', '\t']) {
            describes_body = line.to_ascii_lowercase().starts_with("content-");
        }
        if describes_body { &mut inner } else { &mut outer }.push_str(line);
    }

    let boundary = format!("related-{email_id}");
    let mut out =
        format!("{outer}Content-Type: multipart/related; boundary=\"{boundary}\"\r\n\r\n--{boundary}\r\n{inner}\r\n")
            .into_bytes();
    out.extend_from_slice(&mime[split + 4..]);
    out.extend_from_slice(
        format!(
            "\r\n--{boundary}\r\nContent-Type: image/png; name=\"compasify-mark.png\"\r\n\
             Content-Transfer-Encoding: base64\r\nContent-ID: <{BRAND_MARK_ID}>\r\n\
             Content-Disposition: inline; filename=\"compasify-mark.png\"\r\n\r\n"
        )
        .as_bytes(),
    );
    for line in STANDARD.encode(BRAND_MARK).as_bytes().chunks(76) {
        out.extend_from_slice(line);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    out
}

fn replace_from_header(mime: &[u8], new_from: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(mime);
    let mut out = String::with_capacity(text.len() + 64);
    let mut replaced = false;
    let mut in_body = false;
    for line in text.split_inclusive('\n') {
        if !in_body && (line == "\r\n" || line == "\n") {
            in_body = true;
            out.push_str(line);
            continue;
        }
        if !in_body && !replaced && line.to_ascii_lowercase().starts_with("from:") {
            out.push_str("From: ");
            out.push_str(new_from);
            out.push_str("\r\n");
            replaced = true;
            continue;
        }
        out.push_str(line);
    }
    out.into_bytes()
}

/// Trusts the server's certificate authorities plus those in `custom_ca_pem`.
pub fn smtp_root_store(custom_ca_pem: Option<&str>) -> laravel::Result<RootCertStore> {
    let mut roots = RootCertStore::empty();
    for cert in rustls_native_certs::load_native_certs().certs {
        let _ = roots.add(cert);
    }

    if let Some(pem) = custom_ca_pem.map(str::trim).filter(|s| !s.is_empty()) {
        let mut added = 0_usize;
        for cert in CertificateDer::pem_slice_iter(pem.as_bytes()) {
            let cert = cert.map_err(|e| mail_err(format!("The SMTP CA certificate is not valid PEM: {e}")))?;
            roots
                .add(cert)
                .map_err(|e| mail_err(format!("The SMTP CA certificate was rejected: {e}")))?;
            added += 1;
        }
        if added == 0 {
            return Err(mail_err("The SMTP CA certificate contains no PEM certificate."));
        }
    }

    Ok(roots)
}

async fn upgrade_tls(
    tcp: TcpStream,
    host: &str,
    custom_ca_pem: Option<&str>,
) -> laravel::Result<tokio_rustls::client::TlsStream<TcpStream>> {
    let roots = smtp_root_store(custom_ca_pem)?;
    #[allow(deprecated)]
    let config = ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|e| mail_err(format!("TLS configuration failed: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(config));
    let server_name = ServerName::try_from(host.to_owned())
        .map_err(|_| mail_err(format!("Invalid SMTP hostname for TLS: {host}")))?;
    connector
        .connect(server_name, tcp)
        .await
        .map_err(|e| mail_err(format!("SMTP TLS handshake failed: {e}")))
}

async fn smtp_dialogue<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    _host: &str,
    username: Option<&str>,
    password: Option<&str>,
    from: &str,
    recipients: &[String],
    mime: &[u8],
) -> laravel::Result<()> {
    let mut reader = BufReader::new(stream);
    expect_code(&mut reader, 220).await?;
    smtp_dialogue_inner(&mut reader, username, password, from, recipients, mime).await
}

async fn smtp_dialogue_post_banner<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    username: Option<&str>,
    password: Option<&str>,
    from: &str,
    recipients: &[String],
    mime: &[u8],
) -> laravel::Result<()> {
    let mut reader = BufReader::new(stream);
    smtp_dialogue_inner(&mut reader, username, password, from, recipients, mime).await
}

async fn smtp_dialogue_inner<S: AsyncRead + AsyncWrite + Unpin>(
    reader: &mut BufReader<S>,
    username: Option<&str>,
    password: Option<&str>,
    from: &str,
    recipients: &[String],
    mime: &[u8],
) -> laravel::Result<()> {
    send_cmd(reader, "EHLO compasify.local").await?;
    expect_code(reader, 250).await?;

    if let Some(user) = username {
        let pass = password.unwrap_or("");
        let auth_raw = format!("\0{user}\0{pass}");
        let encoded = STANDARD.encode(auth_raw.as_bytes());
        send_cmd(reader, &format!("AUTH PLAIN {encoded}")).await?;
        let (code, _) = read_response(reader).await?;
        if code != 235 {
            send_cmd(reader, "AUTH LOGIN").await?;
            expect_code(reader, 334).await?;
            send_cmd(reader, &STANDARD.encode(user.as_bytes())).await?;
            expect_code(reader, 334).await?;
            send_cmd(reader, &STANDARD.encode(pass.as_bytes())).await?;
            expect_code(reader, 235).await?;
        }
    }

    send_cmd(reader, &format!("MAIL FROM:<{from}>")).await?;
    expect_code(reader, 250).await?;

    for rcpt in recipients {
        send_cmd(reader, &format!("RCPT TO:<{rcpt}>")).await?;
        let (code, msg) = read_response(reader).await?;
        if code != 250 && code != 251 {
            return Err(mail_err(format!("SMTP rejected recipient {rcpt}: {code} {msg}")));
        }
    }

    send_cmd(reader, "DATA").await?;
    expect_code(reader, 354).await?;

    let stuffed = dot_stuff(mime);
    reader
        .get_mut()
        .write_all(&stuffed)
        .await
        .map_err(|e| mail_err(format!("SMTP write failed: {e}")))?;
    reader
        .get_mut()
        .write_all(b"\r\n.\r\n")
        .await
        .map_err(|e| mail_err(format!("SMTP finalize failed: {e}")))?;
    reader
        .get_mut()
        .flush()
        .await
        .map_err(|e| mail_err(format!("SMTP flush failed: {e}")))?;

    expect_code(reader, 250).await?;
    let _ = send_cmd(reader, "QUIT").await;
    Ok(())
}

fn dot_stuff(mime: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(mime.len() + 32);
    let mut at_line_start = true;
    for &b in mime {
        if at_line_start && b == b'.' {
            out.push(b'.');
        }
        out.push(b);
        at_line_start = b == b'\n';
    }
    out
}

async fn send_cmd<S: AsyncRead + AsyncWrite + Unpin>(reader: &mut BufReader<S>, cmd: &str) -> laravel::Result<()> {
    reader
        .get_mut()
        .write_all(cmd.as_bytes())
        .await
        .map_err(|e| mail_err(format!("SMTP send failed: {e}")))?;
    reader
        .get_mut()
        .write_all(b"\r\n")
        .await
        .map_err(|e| mail_err(format!("SMTP send CRLF failed: {e}")))?;
    reader
        .get_mut()
        .flush()
        .await
        .map_err(|e| mail_err(format!("SMTP flush failed: {e}")))
}

async fn read_response<S: AsyncRead + AsyncWrite + Unpin>(reader: &mut BufReader<S>) -> laravel::Result<(u16, String)> {
    let mut full = String::new();
    let mut code = 0u16;
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .await
            .map_err(|e| mail_err(format!("SMTP read failed: {e}")))?;
        if n == 0 {
            return Err(mail_err("SMTP server closed connection unexpectedly."));
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.len() >= 3
            && let Ok(parsed) = trimmed[..3].parse::<u16>()
        {
            code = parsed;
        }
        if !full.is_empty() {
            full.push(' ');
        }
        full.push_str(trimmed);
        if trimmed.len() < 4 || trimmed.as_bytes()[3] != b'-' {
            break;
        }
    }
    Ok((code, full))
}

async fn expect_code<S: AsyncRead + AsyncWrite + Unpin>(
    reader: &mut BufReader<S>,
    expected: u16,
) -> laravel::Result<()> {
    let (code, msg) = read_response(reader).await?;
    if code != expected {
        return Err(mail_err(format!("SMTP expected {expected}, got {code}: {msg}")));
    }
    Ok(())
}
