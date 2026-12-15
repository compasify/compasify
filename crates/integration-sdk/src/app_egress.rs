//! Host-only HTTP boundary for signed apps. The host owns the reviewed grant,
//! installation, destination bindings, quota and deadline; none comes from a
//! guest header or URL. There is no retry, cookie jar, redirect or proxy.
//!
//! Resolve before the host rechecks its generation. Each prepared call owns a
//! single pinned, one-use client and shares its deadline with DNS and delivery.
use crate::{
    SsrfPolicy,
    app_manifest::{AppManifest, Destination, valid_host},
    build_root_cert_store, is_always_blocked_metadata_ip, is_default_blocked_ip,
};
use ipnet::IpNet;
use reqwest::{Method, dns, header};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};
use tokio::time::{Instant, timeout_at};
use url::Url;

pub const MAX_REQUEST: usize = 16 * 1024;
pub const MAX_RESPONSE: usize = 64 * 1024;
pub const TIMEOUT: Duration = Duration::from_millis(1200);

/// A host-owned system policy. This does not grant permission to invoke an app.
#[derive(Default)]
pub struct Policy {
    pub allowlist: Vec<String>,
    pub ca_pem: Option<String>,
}

pub struct Request {
    pub destination: u16,
    pub method: String,
    pub path: String,
    pub secret_ref: Option<String>,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    pub bytes_received: usize,
}

/// Do not propagate request URLs, DNS answers, remote messages or TLS details.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Denied,
    Limit,
    Timeout,
    Transport,
    Redacted,
    Redirect,
}

fn private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(v6) => v6.is_unique_local(),
    }
}

fn network_policy(policy: &Policy) -> Result<SsrfPolicy, Error> {
    if policy.allowlist.len() > 32 {
        return Err(Error::Limit);
    }
    let mut seen = BTreeSet::new();
    for entry in &policy.allowlist {
        if entry.len() > 64 {
            return Err(Error::Denied);
        }
        let net: IpNet = entry.parse().map_err(|_| Error::Denied)?;
        if net.trunc().to_string() != *entry
            || !private(net.network())
            || !private(net.broadcast())
            || !seen.insert(net)
        {
            return Err(Error::Denied);
        }
    }
    Ok(SsrfPolicy::new(policy.allowlist.clone()))
}

fn roots(policy: &Policy) -> Result<rustls::RootCertStore, Error> {
    if let Some(pem) = &policy.ca_pem {
        if pem.len() > 64 * 1024 {
            return Err(Error::Limit);
        }
        let mut rest = pem.trim();
        if rest.is_empty() {
            return Err(Error::Denied);
        }
        // An admin CA is a certificate bundle only, never a private key or
        // arbitrary material silently ignored by a permissive PEM parser.
        while !rest.is_empty() {
            let body = rest.strip_prefix("-----BEGIN CERTIFICATE-----").ok_or(Error::Denied)?;
            let (encoded, tail) = body.split_once("-----END CERTIFICATE-----").ok_or(Error::Denied)?;
            if !encoded
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c.is_ascii_whitespace() || matches!(c, b'+' | b'/' | b'='))
            {
                return Err(Error::Denied);
            }
            rest = tail.trim();
        }
    }
    build_root_cert_store(policy.ca_pem.as_deref()).map_err(|_| Error::Denied)
}

pub fn validate_policy(policy: &Policy) -> Result<(), Error> {
    network_policy(policy)?;
    roots(policy)?;
    Ok(())
}

fn permitted_ip(policy: &SsrfPolicy, ip: IpAddr) -> bool {
    if is_always_blocked_metadata_ip(ip) {
        return false;
    }
    if private(ip) {
        return policy.is_allowlisted_ip(ip);
    }
    if is_default_blocked_ip(ip) {
        return false;
    }
    // Harden this profile without expanding any legacy integration grants.
    match ip {
        IpAddr::V4(v4) => !matches!(
            v4.octets(),
            [168, 63, 129, 16] | [192, 0, 0, _] | [192, 88, 99, _] | [198, 18..=19, _, _] | [240..=255, _, _, _]
        ),
        IpAddr::V6(v6) => {
            let [first, second, ..] = v6.segments();
            (0x2000..0x4000).contains(&first)
                && first != 0x2002
                && !(first == 0x2001 && second < 0x0200)
                && !(first == 0x3fff && second < 0x1000)
        }
    }
}

fn checked_address(policy: &SsrfPolicy, addresses: &[SocketAddr], port: u16) -> Result<SocketAddr, Error> {
    if addresses.len() > 32
        || addresses
            .iter()
            .any(|a| a.port() != port || !permitted_ip(policy, a.ip()))
    {
        return Err(Error::Denied);
    }
    addresses.first().copied().ok_or(Error::Denied)
}

/// Resolve a manifest index to the canonical origin shown during installation.
/// No URL paths, userinfo, literal addresses, wildcard or ambiguous port spelling.
pub fn origin(manifest: &AppManifest, config: &Value, index: u16) -> Result<String, Error> {
    manifest.validate().map_err(|_| Error::Denied)?;
    let endpoint = manifest.outbound.get(usize::from(index)).ok_or(Error::Denied)?;
    let raw = match &endpoint.destination {
        Destination::Https { host, port: 443 } => format!("https://{host}"),
        Destination::Https { host, port } => format!("https://{host}:{port}"),
        Destination::Config { key } => {
            let raw = config.get(key.as_str()).and_then(Value::as_str).ok_or(Error::Denied)?;
            if raw.len() > 267 {
                return Err(Error::Denied);
            }
            raw.to_owned()
        }
    };
    validate_origin(&raw)?;
    Ok(raw)
}

fn validate_origin(raw: &str) -> Result<(), Error> {
    if raw.len() > 267 {
        return Err(Error::Denied);
    }
    let url = Url::parse(raw).map_err(|_| Error::Denied)?;
    if url.scheme() != "https"
        || url.origin().ascii_serialization() != raw
        || url.port() == Some(0)
        || !url.domain().is_some_and(valid_host)
    {
        return Err(Error::Denied);
    }
    Ok(())
}

/// Purpose and installation-bound authenticated data for the Phase 06 probe.
/// Validate the audience identically when storing and opening a credential.
pub fn credential_aad(org: i64, scope: i64, app: &str, id: i64, name: &str, endpoint: &str) -> Result<String, Error> {
    if org <= 0 || scope < 0 || id <= 0 || app != "http-probe" || name != "token" {
        return Err(Error::Denied);
    }
    validate_origin(endpoint)?;
    Ok(format!("app-http:v1:{org}:{scope}:{app}:{id}:{name}:{endpoint}"))
}

impl Request {
    fn validate(&self, manifest: &AppManifest) -> Result<Method, Error> {
        if self.body.len() > MAX_REQUEST || self.path.len() > 1024 {
            return Err(Error::Limit);
        }
        let endpoint = manifest
            .outbound
            .get(usize::from(self.destination))
            .ok_or(Error::Denied)?;
        if self.secret_ref != endpoint.secret_ref
            || !self.path.starts_with('/')
            || self.path.contains("//")
            || self.path.split('/').any(|s| matches!(s, "." | ".."))
            || !self
                .path
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'/' | b'_' | b'-' | b'.' | b'~'))
        {
            return Err(Error::Denied);
        }
        match self.method.as_str() {
            "GET" if self.body.is_empty() => Ok(Method::GET),
            "POST" => Ok(Method::POST),
            _ => Err(Error::Denied),
        }
    }
}

struct Pin {
    host: String,
    addr: SocketAddr,
}

impl dns::Resolve for Pin {
    fn resolve(&self, name: dns::Name) -> dns::Resolving {
        let exact = name.as_str() == self.host;
        let addr = self.addr;
        Box::pin(async move {
            if !exact {
                return Err(std::io::Error::other("origin not pinned").into());
            }
            Ok(Box::new(std::iter::once(addr)) as dns::Addrs)
        })
    }
}

fn tls_config(policy: &Policy) -> Result<rustls::ClientConfig, Error> {
    // Reuse the SDK's pinned ring provider without modifying the process-wide default.
    #[expect(deprecated, reason = "this SDK builds rustls with ring, not a post-quantum provider")]
    let provider = rustls::crypto::ring::default_provider();
    Ok(rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .map_err(|_| Error::Denied)?
        .with_root_certificates(roots(policy)?)
        .with_no_client_auth())
}

pub struct Prepared {
    endpoint: String,
    secret_ref: Option<String>,
    deadline: Instant,
    request: reqwest::RequestBuilder,
}

pub async fn prepare(
    policy: &Policy,
    manifest: &AppManifest,
    config: &Value,
    request: Request,
) -> Result<Prepared, Error> {
    let deadline = Instant::now() + TIMEOUT;
    let method = request.validate(manifest)?;
    let endpoint = origin(manifest, config, request.destination)?;
    let network = network_policy(policy)?;
    let tls = tls_config(policy)?;
    let target = timeout_at(deadline, network.validate_http_url_with_dns(&endpoint))
        .await
        .map_err(|_| Error::Timeout)?
        .map_err(|_| Error::Denied)?;
    let addr = checked_address(&network, &target.resolved_addrs, target.port)?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .https_only(true)
        .http1_only()
        .no_brotli()
        .no_gzip()
        .no_deflate()
        .no_zstd()
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .tls_backend_preconfigured(tls)
        .dns_resolver(Pin {
            host: target.host,
            addr,
        })
        .timeout(TIMEOUT)
        .build()
        .map_err(|_| Error::Transport)?;
    let mut call = client.request(method, format!("{endpoint}{}", request.path));
    if !request.body.is_empty() {
        call = call.header(header::CONTENT_TYPE, "application/json").body(request.body);
    }
    if Instant::now() >= deadline {
        return Err(Error::Timeout);
    }
    Ok(Prepared {
        endpoint,
        secret_ref: request.secret_ref,
        deadline,
        request: call,
    })
}

/// RFC 6750 b64token, bounded identically for configuration and dispatch.
pub fn valid_bearer(token: &str) -> bool {
    if !(1..=4096).contains(&token.len()) {
        return false;
    }
    let plain = token.trim_end_matches('=');
    !plain.is_empty()
        && plain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'+' | b'/'))
}

fn authorization(
    key: Option<&str>,
    endpoint: &str,
    secret: Option<(&str, &str, &str)>,
) -> Result<Option<header::HeaderValue>, Error> {
    match (key, secret) {
        (None, None) => Ok(None),
        (Some(expected), Some((name, audience, token))) if name == expected && audience == endpoint => {
            if !valid_bearer(token) {
                return Err(Error::Denied);
            }
            let mut value = header::HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| Error::Denied)?;
            value.set_sensitive(true);
            Ok(Some(value))
        }
        _ => Err(Error::Denied),
    }
}

fn reflected(bytes: &[u8], token: Option<&str>) -> bool {
    token.is_some_and(|text| String::from_utf8_lossy(bytes).contains(text))
}

fn check_headers(status: u16, headers: &header::HeaderMap, token: Option<&str>) -> Result<(), Error> {
    if (300..400).contains(&status) {
        return Err(Error::Redirect);
    }
    if !(200..600).contains(&status) || headers.contains_key(header::CONTENT_ENCODING) {
        return Err(Error::Denied);
    }
    if headers.values().any(|v| reflected(v.as_bytes(), token)) {
        return Err(Error::Redacted);
    }
    Ok(())
}

fn append(body: &mut Vec<u8>, chunk: &[u8]) -> Result<(), Error> {
    if body.len().saturating_add(chunk.len()) > MAX_RESPONSE {
        return Err(Error::Limit);
    }
    body.extend_from_slice(chunk);
    Ok(())
}

fn finish(status: u16, mut body: Vec<u8>, token: Option<&str>) -> Result<Response, Error> {
    let bytes_received = body.len();
    if reflected(&body, token) {
        return Err(Error::Redacted);
    }
    if token.is_some() {
        // Even an encoded or transformed downstream echo is never given to a guest.
        body = Vec::new();
    }
    Ok(Response {
        status,
        body,
        bytes_received,
    })
}

fn transport(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout
    } else {
        Error::Transport
    }
}

impl Prepared {
    /// Consume this call after the host's last permission check. Secret values
    /// come only from host storage as (key, bound canonical origin, bearer).
    pub async fn send(self, secret: Option<(&str, &str, &str)>) -> Result<Response, Error> {
        let Self {
            endpoint,
            secret_ref,
            deadline,
            mut request,
        } = self;
        if let Some(value) = authorization(secret_ref.as_deref(), &endpoint, secret)? {
            request = request.header(header::AUTHORIZATION, value);
        }
        let token = secret.map(|(_, _, token)| token);
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        let result = timeout_at(deadline, async move {
            let mut response = request.send().await.map_err(transport)?;
            let status = response.status().as_u16();
            check_headers(status, response.headers(), token)?;
            if response.content_length().is_some_and(|n| n > MAX_RESPONSE as u64) {
                return Err(Error::Limit);
            }
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(transport)? {
                append(&mut body, &chunk)?;
            }
            finish(status, body, token)
        })
        .await
        .map_err(|_| Error::Timeout)??;
        if Instant::now() >= deadline {
            return Err(Error::Timeout);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests;
