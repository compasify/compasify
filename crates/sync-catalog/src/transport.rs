//! Fixed HTTPS origins. Credentials are never URL parameters. A reader
//! binds one origin, account, response budget and local gate for both scans.
use crate::{Failure, Gate, Result, json};
use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use serde::de::DeserializeOwned;
use serde_json::{Value, json as object};
use std::collections::BTreeSet;
use url::Url;

const PER_RESPONSE: usize = 4 * 1024 * 1024;
const TOTAL: usize = 32 * 1024 * 1024;
const REQUESTS: usize = 512;

/// Intentionally not serializable or printable.
pub struct Site {
    origin: Url,
    root: &'static str,
    headers: HeaderMap,
    basic: Option<(String, String)>,
}

fn hosted(host: &str, suffix: &str) -> bool {
    host.strip_suffix(suffix).is_some_and(|label| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && !label.starts_with("xn--")
            && label
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    })
}

fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 4096 && s.trim() == s && s.bytes().all(|c| c.is_ascii_graphic() || c == b' ')
}

impl Site {
    pub fn new(origin: &str) -> Result<Self> {
        let url = Url::parse(origin).map_err(|_| Failure::Destination)?;
        let host = url.host_str().ok_or(Failure::Destination)?;
        let expected = format!("https://{host}");
        if origin != expected && origin != format!("{expected}/") {
            return Err(Failure::Destination);
        }
        let root = match host {
            "api.trello.com" => "/1/",
            "app.asana.com" => "/api/1.0/",
            "api.clickup.com" | "api.plane.so" => "/api/v2/",
            "api.monday.com" => "/v2",
            _ if hosted(host, ".youtrack.cloud") => "/api/",
            _ if hosted(host, ".openproject.com") => "/api/v3/",
            _ => return Err(Failure::Destination),
        };
        Ok(Self {
            origin: url,
            root,
            headers: HeaderMap::new(),
            basic: None,
        })
    }

    pub fn header(mut self, name: &'static str, value: &str) -> Result<Self> {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| Failure::Configuration)?;
        if !matches!(
            name.as_str(),
            "authorization" | "x-api-key" | "api-version" | "private-token"
        ) || !plain(value)
            || self.headers.contains_key(&name)
        {
            return Err(Failure::Configuration);
        }
        let mut header = HeaderValue::from_str(value).map_err(|_| Failure::Configuration)?;
        header.set_sensitive(true);
        self.headers.insert(name, header);
        Ok(self)
    }

    pub fn basic(mut self, user: &str, token: &str) -> Result<Self> {
        if !plain(user) || user.contains(':') || !plain(token) || self.basic.is_some() {
            return Err(Failure::Configuration);
        }
        self.basic = Some((user.to_owned(), token.to_owned()));
        Ok(self)
    }

    fn verify(&self) -> Result<()> {
        let monday = self.root == "/v2";
        let openproject = self.root == "/api/v3/";
        if monday != self.headers.contains_key("api-version")
            || openproject != self.basic.is_some()
            || self.headers.contains_key(AUTHORIZATION) == openproject
            || self.headers.len() != usize::from(!openproject) + usize::from(monday)
        {
            return Err(Failure::Configuration);
        }
        Ok(())
    }

    fn destination(&self, path: &str, params: &[(&str, &str)], graphql: bool) -> Result<Url> {
        let monday = self.root == "/v2";
        if monday != graphql
            || (monday && path != "/v2")
            || !path.starts_with(self.root)
            || path.len() > 2048
            || path.contains("//")
            || path.split('/').any(|s| matches!(s, "." | ".."))
            || !path.bytes().all(|c| c.is_ascii_alphanumeric() || b"/-._~".contains(&c))
        {
            return Err(Failure::Destination);
        }
        let mut url = self.origin.clone();
        url.set_path(path);
        let mut keys = BTreeSet::new();
        for &(key, value) in params {
            if !plain(key)
                || !keys.insert(key.to_ascii_lowercase())
                || value.len() > 8192
                || value.chars().any(char::is_control)
                || matches!(
                    key.to_ascii_lowercase().as_str(),
                    "token" | "key" | "access_token" | "api_key" | "authorization"
                )
            {
                return Err(Failure::Configuration);
            }
            url.query_pairs_mut().append_pair(key, value);
        }
        if url.as_str().len() > 16_384 {
            return Err(Failure::Limit);
        }
        Ok(url)
    }
}

pub struct Reader<'a> {
    site: Site,
    gate: &'a dyn Gate,
    requests: usize,
    received: usize,
    #[cfg(test)]
    pub(crate) script: Option<std::collections::VecDeque<Value>>,
}

fn status(code: u16) -> Result<()> {
    Err(match code {
        200 => return Ok(()),
        401 | 403 | 404 => Failure::Permission,
        408 => Failure::Timeout,
        429 | 500..=599 => Failure::RetryLater,
        300..=399 => Failure::Destination,
        _ => Failure::Invalid,
    })
}

fn network(e: reqwest::Error) -> Failure {
    if e.is_timeout() {
        Failure::Timeout
    } else {
        Failure::Transport
    }
}

impl<'a> Reader<'a> {
    pub(crate) fn new(site: Site, gate: &'a dyn Gate) -> Result<Self> {
        site.verify()?;
        Ok(Self {
            site,
            gate,
            requests: 0,
            received: 0,
            #[cfg(test)]
            script: None,
        })
    }

    pub(crate) async fn check(&self) -> Result<()> {
        if self.gate.allowed().await {
            Ok(())
        } else {
            Err(Failure::Permission)
        }
    }

    pub async fn get<T: DeserializeOwned>(&mut self, path: &str, query: &[(&str, &str)]) -> Result<T> {
        let data = self.read(path, query, None).await?;
        serde_json::from_value(data).map_err(|_| Failure::Invalid)
    }

    pub async fn graphql<T: DeserializeOwned>(&mut self, path: &str, doc: &'static str, variables: Value) -> Result<T> {
        // The only POST is a literal, named monday.com read document. IDs,
        // cursors and filters are variables, not interpolated query strings.
        if !doc.trim_start().starts_with("query ")
            || !variables.is_object()
            || doc
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|t| matches!(t, "mutation" | "subscription"))
        {
            return Err(Failure::Configuration);
        }
        let body = object!({"query":doc,"variables":variables});
        let envelope = self.read(path, &[], Some(body)).await?;
        let mut fields = envelope.as_object().cloned().ok_or(Failure::Invalid)?;
        if fields
            .get("errors")
            .is_some_and(|e| !e.as_array().is_some_and(Vec::is_empty))
        {
            return Err(Failure::Invalid);
        }
        if fields
            .keys()
            .any(|k| !matches!(k.as_str(), "data" | "errors" | "extensions"))
        {
            return Err(Failure::Invalid);
        }
        let data = fields
            .remove("data")
            .filter(|d| d.is_object())
            .ok_or(Failure::Invalid)?;
        serde_json::from_value(data).map_err(|_| Failure::Invalid)
    }

    async fn read(&mut self, path: &str, query: &[(&str, &str)], body: Option<Value>) -> Result<Value> {
        self.requests += 1;
        if self.requests > REQUESTS {
            return Err(Failure::Limit);
        }
        let url = self.site.destination(path, query, body.is_some())?;
        self.check().await?;
        #[cfg(test)]
        if let Some(script) = &mut self.script {
            let reply = script.pop_front().ok_or(Failure::Inconsistent)?;
            if reply["path"] != path {
                return Err(Failure::Inconsistent);
            }
            if let Some(ref body) = body {
                if reply["variables"] != body["variables"] {
                    return Err(Failure::Inconsistent);
                }
            } else {
                let params: serde_json::Map<String, Value> =
                    query.iter().map(|(k, v)| (k.to_string(), Value::from(*v))).collect();
                if !(params.is_empty() && reply.get("query").is_none()) && reply["query"] != Value::Object(params) {
                    return Err(Failure::Inconsistent);
                }
            }
            status(
                reply
                    .get("status")
                    .map_or(200, |v| v.as_u64().and_then(|n| n.try_into().ok()).unwrap_or(0)),
            )?;
            let response = reply.get("body").ok_or(Failure::Invalid)?;
            return self.consume(&serde_json::to_vec(response).map_err(|_| Failure::Invalid)?);
        }
        let data = self.fetch(url, body).await?;
        self.consume(&data)
    }

    fn consume(&mut self, bytes: &[u8]) -> Result<Value> {
        self.received = self.received.saturating_add(bytes.len());
        if self.received > TOTAL || bytes.len() > PER_RESPONSE {
            return Err(Failure::Limit);
        }
        json::decode(bytes)
    }

    async fn fetch(&self, url: Url, body: Option<Value>) -> Result<Vec<u8>> {
        let target = SsrfPolicy::strict()
            .validate_http_url_with_dns(self.site.origin.as_str())
            .await
            .map_err(|_| Failure::Destination)?;
        let http = SelfHostedHttpClient::build_client(&SelfHostedTlsConfig::default(), Some(&target))
            .map_err(|_| Failure::Configuration)?;
        let mut request = match body {
            None => http.get(url),
            Some(data) => {
                let data = serde_json::to_vec(&data).map_err(|_| Failure::Invalid)?;
                if data.len() > 128 * 1024 {
                    return Err(Failure::Limit);
                }
                http.post(url).header(CONTENT_TYPE, "application/json").body(data)
            }
        }
        .headers(self.site.headers.clone())
        .header(ACCEPT, "application/json, application/hal+json");
        if let Some((user, token)) = &self.site.basic {
            request = request.basic_auth(user, Some(token));
        }
        self.check().await?;
        let mut response = request.send().await.map_err(network)?;
        status(response.status().as_u16())?;
        let kind = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|s| s.to_str().ok())
            .and_then(|s| s.split(';').next())
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !matches!(
            kind.as_str(),
            "application/json" | "application/hal+json" | "application/graphql-response+json"
        ) {
            return Err(Failure::Invalid);
        }
        let limit = PER_RESPONSE.min(TOTAL.saturating_sub(self.received));
        if response.content_length().is_some_and(|n| n > limit as u64) {
            return Err(Failure::Limit);
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(network)? {
            if data.len().saturating_add(chunk.len()) > limit {
                return Err(Failure::Limit);
            }
            data.extend_from_slice(&chunk);
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Access(bool);
    #[async_trait::async_trait]
    impl Gate for Access {
        async fn allowed(&self) -> bool {
            self.0
        }
    }

    fn site() -> Site {
        Site::new("https://app.asana.com")
            .unwrap()
            .header("Authorization", "Bearer synthetic")
            .unwrap()
    }

    #[test]
    fn origins_paths_and_headers_are_profile_specific() {
        for origin in [
            "https://example.org",
            "http://app.asana.com",
            "https://api.trello.com/x",
            "https://a.b.youtrack.cloud",
        ] {
            assert!(Site::new(origin).is_err());
        }
        assert!(
            Site::new("https://team.openproject.com")
                .unwrap()
                .basic("apikey", "fixture")
                .unwrap()
                .verify()
                .is_ok()
        );
        assert!(site().header("Host", "unknown").is_err());
        assert!(site().header("authorization", "duplicate").is_err());
        assert!(site().destination("/api/1.0/tasks", &[("limit", "1")], false).is_ok());
        assert!(
            site()
                .destination("/api/1.0/tasks", &[("token", "omitted")], false)
                .is_err()
        );
        assert!(site().destination("/api/1.0/tasks", &[], true).is_err());
        assert!(site().destination("/api/v2/tasks", &[], false).is_err());
    }

    #[tokio::test]
    async fn denied_and_exhausted_reads_do_not_consume_a_page() {
        let mut reader = Reader::new(site(), &Access(false)).unwrap();
        reader.script = Some(Default::default());
        assert_eq!(
            reader.get::<Value>("/api/1.0/tasks", &[]).await,
            Err(Failure::Permission)
        );
        reader.requests = REQUESTS;
        assert_eq!(reader.get::<Value>("/api/1.0/tasks", &[]).await, Err(Failure::Limit));
        reader.received = TOTAL;
        assert_eq!(reader.consume(b"{}"), Err(Failure::Limit));
    }

    #[test]
    fn statuses_do_not_infer_deletion_or_retry_partial_content() {
        for code in [401, 403, 404] {
            assert_eq!(status(code), Err(Failure::Permission));
        }
        for code in [429, 503] {
            assert_eq!(status(code), Err(Failure::RetryLater));
        }
        assert_eq!(status(302), Err(Failure::Destination));
        assert_eq!(status(206), Err(Failure::Invalid));
    }
}
