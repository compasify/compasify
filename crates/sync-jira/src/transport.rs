use std::time::Duration;

use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use integration_sync::{Page, Timestamp};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::{Failure, Result, Variant, scan};

/// Not Debug. The application must bind these secrets to the approved actor,
/// exact canonical site (including the context path), project and profile.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub variant: Variant,
    pub base_url: String,
    pub username: Option<String>,
    pub token: String,
    pub project_id: i64,
}

#[async_trait::async_trait]
pub trait Gate: Send + Sync {
    async fn allowed(&self) -> bool;
}

pub struct Client {
    config: Settings,
    base: Url,
}

pub fn normalize_site(url: &str) -> Result<String> {
    if url.len() > 2048
        || !url.is_ascii()
        || url.bytes().any(|b| !b.is_ascii_graphic())
        || !url.starts_with("https://")
        || url.contains(['%', '\\', '?', '#', '@'])
        || url[8..].contains("//")
        || url.split('/').any(|s| matches!(s, "." | ".."))
    {
        return Err(Failure::Configuration);
    }
    let site = Url::parse(url).map_err(|_| Failure::Configuration)?;
    if site
        .host_str()
        .is_none_or(|host| host.is_empty() || host.ends_with('.'))
        || !site
            .path()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-._~".contains(&b))
        || url[8..].starts_with('/')
    {
        return Err(Failure::Configuration);
    }
    SsrfPolicy::strict()
        .validate_http_url(site.as_str())
        .map_err(|_| Failure::Destination)?;
    Ok(format!("{}/", site.as_str().trim_end_matches('/')))
}

impl Client {
    pub fn new(mut settings: Settings) -> Result<Self> {
        settings.base_url = normalize_site(&settings.base_url)?;
        let base = Url::parse(&settings.base_url).map_err(|_| Failure::Configuration)?;
        let host = base.host_str().ok_or(Failure::Configuration)?;
        let tenant = host.strip_suffix(".atlassian.net");
        let valid_profile = match settings.variant {
            Variant::Cloud => {
                tenant.is_some_and(|s| !s.is_empty() && !s.contains('.'))
                    && base.port().is_none()
                    && base.path() == "/"
                    && settings.username.as_deref().is_some_and(|email| {
                        email.len() <= 254
                            && email.bytes().all(|c| c.is_ascii_graphic() && c != b':')
                            && email
                                .split_once('@')
                                .is_some_and(|(u, d)| !u.is_empty() && !d.is_empty() && !d.contains('@'))
                    })
            }
            Variant::DataCenter | Variant::Server => {
                tenant.is_none() && host != "atlassian.net" && settings.username.is_none()
            }
        };
        if !valid_profile
            || settings.project_id <= 0
            || !(1..=2048).contains(&settings.token.len())
            || !settings.token.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(Failure::Configuration);
        }
        Ok(Self { config: settings, base })
    }

    pub fn settings(&self) -> &Settings {
        &self.config
    }

    /// Inclusive lower bound with overlap. Failure never exposes a partial page.
    pub async fn scan(&self, gate: &dyn Gate, since: Option<Timestamp>) -> Result<Page> {
        tokio::time::timeout(Duration::from_secs(120), scan::acquire(self, gate, &Rest, since))
            .await
            .map_err(|_| Failure::Timeout)?
    }

    pub(crate) fn endpoint(&self, route: &str, query: &[(&str, String)]) -> Result<Url> {
        let api = self.config.variant.api();
        let mut url = self
            .base
            .join(&format!("{api}/{route}"))
            .map_err(|_| Failure::Configuration)?;
        if url.origin() != self.base.origin() || !url.path().starts_with(&format!("{}{api}/", self.base.path())) {
            return Err(Failure::Destination);
        }
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        Ok(url)
    }

    fn authorized(&self, http: &reqwest::Client, url: Url) -> reqwest::RequestBuilder {
        let request = http.get(url).header(reqwest::header::ACCEPT, "application/json");
        match self.config.username.as_ref() {
            Some(email) => request.basic_auth(email, Some(&self.config.token)),
            None => request.bearer_auth(&self.config.token),
        }
    }
}

#[async_trait::async_trait]
pub(crate) trait Transport: Send + Sync {
    async fn get(&self, client: &Client, gate: &dyn Gate, url: Url, limit: usize) -> Result<Vec<u8>>;
}

struct Rest;

#[async_trait::async_trait]
impl Transport for Rest {
    async fn get(&self, client: &Client, gate: &dyn Gate, url: Url, limit: usize) -> Result<Vec<u8>> {
        let target = SsrfPolicy::strict()
            .validate_http_url_with_dns(url.as_str())
            .await
            .map_err(|_| Failure::Destination)?;
        let http = SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), Some(&target))
            .map_err(|_| Failure::Configuration)?;
        let request = client.authorized(&http, url);
        if !gate.allowed().await {
            return Err(Failure::Denied);
        }
        let mut response = request.send().await.map_err(network)?;
        match response.status().as_u16() {
            200 => (),
            401 | 403 | 404 => return Err(Failure::Denied),
            300..=399 => return Err(Failure::Destination),
            429 | 500..=599 => return Err(Failure::RetryLater),
            _ => return Err(Failure::Invalid),
        }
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
        Ok(body)
    }
}

fn network(error: reqwest::Error) -> Failure {
    if error.is_timeout() {
        Failure::Timeout
    } else {
        Failure::Transport
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_auth_is_sensitive_and_bound_to_the_profile() {
        let http = SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), None).unwrap();
        for variant in crate::tests::VARIANTS {
            let client = crate::tests::client(variant);
            let url = client.endpoint("myself", &[]).unwrap();
            let request = client.authorized(&http, url).build().unwrap();
            let header = &request.headers()[reqwest::header::AUTHORIZATION];
            assert!(header.is_sensitive());
            let expected = if variant == Variant::Cloud { "Basic " } else { "Bearer " };
            assert!(header.to_str().unwrap().starts_with(expected));
        }
    }
}
