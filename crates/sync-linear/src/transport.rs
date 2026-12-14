use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::wire::{Data, Id};
use crate::{Client, Failure, Gate, Result};

const ENDPOINT: &str = "https://api.linear.app/graphql";
const QUERY: &str = include_str!("inventory.graphql");
const MAX_RESPONSE: usize = 4 * 1024 * 1024;

#[async_trait::async_trait]
pub(crate) trait Transport: Send + Sync {
    async fn send(&self, client: &Client, gate: &dyn Gate, payload: Vec<u8>) -> Result<Vec<u8>>;
}

pub(crate) struct GraphQl;

fn request(http: &reqwest::Client, client: &Client, body: Vec<u8>) -> reqwest::RequestBuilder {
    http.post(ENDPOINT)
        .header(ACCEPT, "application/json")
        .header(CONTENT_TYPE, "application/json")
        .header(AUTHORIZATION, client.key.clone())
        .body(body)
}

fn network(error: reqwest::Error) -> Failure {
    if error.is_timeout() {
        Failure::Timeout
    } else {
        Failure::Transport
    }
}

fn status(code: u16) -> Result<()> {
    match code {
        200 | 400 => Ok(()), // Inspect GraphQL errors on both, never accept data from 400.
        401 | 403 | 404 => Err(Failure::Denied),
        300..=399 => Err(Failure::Destination),
        408 => Err(Failure::Timeout),
        429 | 500..=599 => Err(Failure::RetryLater),
        _ => Err(Failure::Invalid),
    }
}

#[async_trait::async_trait]
impl Transport for GraphQl {
    async fn send(&self, client: &Client, gate: &dyn Gate, payload: Vec<u8>) -> Result<Vec<u8>> {
        let target = SsrfPolicy::strict()
            .validate_http_url_with_dns(ENDPOINT)
            .await
            .map_err(|_| Failure::Destination)?;
        let http = SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), Some(&target))
            .map_err(|_| Failure::Configuration)?;
        let request = request(&http, client, payload);
        if !gate.allowed().await {
            return Err(Failure::Denied);
        }
        let mut response = request.send().await.map_err(network)?;
        let code = response.status().as_u16();
        status(code)?;
        if response.content_length().is_some_and(|n| n > MAX_RESPONSE as u64) {
            return Err(Failure::Limit);
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            if body.len().saturating_add(chunk.len()) > MAX_RESPONSE {
                return Err(Failure::Limit);
            }
            body.extend_from_slice(&chunk);
        }
        if code == 400 {
            check_errors(&body)?;
            return Err(Failure::Invalid);
        }
        Ok(body)
    }
}

fn check_errors(bytes: &[u8]) -> Result<()> {
    // Inspect errors before decoding possibly partial, typed data.
    #[derive(Deserialize)]
    struct Errors {
        #[serde(default)]
        errors: Vec<Value>,
    }

    let errors: Errors = serde_json::from_slice(bytes).map_err(|_| Failure::Invalid)?;
    if errors.errors.is_empty() {
        return Ok(());
    }
    if errors.errors.iter().any(|e| {
        matches!(
            e["extensions"]["code"].as_str(),
            Some("FORBIDDEN" | "UNAUTHENTICATED" | "AUTHENTICATION_ERROR" | "AUTHORIZATION_ERROR")
        )
    }) {
        return Err(Failure::Denied);
    }
    if errors.errors.iter().any(|e| e["extensions"]["code"] == "RATELIMITED") {
        return Err(Failure::RetryLater);
    }
    Err(Failure::Invalid)
}

#[derive(Default)]
pub(crate) struct Budget {
    requests: usize,
    bytes: usize,
}

impl Budget {
    pub async fn query(
        &mut self,
        client: &Client,
        gate: &dyn Gate,
        transport: &dyn Transport,
        team: Id,
        cursor: Option<&str>,
    ) -> Result<Data> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Envelope {
            data: Data,
            #[serde(default, rename = "errors")]
            _errors: Vec<Value>,
        }

        self.requests += 1;
        if self.requests > 512 {
            return Err(Failure::Limit);
        }
        if !gate.allowed().await {
            return Err(Failure::Denied);
        }
        let payload = json!({"query": QUERY, "variables": {"team": team.to_string(), "after": cursor}});
        let response = transport.send(client, gate, payload.to_string().into_bytes()).await?;
        self.bytes = self.bytes.saturating_add(response.len());
        if self.bytes > 32 * 1024 * 1024 || response.len() > MAX_RESPONSE {
            return Err(Failure::Limit);
        }
        check_errors(&response)?;
        let envelope: Envelope = serde_json::from_slice(&response).map_err(|_| Failure::Invalid)?;
        Ok(envelope.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_fixed_graphql_endpoint_gets_a_sensitive_personal_key() {
        let http = SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), None).unwrap();
        let client = crate::tests::client();
        let request = request(&http, &client, vec![]).build().unwrap();
        assert_eq!(request.url().as_str(), "https://api.linear.app/graphql");
        assert_eq!(request.method(), reqwest::Method::POST);
        assert!(request.headers()[AUTHORIZATION].is_sensitive());
        assert_eq!(request.headers()[AUTHORIZATION], client.key);
        assert!(QUERY.starts_with("query "));
        assert!(!QUERY.contains("mutation"));
        assert!(!QUERY.contains("url"));
    }

    #[test]
    fn never_accept_redirects_or_partial_http_results() {
        assert_eq!(status(302), Err(Failure::Destination));
        assert_eq!(status(206), Err(Failure::Invalid));
        assert_eq!(status(403), Err(Failure::Denied));
        assert_eq!(status(429), Err(Failure::RetryLater));
        assert_eq!(status(503), Err(Failure::RetryLater));
    }
}
