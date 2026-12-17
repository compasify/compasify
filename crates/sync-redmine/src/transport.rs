use std::time::{Duration, SystemTime};

use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy, build_root_cert_store};
use reqwest::header::{HeaderValue, RETRY_AFTER};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::{Failure, Result};

const JSON_LIMIT: usize = 4 * 1024 * 1024;
const FILE_LIMIT: usize = 20 * 1024 * 1024;
const ATTEMPTS: u32 = 3;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Auth {
    ApiKey,
    Basic,
}

/// Intentionally no Debug. Persist only inside a tenant- and endpoint-bound envelope.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub base_url: String,
    pub auth_type: Auth,
    pub username: Option<String>,
    pub password: String,
    pub custom_ca_pem: Option<String>,
    pub acknowledge_http: bool,
}

/// Exact operator-controlled origins. Neither a path nor a wildcard grants access.
#[derive(Default)]
pub struct Operator {
    pub http_origins: Vec<String>,
    pub private_origins: Vec<String>,
}

fn approved(origin: &str, entries: &[String]) -> bool {
    entries.iter().any(|s| s.trim().trim_end_matches('/') == origin)
}

/// A short-lived authorization check for every outgoing request, including retries.
#[async_trait::async_trait]
pub trait Gate: Send + Sync {
    async fn allowed(&self) -> bool;
}

pub struct Client {
    gate: Option<Box<dyn Gate>>,
    pub(crate) base: Url,
    policy: SsrfPolicy,
    tls: SelfHostedTlsConfig,
    config: Settings,
    pub(crate) timeout: Duration,
}

struct Response {
    version: Option<String>,
    body: Vec<u8>,
}

impl Client {
    pub fn new(mut config: Settings, operator: &Operator) -> Result<Self> {
        let raw = config.base_url.trim();
        if raw.len() > 2048 || raw.chars().any(char::is_control) || raw.contains(['%', '\\', '?', '#', '@']) {
            return Err(Failure::Configuration);
        }
        let mut base = Url::parse(raw).map_err(|_| Failure::Configuration)?;
        let origin = base.origin().ascii_serialization();
        let host = base
            .host_str()
            .ok_or(Failure::Configuration)?
            .trim_matches(['[', ']'])
            .to_owned();
        if !matches!(base.scheme(), "https" | "http")
            || !base.username().is_empty()
            || base.password().is_some()
            || base.path().contains('%')
            || host.ends_with('.')
            || host.is_empty()
        {
            return Err(Failure::Configuration);
        }
        if base.scheme() == "http" && !(config.acknowledge_http && approved(&origin, &operator.http_origins)) {
            return Err(Failure::Destination);
        }
        let prefix = format!("{}/", base.path().trim_end_matches('/'));
        base.set_path(&prefix);
        config.base_url = base.to_string();
        let policy = if approved(&origin, &operator.private_origins) {
            SsrfPolicy::new(vec![host])
        } else {
            SsrfPolicy::strict()
        };
        policy
            .validate_http_url(base.as_str())
            .map_err(|_| Failure::Destination)?;
        if config.password.trim().is_empty()
            || config.password.len() > 1024
            || config.password.chars().any(char::is_control)
            || (matches!(config.auth_type, Auth::Basic)
                && config.username.as_deref().is_none_or(|u| {
                    u.trim().is_empty() || u.contains(':') || u.len() > 256 || u.chars().any(char::is_control)
                }))
        {
            return Err(Failure::Configuration);
        }
        if let Some(pem) = &config.custom_ca_pem {
            if pem.len() > 65_536 || pem.contains("PRIVATE KEY") || base.scheme() != "https" {
                return Err(Failure::Configuration);
            }
            build_root_cert_store(Some(pem)).map_err(|_| Failure::Configuration)?;
        }
        let tls = SelfHostedTlsConfig {
            timeout_secs: 15,
            allow_insecure_tls: false,
            custom_ca_pem: config.custom_ca_pem.clone(),
        };
        Ok(Self {
            gate: None,
            base,
            policy,
            tls,
            config,
            timeout: Duration::from_secs(15),
        })
    }

    pub fn guarded(mut self, gate: impl Gate + 'static) -> Self {
        self.gate = Some(Box::new(gate));
        self
    }

    pub fn settings(&self) -> &Settings {
        &self.config
    }

    pub fn plaintext(&self) -> bool {
        self.base.scheme() == "http"
    }

    pub(crate) async fn json(&self, path: &str, query: &[(&str, String)]) -> Result<(Value, Option<String>)> {
        let mut url = self.base.join(path).map_err(|_| Failure::Configuration)?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let response = self.get(&url, JSON_LIMIT).await?;
        let body = serde_json::from_slice(&response.body).map_err(|_| Failure::InvalidResponse)?;
        Ok((body, response.version))
    }

    /// Never trust a content_url just because it was supplied by the source.
    pub async fn attachment(&self, id: u64, content_url: &str) -> Result<Vec<u8>> {
        if id == 0
            || content_url.len() > 4096
            || content_url.contains('\\')
            || content_url.chars().any(char::is_control)
        {
            return Err(Failure::Destination);
        }
        let url = self.base.join(content_url).map_err(|_| Failure::Destination)?;
        let expected = format!("{}attachments/download/{id}", self.base.path());
        let suffix = url.path().strip_prefix(&expected).ok_or(Failure::Destination)?;
        if url.query().is_some()
            || (!suffix.is_empty() && (!suffix.starts_with('/') || suffix[1..].contains('/')))
            || ["%2f", "%5c", "%2e", "%25", "%00"]
                .iter()
                .any(|s| suffix.to_ascii_lowercase().contains(s))
        {
            return Err(Failure::Destination);
        }
        Ok(self.get(&url, FILE_LIMIT).await?.body)
    }

    async fn get(&self, url: &Url, limit: usize) -> Result<Response> {
        if url.origin() != self.base.origin()
            || !url.path().starts_with(self.base.path())
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            return Err(Failure::Destination);
        }
        for retry in 0..ATTEMPTS {
            let result = tokio::time::timeout(self.timeout, self.once(url, limit))
                .await
                .unwrap_or(Err(Failure::Timeout));
            let delay = match result {
                Err(Failure::RetryAfter(secs)) if secs <= 2 && retry + 1 < ATTEMPTS => Duration::from_secs(secs),
                Err(Failure::Timeout | Failure::Transport) if retry + 1 < ATTEMPTS => Duration::ZERO,
                _ => return result,
            };
            let backoff = Duration::from_millis((100_u64 << retry) + rand::random_range(1..=100_u64));
            tokio::time::sleep(delay.max(backoff)).await;
        }
        Err(Failure::Transport)
    }

    async fn once(&self, url: &Url, limit: usize) -> Result<Response> {
        // Revalidate on every request, including retries and attachment reads.
        let target = self
            .policy
            .validate_http_url_with_dns(url.as_str())
            .await
            .map_err(|_| Failure::Destination)?;
        let client =
            SelfHostedHttpClient::build_client(&self.tls, Some(&target)).map_err(|_| Failure::Configuration)?;
        let mut request = client.get(url.clone());
        match self.config.auth_type {
            Auth::ApiKey => {
                let mut key = HeaderValue::from_str(&self.config.password).map_err(|_| Failure::Configuration)?;
                key.set_sensitive(true);
                request = request.header("X-Redmine-API-Key", key);
            }
            Auth::Basic => {
                request = request.basic_auth(
                    self.config.username.as_deref().ok_or(Failure::Configuration)?,
                    Some(&self.config.password),
                );
            }
        }
        if let Some(gate) = &self.gate
            && !gate.allowed().await
        {
            return Err(Failure::Denied);
        }
        let mut response = request.send().await.map_err(network)?;
        match response.status().as_u16() {
            200 => {}
            300..=399 => return Err(Failure::Redirect),
            401 | 403 => return Err(Failure::Denied),
            404 => return Err(Failure::Missing),
            429 | 500..=599 => return Err(Failure::RetryAfter(retry_after(response.headers().get(RETRY_AFTER)))),
            _ => return Err(Failure::InvalidResponse),
        }
        let version = response
            .headers()
            .get("X-Redmine-Version")
            .and_then(|h| h.to_str().ok())
            .filter(|v| {
                !v.is_empty()
                    && v.len() <= 32
                    && v.split('.').count() >= 2
                    && v.split('.')
                        .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            })
            .map(str::to_owned);
        if response.content_length().is_some_and(|n| n > limit as u64) {
            return Err(Failure::Limit);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            if body.len().saturating_add(chunk.len()) > limit {
                return Err(Failure::Limit);
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Response { version, body })
    }

    pub(crate) async fn put_json(&self, path: &str, payload: &Value) -> Result<()> {
        let url = self.base.join(path).map_err(|_| Failure::Configuration)?;
        if url.origin() != self.base.origin()
            || !url.path().starts_with(self.base.path())
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
        {
            return Err(Failure::Destination);
        }
        let body = serde_json::to_vec(payload).map_err(|_| Failure::Configuration)?;
        if body.len() > JSON_LIMIT {
            return Err(Failure::Limit);
        }
        let target = self
            .policy
            .validate_http_url_with_dns(url.as_str())
            .await
            .map_err(|_| Failure::Destination)?;
        let client =
            SelfHostedHttpClient::build_client(&self.tls, Some(&target)).map_err(|_| Failure::Configuration)?;
        let mut request = client
            .put(url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body);
        match self.config.auth_type {
            Auth::ApiKey => {
                let mut key = HeaderValue::from_str(&self.config.password).map_err(|_| Failure::Configuration)?;
                key.set_sensitive(true);
                request = request.header("X-Redmine-API-Key", key);
            }
            Auth::Basic => {
                request = request.basic_auth(
                    self.config.username.as_deref().ok_or(Failure::Configuration)?,
                    Some(&self.config.password),
                );
            }
        }
        if let Some(gate) = &self.gate
            && !gate.allowed().await
        {
            return Err(Failure::Denied);
        }
        let response = tokio::time::timeout(self.timeout, request.send())
            .await
            .map_err(|_| Failure::Timeout)?
            .map_err(network)?;
        match response.status().as_u16() {
            200 | 204 => Ok(()),
            300..=399 => Err(Failure::Redirect),
            401 | 403 => Err(Failure::Denied),
            404 => Err(Failure::Missing),
            409 | 422 => Err(Failure::Inconsistent),
            429 | 500..=599 => Err(Failure::RetryAfter(retry_after(response.headers().get(RETRY_AFTER)))),
            _ => Err(Failure::InvalidResponse),
        }
    }
}

fn network(error: reqwest::Error) -> Failure {
    if error.is_timeout() {
        Failure::Timeout
    } else {
        Failure::Transport
    }
}

fn retry_after(value: Option<&HeaderValue>) -> u64 {
    let Some(text) = value.and_then(|h| h.to_str().ok()) else {
        return 0;
    };
    text.parse()
        .ok()
        .or_else(|| {
            httpdate::parse_http_date(text).ok().map(|when| {
                when.duration_since(SystemTime::now())
                    .unwrap_or_default()
                    .as_secs()
                    .saturating_add(1)
            })
        })
        .unwrap_or_default()
}
