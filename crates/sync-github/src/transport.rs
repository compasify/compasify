use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use reqwest::header::{ACCEPT, CONTENT_TYPE, USER_AGENT};

use crate::{Client, Failure, Gate, Result};

const ENDPOINT: &str = "https://api.github.com/graphql";

#[async_trait::async_trait]
pub(crate) trait Transport: Send + Sync {
    async fn query(&self, client: &Client, gate: &dyn Gate, body: Vec<u8>, limit: usize) -> Result<Vec<u8>>;
}

pub(crate) struct GitHub;

fn request(client: &Client, http: &reqwest::Client, body: Vec<u8>) -> reqwest::RequestBuilder {
    // POST is GraphQL's query transport. Only static read operations in scan.rs
    // can reach here. No URL, query document or redirect from the wire is followed.
    http.post(ENDPOINT)
        .header(USER_AGENT, "Compasify-Sync-GitHub/0.1")
        .header(ACCEPT, "application/json")
        .header(CONTENT_TYPE, "application/json")
        .header("X-Github-Next-Global-ID", "1")
        .bearer_auth(&client.0.token)
        .body(body)
}

fn status(code: u16, limited: bool) -> Result<()> {
    match code {
        200 => Ok(()),
        403 if limited => Err(Failure::RetryLater),
        401 | 403 | 404 => Err(Failure::Denied),
        300..=399 => Err(Failure::Destination),
        429 | 500..=599 => Err(Failure::RetryLater),
        _ => Err(Failure::Invalid),
    }
}

#[async_trait::async_trait]
impl Transport for GitHub {
    async fn query(&self, client: &Client, gate: &dyn Gate, body: Vec<u8>, limit: usize) -> Result<Vec<u8>> {
        let target = SsrfPolicy::strict()
            .validate_http_url_with_dns(ENDPOINT)
            .await
            .map_err(|_| Failure::Destination)?;
        let http = SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), Some(&target))
            .map_err(|_| Failure::Configuration)?;
        let request = request(client, &http, body);
        if !gate.allowed().await {
            return Err(Failure::Denied);
        }
        let mut response = request.send().await.map_err(network)?;
        let headers = response.headers();
        status(
            response.status().as_u16(),
            headers.contains_key("retry-after") || headers.get("x-ratelimit-remaining").is_some_and(|n| n == "0"),
        )?;
        if response.content_length().is_some_and(|n| n > limit as u64) {
            return Err(Failure::Limit);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            if chunk.len() > limit - bytes.len() {
                return Err(Failure::Limit);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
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
    fn no_user_endpoint_or_redirect_and_no_cleartext_auth_in_debug() {
        let client = crate::tests::client();
        let http = SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), None).unwrap();
        let req = request(&client, &http, vec![]).build().unwrap();
        assert_eq!(req.url().as_str(), ENDPOINT);
        assert!(req.headers()[reqwest::header::AUTHORIZATION].is_sensitive());
        assert_eq!(status(307, false), Err(Failure::Destination));
        assert_eq!(status(403, false), Err(Failure::Denied));
        assert_eq!(status(403, true), Err(Failure::RetryLater));
        assert_eq!(status(429, false), Err(Failure::RetryLater));
    }
}
