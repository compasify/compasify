use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use integration_sdk::{SdkError, SdkResult, SelfHostedTlsConfig, SsrfPolicy, ValidatedTarget, build_root_cert_store};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use rustls_pki_types::{CertificateDer, ServerName, UnixTime, pem::PemObject};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use crate::mime::parse_rfc5322_email;
use crate::types::{ImapConfig, ImapConnectionReport, MailTlsMode, ParsedEmailDetail};

const MAX_IMAP_LINE_BYTES: usize = 64 * 1024;
const MAX_IMAP_LITERAL_BYTES: usize = 25 * 1024 * 1024;

#[derive(Debug)]
struct DangerNoCertVerify {
    schemes: Vec<SignatureScheme>,
}

impl DangerNoCertVerify {
    fn new() -> Self {
        #[allow(deprecated)]
        let schemes = rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes();
        Self { schemes }
    }
}

impl ServerCertVerifier for DangerNoCertVerify {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.schemes.clone()
    }
}

/// Ensures the `ring` crypto provider is installed as the process-wide `rustls` default.
pub fn ensure_rustls_ring_provider() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// Builds a `rustls::ClientConfig` for pure-Rust IMAP TLS connections (`ImplicitTls` / `StartTls`).
pub fn build_imap_tls_config(tls: &SelfHostedTlsConfig) -> SdkResult<Arc<ClientConfig>> {
    ensure_rustls_ring_provider();

    let mut root_store = build_root_cert_store(None)?;
    if let Some(pem) = tls.custom_ca_pem.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let mut parsed = 0usize;
        for cert in CertificateDer::pem_slice_iter(pem.as_bytes()) {
            let der = cert
                .map_err(|err| SdkError::TlsError(format!("failed to parse IMAP custom CA PEM certificate: {err}")))?;
            root_store.add(der).map_err(|err| {
                SdkError::TlsError(format!("failed to add IMAP custom CA certificate to root store: {err}"))
            })?;
            parsed += 1;
        }
        if parsed == 0 {
            return Err(SdkError::TlsError(
                "IMAP custom CA PEM bundle contained zero valid X.509 certificates".to_owned(),
            ));
        }
    }

    let mut config = ClientConfig::builder()
        .with_root_certificates(root_store)
        .with_no_client_auth();

    if tls.allow_insecure_tls {
        config
            .dangerous()
            .set_certificate_verifier(Arc::new(DangerNoCertVerify::new()));
    }

    Ok(Arc::new(config))
}

enum ImapStream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl AsyncRead for ImapStream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_read(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for ImapStream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_write(cx, buf),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_flush(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(s) => Pin::new(s).poll_shutdown(cx),
            Self::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

#[derive(Debug, Clone)]
struct ImapResponseItem {
    text: String,
    literals: Vec<Vec<u8>>,
}

struct ImapSession {
    reader: BufReader<ImapStream>,
    timeout: Duration,
    tag_seq: u32,
}

impl ImapSession {
    async fn connect(cfg: &ImapConfig, ssrf: &SsrfPolicy, tls: &SelfHostedTlsConfig) -> SdkResult<(Self, bool)> {
        let timeout = Duration::from_secs(tls.timeout_secs.clamp(3, 120));
        let validated = validate_imap_host_and_resolve(ssrf, &cfg.host, cfg.port).await?;

        let tcp = tokio::time::timeout(timeout, TcpStream::connect(validated.resolved_addrs.as_slice()))
            .await
            .map_err(|_| SdkError::Transport(format!("IMAP connection to {}:{} timed out", cfg.host, cfg.port)))?
            .map_err(|err| {
                SdkError::Transport(format!("IMAP TCP connect failed ({}:{}): {err}", cfg.host, cfg.port))
            })?;

        match cfg.tls_mode {
            MailTlsMode::ImplicitTls => {
                let tls_cfg = build_imap_tls_config(tls)?;
                let server_name = parse_server_name(&validated.host)?;
                let connector = TlsConnector::from(tls_cfg);
                let tls_stream = tokio::time::timeout(timeout, connector.connect(server_name, tcp))
                    .await
                    .map_err(|_| SdkError::TlsError("IMAP TLS handshake timed out".to_owned()))?
                    .map_err(|err| SdkError::TlsError(format!("IMAP TLS handshake failed: {err}")))?;

                let mut session = Self {
                    reader: BufReader::new(ImapStream::Tls(Box::new(tls_stream))),
                    timeout,
                    tag_seq: 0,
                };
                session.read_greeting().await?;
                Ok((session, true))
            }
            MailTlsMode::StartTls => {
                let mut session = Self {
                    reader: BufReader::new(ImapStream::Plain(tcp)),
                    timeout,
                    tag_seq: 0,
                };
                session.read_greeting().await?;
                session.run_command("STARTTLS").await?;

                let plain_tcp = match session.reader.into_inner() {
                    ImapStream::Plain(s) => s,
                    ImapStream::Tls(_) => {
                        return Err(SdkError::TlsError("IMAP stream already wrapped in TLS".to_owned()));
                    }
                };
                let tls_cfg = build_imap_tls_config(tls)?;
                let server_name = parse_server_name(&validated.host)?;
                let connector = TlsConnector::from(tls_cfg);
                let tls_stream = tokio::time::timeout(timeout, connector.connect(server_name, plain_tcp))
                    .await
                    .map_err(|_| SdkError::TlsError("IMAP STARTTLS handshake timed out".to_owned()))?
                    .map_err(|err| SdkError::TlsError(format!("IMAP STARTTLS handshake failed: {err}")))?;

                session.reader = BufReader::new(ImapStream::Tls(Box::new(tls_stream)));
                Ok((session, true))
            }
            MailTlsMode::Plain => {
                let mut session = Self {
                    reader: BufReader::new(ImapStream::Plain(tcp)),
                    timeout,
                    tag_seq: 0,
                };
                session.read_greeting().await?;
                Ok((session, false))
            }
        }
    }

    fn next_tag(&mut self) -> String {
        self.tag_seq += 1;
        format!("A{:03}", self.tag_seq)
    }

    async fn read_greeting(&mut self) -> SdkResult<()> {
        let item = self.read_logical_item().await?;
        let upper = item.text.to_ascii_uppercase();
        if upper.starts_with("* OK") || upper.starts_with("* PREAUTH") {
            return Ok(());
        }
        Err(SdkError::Transport(format!(
            "unexpected IMAP server greeting: {}",
            item.text.trim()
        )))
    }

    async fn login(&mut self, username: &str, password: &str) -> SdkResult<()> {
        reject_crlf(username, "username")?;
        reject_crlf(password, "password")?;
        let cmd = format!(
            "LOGIN \"{}\" \"{}\"",
            escape_imap_quoted(username),
            escape_imap_quoted(password)
        );
        match self.run_command_raw(&cmd).await {
            Ok(_) => Ok(()),
            Err(SdkError::Transport(msg)) if msg.contains("IMAP NO") || msg.contains("IMAP BAD") => {
                Err(SdkError::AuthFailed("IMAP LOGIN rejected credentials".to_owned()))
            }
            Err(err) => Err(err),
        }
    }

    async fn select_mailbox(&mut self, mailbox: &str) -> SdkResult<(Option<u32>, Option<u32>)> {
        reject_crlf(mailbox, "mailbox")?;
        let cmd = format!("SELECT \"{}\"", escape_imap_quoted(mailbox));
        let items = self.run_command(&cmd).await?;
        let mut exists_count = None;
        let mut unseen_count = None;

        for item in items {
            let trimmed = item.text.trim();
            if let Some(rest) = trimmed.strip_prefix("* ") {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() >= 2
                    && parts[1].eq_ignore_ascii_case("EXISTS")
                    && let Ok(n) = parts[0].parse::<u32>()
                {
                    exists_count = Some(n);
                }
                if let Some(unseen_idx) = rest.to_ascii_uppercase().find("[UNSEEN ") {
                    let after = &rest[unseen_idx + 8..];
                    if let Some(end) = after.find(']')
                        && let Ok(n) = after[..end].trim().parse::<u32>()
                    {
                        unseen_count = Some(n);
                    }
                }
            }
        }

        Ok((exists_count, unseen_count))
    }

    async fn uid_search_unseen(&mut self) -> SdkResult<Vec<u32>> {
        let items = self.run_command("UID SEARCH UNSEEN").await?;
        let mut uids = Vec::new();
        for item in items {
            let trimmed = item.text.trim();
            if let Some(rest) = trimmed.strip_prefix("* SEARCH") {
                for tok in rest.split_whitespace() {
                    if let Ok(uid) = tok.parse::<u32>()
                        && !uids.contains(&uid)
                    {
                        uids.push(uid);
                    }
                }
            }
        }
        Ok(uids)
    }

    async fn uid_fetch_body_peek(&mut self, uid: u32) -> SdkResult<Vec<u8>> {
        let cmd = format!("UID FETCH {uid} BODY.PEEK[]");
        let items = self.run_command(&cmd).await?;
        for item in items {
            if item.text.to_ascii_uppercase().contains("FETCH")
                && let Some(raw) = item.literals.into_iter().last()
            {
                return Ok(raw);
            }
        }
        Err(SdkError::Transport(format!(
            "IMAP UID FETCH {uid} BODY.PEEK[] returned no message body literal"
        )))
    }

    async fn uid_store_seen(&mut self, uid: u32) -> SdkResult<()> {
        let cmd = format!("UID STORE {uid} +FLAGS (\\Seen)");
        self.run_command(&cmd).await?;
        Ok(())
    }

    async fn logout(&mut self) {
        let _ = tokio::time::timeout(Duration::from_secs(2), self.run_command("LOGOUT")).await;
        let _ = tokio::time::timeout(Duration::from_secs(1), self.reader.get_mut().shutdown()).await;
    }

    async fn run_command(&mut self, cmd: &str) -> SdkResult<Vec<ImapResponseItem>> {
        self.run_command_raw(cmd).await
    }

    async fn run_command_raw(&mut self, cmd: &str) -> SdkResult<Vec<ImapResponseItem>> {
        let tag = self.next_tag();
        let wire = format!("{tag} {cmd}\r\n");
        let stream = self.reader.get_mut();
        tokio::time::timeout(self.timeout, stream.write_all(wire.as_bytes()))
            .await
            .map_err(|_| SdkError::Transport("IMAP command write timed out".to_owned()))?
            .map_err(|err| SdkError::Transport(format!("IMAP command write failed: {err}")))?;
        tokio::time::timeout(self.timeout, stream.flush())
            .await
            .map_err(|_| SdkError::Transport("IMAP flush timed out".to_owned()))?
            .map_err(|err| SdkError::Transport(format!("IMAP flush failed: {err}")))?;

        let mut untagged = Vec::new();
        let tag_prefix = format!("{tag} ");

        loop {
            let item = self.read_logical_item().await?;
            if let Some(rest) = item.text.strip_prefix(&tag_prefix) {
                let upper = rest.trim_start().to_ascii_uppercase();
                if upper.starts_with("OK") {
                    return Ok(untagged);
                }
                if upper.starts_with("NO") {
                    return Err(SdkError::Transport(format!("IMAP NO: {}", rest.trim())));
                }
                if upper.starts_with("BAD") {
                    return Err(SdkError::Transport(format!("IMAP BAD: {}", rest.trim())));
                }
                return Err(SdkError::Transport(format!(
                    "unexpected tagged IMAP response: {}",
                    item.text.trim()
                )));
            }
            untagged.push(item);
        }
    }

    async fn read_logical_item(&mut self) -> SdkResult<ImapResponseItem> {
        let mut combined_text = String::new();
        let mut literals = Vec::new();

        loop {
            let line = self.read_crlf_line().await?;
            if let Some(lit_len) = parse_trailing_literal_len(&line) {
                if lit_len > MAX_IMAP_LITERAL_BYTES {
                    return Err(SdkError::Transport(format!(
                        "IMAP literal size {lit_len} exceeds safety limit ({MAX_IMAP_LITERAL_BYTES} bytes)"
                    )));
                }
                combined_text.push_str(&line);
                combined_text.push('\n');

                let mut buf = vec![0u8; lit_len];
                tokio::time::timeout(self.timeout, self.reader.read_exact(&mut buf))
                    .await
                    .map_err(|_| SdkError::Transport("IMAP literal read timed out".to_owned()))?
                    .map_err(|err| SdkError::Transport(format!("IMAP literal read failed: {err}")))?;
                literals.push(buf);
                continue;
            }

            combined_text.push_str(&line);
            break;
        }

        Ok(ImapResponseItem {
            text: combined_text,
            literals,
        })
    }

    async fn read_crlf_line(&mut self) -> SdkResult<String> {
        let mut buf = Vec::with_capacity(256);
        let bytes_read = tokio::time::timeout(
            self.timeout,
            read_line_bounded(&mut self.reader, &mut buf, MAX_IMAP_LINE_BYTES),
        )
        .await
        .map_err(|_| SdkError::Transport("IMAP read timed out".to_owned()))??;

        if bytes_read == 0 {
            return Err(SdkError::Transport(
                "IMAP server closed connection unexpectedly".to_owned(),
            ));
        }

        let line = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_owned();
        Ok(line)
    }
}

async fn read_line_bounded<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    out: &mut Vec<u8>,
    max_len: usize,
) -> SdkResult<usize> {
    let mut total = 0usize;
    loop {
        let available = reader
            .fill_buf()
            .await
            .map_err(|err| SdkError::Transport(format!("IMAP read error: {err}")))?;
        if available.is_empty() {
            return Ok(total);
        }

        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if total + take > max_len {
                return Err(SdkError::Transport(
                    "IMAP response line exceeded maximum length".to_owned(),
                ));
            }
            out.extend_from_slice(&available[..take]);
            reader.consume(take);
            total += take;
            return Ok(total);
        }

        let len = available.len();
        if total + len > max_len {
            return Err(SdkError::Transport(
                "IMAP response line exceeded maximum length".to_owned(),
            ));
        }
        out.extend_from_slice(available);
        reader.consume(len);
        total += len;
    }
}

fn parse_trailing_literal_len(line: &str) -> Option<usize> {
    let trimmed = line.trim_end();
    if !trimmed.ends_with('}') {
        return None;
    }
    let open = trimmed.rfind('{')?;
    let inner = &trimmed[open + 1..trimmed.len() - 1];
    let digits = inner.strip_suffix('+').unwrap_or(inner);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse::<usize>().ok()
}

fn reject_crlf(val: &str, field: &str) -> SdkResult<()> {
    if val.contains('\r') || val.contains('\n') || val.contains('\0') {
        return Err(SdkError::InvalidConfig(format!(
            "IMAP {field} contains invalid control characters"
        )));
    }
    Ok(())
}

fn escape_imap_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch == '\\' || ch == '"' {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn parse_server_name(host: &str) -> SdkResult<ServerName<'static>> {
    ServerName::try_from(host.to_owned())
        .map_err(|err| SdkError::TlsError(format!("invalid TLS server name '{host}': {err}")))
}

/// Validates an IMAP hostname/IP and port against [`SsrfPolicy`] and resolves & pins DNS addresses.
pub async fn validate_imap_host_and_resolve(
    ssrf: &SsrfPolicy,
    raw_host: &str,
    port: u16,
) -> SdkResult<ValidatedTarget> {
    let trimmed = raw_host.trim();
    if trimmed.is_empty() {
        return Err(SdkError::InvalidConfig("IMAP host cannot be empty".to_owned()));
    }
    if port == 0 {
        return Err(SdkError::InvalidConfig("IMAP port cannot be 0".to_owned()));
    }
    if trimmed.chars().any(char::is_control)
        || trimmed.chars().any(char::is_whitespace)
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('@')
        || trimmed.contains('?')
        || trimmed.contains('#')
    {
        return Err(SdkError::InvalidConfig(format!("invalid IMAP host '{trimmed}'")));
    }

    let host_unbracketed = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(trimmed);
    let authority_host = if host_unbracketed.contains(':') {
        format!("[{host_unbracketed}]")
    } else {
        host_unbracketed.to_owned()
    };

    let synthetic_url = format!("http://{authority_host}:{port}/");
    ssrf.validate_http_url_with_dns(&synthetic_url).await
}

/// Pure-Rust async IMAP client supporting `ImplicitTls` (993), `StartTls` (143), `Plain`,
/// custom Root CA PEMs, `allow_insecure_tls`, and `SsrfPolicy` enforcement before dialing.
#[derive(Debug, Clone, Copy, Default)]
pub struct ImapClient;

impl ImapClient {
    /// Creates a new [`ImapClient`].
    pub fn new() -> Self {
        Self
    }

    /// Tests connectivity, TLS negotiation, authentication, and mailbox selection without
    /// mutating any message flags.
    pub async fn test_connection(
        &self,
        cfg: &ImapConfig,
        ssrf: &SsrfPolicy,
        tls: &SelfHostedTlsConfig,
    ) -> SdkResult<ImapConnectionReport> {
        let started = Instant::now();
        let (mut session, tls_active) = ImapSession::connect(cfg, ssrf, tls).await?;

        if let Err(err) = session.login(&cfg.username, &cfg.password).await {
            session.logout().await;
            return Ok(ImapConnectionReport {
                reachable: true,
                authenticated: false,
                tls_active,
                mailbox: cfg.mailbox.clone(),
                exists_count: None,
                unseen_count: None,
                latency_ms: started.elapsed().as_millis() as u64,
                message: err.to_string(),
            });
        }

        let (exists_count, unseen_count) = match session.select_mailbox(&cfg.mailbox).await {
            Ok(counts) => counts,
            Err(err) => {
                session.logout().await;
                return Err(err);
            }
        };

        session.logout().await;
        Ok(ImapConnectionReport {
            reachable: true,
            authenticated: true,
            tls_active,
            mailbox: cfg.mailbox.clone(),
            exists_count,
            unseen_count,
            latency_ms: started.elapsed().as_millis() as u64,
            message: format!("Connected to {} ({})", cfg.host, cfg.mailbox),
        })
    }

    /// Connects to the configured IMAP mailbox, searches `UNSEEN` messages, fetches up to
    /// `max_messages` via `UID FETCH <uid> BODY.PEEK[]`, and parses each RFC 5322/MIME payload.
    ///
    /// Note: This method deliberately leaves messages `UNSEEN` (`BODY.PEEK[]` without `UID STORE`)
    /// so the caller can commit database state first and then call [`ImapClient::mark_seen`].
    pub async fn fetch_unseen(
        &self,
        cfg: &ImapConfig,
        ssrf: &SsrfPolicy,
        tls: &SelfHostedTlsConfig,
        max_messages: usize,
    ) -> SdkResult<Vec<ParsedEmailDetail>> {
        if max_messages == 0 {
            return Ok(Vec::new());
        }

        let (mut session, _) = ImapSession::connect(cfg, ssrf, tls).await?;
        let res = self.fetch_unseen_inner(&mut session, cfg, max_messages).await;
        session.logout().await;
        res
    }

    /// Connects to the configured IMAP mailbox and marks the given message `uids` as `\Seen`
    /// via `UID STORE <uid> +FLAGS (\Seen)`.
    pub async fn mark_seen(
        &self,
        cfg: &ImapConfig,
        ssrf: &SsrfPolicy,
        tls: &SelfHostedTlsConfig,
        uids: &[u32],
    ) -> SdkResult<()> {
        if uids.is_empty() {
            return Ok(());
        }

        let (mut session, _) = ImapSession::connect(cfg, ssrf, tls).await?;
        let res = self.mark_seen_inner(&mut session, cfg, uids).await;
        session.logout().await;
        res
    }

    async fn fetch_unseen_inner(
        &self,
        session: &mut ImapSession,
        cfg: &ImapConfig,
        max_messages: usize,
    ) -> SdkResult<Vec<ParsedEmailDetail>> {
        session.login(&cfg.username, &cfg.password).await?;
        session.select_mailbox(&cfg.mailbox).await?;
        let uids = session.uid_search_unseen().await?;

        let mut messages = Vec::new();
        for uid in uids.into_iter().take(max_messages) {
            let raw_bytes = session.uid_fetch_body_peek(uid).await?;
            let mut parsed = parse_rfc5322_email(&raw_bytes)?;
            parsed.uid = Some(uid);
            messages.push(parsed);
        }

        Ok(messages)
    }

    async fn mark_seen_inner(&self, session: &mut ImapSession, cfg: &ImapConfig, uids: &[u32]) -> SdkResult<()> {
        session.login(&cfg.username, &cfg.password).await?;
        session.select_mailbox(&cfg.mailbox).await?;
        let mut seen = std::collections::HashSet::with_capacity(uids.len());
        for &uid in uids {
            if seen.insert(uid) {
                session.uid_store_seen(uid).await?;
            }
        }
        Ok(())
    }
}
