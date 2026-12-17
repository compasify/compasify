use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use serde::de::DeserializeOwned;
use serde_json::json;
use url::Url;

use crate::wire::{Envelope, Inventory, Item};
use crate::{Failure, Gate, Namespace, Result, SITE, Settings};

pub(crate) const GROUP: &str = include_str!("group.graphql");
pub(crate) const PROJECT: &str = include_str!("project.graphql");
pub(crate) const ITEM: &str = include_str!("item.graphql");
const LIMIT: usize = 256 * 1024;

pub(crate) async fn check(gate: &dyn Gate) -> Result<()> {
    if gate.allowed().await {
        Ok(())
    } else {
        Err(Failure::Permission)
    }
}

#[async_trait::async_trait]
pub(crate) trait Source: Send + Sync {
    async fn query(&self, token: Option<&str>, document: &'static str, variable: &str) -> Result<Vec<u8>>;
}

pub(crate) struct Reader<'a> {
    pub settings: &'a Settings,
    gate: &'a dyn Gate,
    source: &'a dyn Source,
    authenticated: bool,
}

impl<'a> Reader<'a> {
    pub fn new(settings: &'a Settings, gate: &'a dyn Gate, source: &'a dyn Source, authenticated: bool) -> Self {
        Self {
            settings,
            gate,
            source,
            authenticated,
        }
    }

    async fn query<T: DeserializeOwned>(&self, document: &'static str, variable: &str) -> Result<T> {
        check(self.gate).await?;
        let token = self.authenticated.then_some(self.settings.token.as_str());
        let bytes = self.source.query(token, document, variable).await?;
        if bytes.len() > LIMIT {
            return Err(Failure::Limit);
        }
        let envelope: Envelope<Option<T>> = serde_json::from_slice(&bytes).map_err(|_| Failure::Invalid)?;
        if !envelope.errors.is_empty() {
            return Err(Failure::Invalid);
        }
        let expected = self
            .authenticated
            .then(|| format!("gid://gitlab/User/{}", self.settings.user_id));
        if envelope.data.current_user.map(|user| user.id) != expected {
            return Err(Failure::Permission);
        }
        envelope.data.row.ok_or(Failure::Permission)
    }

    pub async fn inventory(&self, namespace: &Namespace, group: bool) -> Result<Inventory> {
        self.query(if group { GROUP } else { PROJECT }, &namespace.full_path)
            .await
    }

    pub async fn item(&self, gid: &str) -> Result<Item> {
        self.query(ITEM, gid).await
    }
}

pub(crate) struct Http {
    http: reqwest::Client,
    url: Url,
}

impl Http {
    pub async fn pinned() -> Result<Self> {
        let url = Url::parse(&format!("{SITE}/api/graphql")).map_err(|_| Failure::Configuration)?;
        let target = SsrfPolicy::strict()
            .validate_http_url_with_dns(url.as_str())
            .await
            .map_err(|_| Failure::Destination)?;
        let http = SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), Some(&target))
            .map_err(|_| Failure::Configuration)?;
        Ok(Self { http, url })
    }

    fn request(&self, token: Option<&str>, document: &'static str, variable: &str) -> reqwest::RequestBuilder {
        let body = json!({"query": document, "variables": {"key": variable}});
        let request = self
            .http
            .post(self.url.clone())
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/json")
            .body(body.to_string());
        match token {
            Some(secret) => request.bearer_auth(secret),
            None => request,
        }
    }

    pub(crate) async fn mutate(&self, token: &str, payload: serde_json::Value) -> Result<()> {
        let mut response = self
            .http
            .post(self.url.clone())
            .header(ACCEPT, "application/json")
            .header(CONTENT_TYPE, "application/json")
            .bearer_auth(token)
            .body(payload.to_string())
            .send()
            .await
            .map_err(network)?;
        match response.status().as_u16() {
            200 => (),
            300..=399 => return Err(Failure::Destination),
            401 | 403 | 404 => return Err(Failure::Permission),
            429 | 500..=599 => return Err(Failure::RetryLater),
            _ => return Err(Failure::Invalid),
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            if body.len().saturating_add(chunk.len()) > LIMIT {
                return Err(Failure::Limit);
            }
            body.extend_from_slice(&chunk);
        }
        let parsed: serde_json::Value = serde_json::from_slice(&body).map_err(|_| Failure::Invalid)?;
        if parsed
            .get("errors")
            .and_then(|v| v.as_array())
            .is_some_and(|e| !e.is_empty())
        {
            return Err(Failure::Invalid);
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl Source for Http {
    async fn query(&self, token: Option<&str>, document: &'static str, variable: &str) -> Result<Vec<u8>> {
        let mut response = self.request(token, document, variable).send().await.map_err(network)?;
        match response.status().as_u16() {
            200 => (),
            300..=399 => return Err(Failure::Destination),
            401 | 403 | 404 => return Err(Failure::Permission),
            429 | 500..=599 => return Err(Failure::RetryLater),
            _ => return Err(Failure::Invalid),
        }
        if response.content_length().is_some_and(|n| n > LIMIT as u64) {
            return Err(Failure::Limit);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            if body.len().saturating_add(chunk.len()) > LIMIT {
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
    fn fixed_read_operations_never_forward_a_token_to_the_anonymous_pass() {
        let http = Http {
            http: SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), None).unwrap(),
            url: Url::parse("https://gitlab.com/api/graphql").unwrap(),
        };
        for query in [GROUP, PROJECT, ITEM] {
            assert!(query.starts_with("query "));
            assert!(!query.contains("mutation"));
            let request = http.request(Some("fixture"), query, "a").build().unwrap();
            assert!(request.headers()[reqwest::header::AUTHORIZATION].is_sensitive());
            let anonymous = http.request(None, query, "a").build().unwrap();
            assert!(!anonymous.headers().contains_key(reqwest::header::AUTHORIZATION));
            assert_eq!(anonymous.url(), &http.url);
        }
    }
}
