//! Administrative uploads only. Never interpret a URL or a command from the
//! manifest, or follow a redirect carrying a System Admin credential.
use super::{Result, cpk, wasm_manifest};
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{Client, Url};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Duration};

const RECEIPT_LIMIT: usize = 16 * 1024;
const REVIEW: &str = "/admin/system-apps";

pub(super) struct Options {
    origin: Url,
    token: String,
    file: Option<PathBuf>,
    pub organization: Option<i64>,
    pub once: bool,
    pub reset: bool,
}

fn origin(value: &str) -> Result<Url> {
    let bad = "use an HTTPS server origin, or HTTP on localhost, 127.0.0.1 or [::1]";
    let url = Url::parse(value).map_err(|_| bad)?;
    let authority = value.split_once("://").ok_or(bad)?.1;
    if authority.is_empty()
        || authority
            .strip_suffix('/')
            .unwrap_or(authority)
            .contains(['/', '\\', '@', '?', '#', '%'])
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
        || url.host().is_none()
        || url.port() == Some(0)
        || url.path() != "/"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !(url.scheme() == "https"
            || url.scheme() == "http" && matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost")))
    {
        return Err(bad.into());
    }
    Ok(url)
}

impl Options {
    pub fn parse(args: &[&str], dev: bool) -> Result<Self> {
        let mut server = None;
        let mut token = None;
        let mut organization = None;
        let mut file = None;
        let (mut once, mut reset) = (false, false);
        let mut args = args.iter().copied();
        while let Some(flag) = args.next() {
            let mut value = || {
                args.next()
                    .filter(|s| !s.is_empty() && !s.starts_with("--"))
                    .ok_or("missing option value")
            };
            match flag {
                "--server" if server.is_none() => server = Some(origin(value()?)?),
                "--token" if token.is_none() => token = Some(value()?.to_owned()),
                "--organization" if dev && organization.is_none() => {
                    organization = Some(
                        value()?
                            .parse::<i64>()
                            .ok()
                            .filter(|i| *i > 0)
                            .ok_or("expected positive --organization ID")?,
                    );
                }
                "--file" if !dev && file.is_none() => file = Some(PathBuf::from(value()?)),
                "--once" if dev && !once => once = true,
                "--reset-data" if dev && !reset => reset = true,
                _ => return Err("unexpected or duplicate upload option".into()),
            }
        }
        if dev && organization.is_none() {
            return Err("choose a single --organization ID for development".into());
        }
        let origin = server.ok_or("missing explicit --server origin")?;
        let token = token
            .or_else(|| std::env::var("COMPASIFY_TOKEN").ok())
            .filter(|s| (1..=4096).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_graphic()))
            .ok_or("set COMPASIFY_TOKEN to a System Admin token for this server")?;
        Ok(Self {
            origin,
            token,
            file,
            organization,
            once,
            reset,
        })
    }

    fn client(&self) -> Result<Client> {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut builder = Client::builder()
            .tls_backend_rustls()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .no_proxy()
            .timeout(Duration::from_secs(45));
        if self.origin.scheme() == "http" && self.origin.host_str() == Some("localhost") {
            builder = builder.resolve(
                "localhost",
                ([127, 0, 0, 1], self.origin.port_or_known_default().unwrap_or(80)).into(),
            );
        }
        Ok(builder.build().map_err(|_| "cannot initialize secure upload client")?)
    }

    pub async fn send(&self, bytes: &[u8], app: &str, version: &str, reset: bool) -> Result<()> {
        let mut url = self.origin.clone();
        let cpk = STANDARD.encode(bytes);
        let body = if let Some(id) = self.organization {
            url.set_path("/api/v1/system/apps/dev");
            json!({"organization_id":id,"cpk":cpk,"version":version,"reset_data":reset})
        } else {
            url.set_path("/api/v1/system/apps/publish");
            json!({"cpk":cpk})
        };
        let mut response = self
            .client()?
            .post(url)
            .bearer_auth(&self.token)
            .header(reqwest::header::ACCEPT, "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|_| "upload failed; check server and TLS configuration")?;
        if !response.status().is_success() {
            return Err(format!("server declined upload (HTTP {})", response.status().as_u16()).into());
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| "invalid server response")? {
            if chunk.len() > RECEIPT_LIMIT - data.len() {
                return Err("upload receipt too large".into());
            }
            data.extend_from_slice(&chunk);
        }
        let digest = format!("sha256:{}", cpk::digest(bytes));
        let receipt: Value = serde_json::from_slice(&data).map_err(|_| "invalid upload receipt")?;
        let state = self.check(&receipt, app, version, &digest)?;
        println!(
            "{app}@{version} {digest} {state} {}{REVIEW}",
            self.origin.origin().ascii_serialization()
        );
        Ok(())
    }

    fn check<'a>(&self, receipt: &'a Value, app: &str, version: &str, digest: &str) -> Result<&'a str> {
        let state = receipt["state"].as_str().unwrap_or_default();
        let accepted = if self.organization.is_some() {
            state == "dev"
        } else {
            matches!(state, "pending" | "scanned" | "approved")
        };
        if !accepted
            || receipt["ok"] != true
            || receipt["review_url"] != REVIEW
            || receipt["digest"] != digest
            || receipt["app"] != app
            || receipt["version"] != version
        {
            return Err("upload receipt does not match this package and operation".into());
        }
        Ok(state)
    }
}

pub(super) async fn publish(args: &[&str]) -> Result<()> {
    let options = Options::parse(args, false)?;
    let source = options.file.is_none().then(wasm_manifest).transpose()?;
    let file = match &source {
        Some(app) => PathBuf::from(format!("dist/{}-{}.cpk", app.id, app.version)),
        None => options.file.clone().ok_or("missing --file")?,
    };
    if file.extension().and_then(|e| e.to_str()) != Some("cpk") {
        return Err("expected a signed .cpk".into());
    }
    let bytes = cpk::read_file(&file)?;
    let package = cpk::verify(&bytes).map_err(|_| "publish requires a verified signed CPK1 release package")?;
    if source.is_some_and(|m| m != package.manifest) {
        return Err("signed package does not match the local manifest".into());
    }
    options
        .send(&bytes, &package.manifest.id, &package.manifest.version, false)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_requires_explicit_origins_and_specific_operations() {
        for url in ["http://localhost:8181", "http://[::1]:80", "https://example.com/"] {
            assert!(origin(url).is_ok());
        }
        for url in [
            "file://localhost",
            "http://example.com",
            "https://example.com/admin",
            "https://user@example.com",
            "https://example.com?org=3",
        ] {
            assert!(origin(url).is_err());
        }
        let mut args = vec!["--server", "http://127.0.0.1", "--token", "fake"];
        assert!(Options::parse(&args, false).is_ok());
        assert!(Options::parse(&args, true).is_err());
        args.extend(["--organization", "8", "--reset-data", "--once"]);
        assert!(Options::parse(&args, true).is_ok());
        assert!(Options::parse(&args, false).is_err());
        args.push("--once");
        assert!(Options::parse(&args, true).is_err());
    }

    #[test]
    fn receipt_cannot_change_origin_or_cross_dev_release_boundary() {
        let args = [
            "--server",
            "https://example.com",
            "--token",
            "fixture",
            "--organization",
            "1",
        ];
        let dev = Options::parse(&args, true).unwrap();
        let release = Options::parse(&args[..4], false).unwrap();
        let mut proof =
            json!({"ok":true,"app":"example","version":"1.0.0","digest":"d","state":"pending","review_url":REVIEW});
        assert!(release.check(&proof, "example", "1.0.0", "d").is_ok());
        assert!(dev.check(&proof, "example", "1.0.0", "d").is_err());
        assert!(release.check(&proof, "example", "1.0.0", "different").is_err());
        proof["state"] = json!("dev");
        assert!(dev.check(&proof, "example", "1.0.0", "d").is_ok());
        assert!(release.check(&proof, "example", "1.0.0", "d").is_err());
        proof["review_url"] = json!("https://example.net");
        assert!(dev.check(&proof, "example", "1.0.0", "d").is_err());
    }
}
