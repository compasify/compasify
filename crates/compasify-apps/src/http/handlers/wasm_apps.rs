//! No web/session middleware on the isolated asset routes. The application
//! host serves the RPCs only; the asset origin never fronts the application.
use crate::{actions::apps::wasm, models::User};
use base64::{Engine, engine::general_purpose::STANDARD};
use laravel::{
    abort_unless,
    http::{Next, Response, middleware},
    prelude::*,
};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

const FRAME: &str = "/apps/test-cases/frame/";
const SCRIPT: &str = "/apps/test-cases/script/";
const CSS: &str = include_str!("../../../../../resources/js/components/integrations/testCasesFrame.css");

fn canonical(raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    (url.scheme() == "https" && url.domain().is_some() && url.origin().ascii_serialization() == raw).then_some(url)
}

fn origins() -> laravel::Result<(String, String)> {
    let parent = std::env::var("APP_URL").unwrap_or_default();
    let panel = std::env::var("COMPASIFY_WASM_PANEL_ORIGIN").unwrap_or_default();
    let a = canonical(&parent).or_abort(503)?;
    let b = canonical(&panel).or_abort(503)?;
    abort_unless(a.host() != b.host(), 503)?;
    Ok((parent, panel))
}

pub fn panel_origin() -> Option<String> {
    origins().ok().map(|(_, panel)| panel)
}
const DEV_FRAME: &str = "/apps/development/frame/";

#[middleware]
pub async fn isolate(request: Request, next: Next) -> laravel::Result<Response> {
    let path = request.path();
    let asset = path.starts_with(FRAME) || path.starts_with(SCRIPT) || path.starts_with(DEV_FRAME);
    if let Ok(origin) = std::env::var("COMPASIFY_WASM_PANEL_ORIGIN")
        && !origin.is_empty()
    {
        let url = Url::parse(&origin).ok();
        if url.as_ref().and_then(Url::host_str) == Some(request.host().as_str()) {
            abort_unless(asset && request.origin() == origin, 404)?;
        }
    }
    if asset {
        let (_, panel) = origins()?;
        abort_unless(
            request.origin() == panel
                && request.uri().query().is_none()
                && !request.headers().contains_key("cookie")
                && !request.headers().contains_key("authorization"),
            404,
        )?;
    }
    Ok(next.run(request).await)
}

pub fn assets(route: &mut Router) {
    route
        .get("/apps/development/frame/{token}", development_frame)
        .middleware(laravel::http::middleware::Throttle::per_minute(30).bucket("dev-html"));
    route
        .get("/apps/test-cases/frame/{digest}", frame)
        .middleware(laravel::http::middleware::Throttle::per_minute(60).bucket("app-html"));
    route
        .get("/apps/test-cases/script/{digest}", script)
        .middleware(laravel::http::middleware::Throttle::per_minute(60).bucket("app-script"));
}

fn secured(response: Response) -> Response {
    response
        .with_header("referrer-policy", "no-referrer")
        .with_header("x-content-type-options", "nosniff")
        .with_header("cache-control", "private, no-store")
        .with_header(
            "permissions-policy",
            "camera=(), microphone=(), geolocation=(), payment=(), usb=(), clipboard-write=(), clipboard-read=()",
        )
}

fn sha(bytes: &[u8]) -> String {
    STANDARD.encode(Sha256::digest(bytes))
}

async fn development_frame(Params(token): Params<String>) -> laravel::Result<Response> {
    let (parent, _) = origins()?;
    let bytes = Box::pin(crate::actions::apps::development::asset(&token)).await?;
    let source = std::str::from_utf8(&bytes)
        .map_err(|_| laravel::abort(422))?
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    abort_unless(
        !source.to_ascii_lowercase().contains("</script") && !source.contains("<!--") && !source.contains('\0'),
        422,
    )?;
    let hash = sha(source.as_bytes());
    let csp = format!(
        "default-src 'none'; script-src 'sha256-{hash}'; connect-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors {parent}; sandbox allow-scripts"
    );
    let body = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"></head><body><main id="app"></main><script>{source}</script></body></html>"#
    );
    Ok(secured(
        Response::new(body)
            .with_header("content-type", "text/html; charset=utf-8")
            .with_header("content-security-policy", csp),
    ))
}

async fn frame(Params(digest): Params<String>) -> laravel::Result<Response> {
    let (parent, _) = origins()?;
    let bytes = Box::pin(wasm::asset(&digest)).await?;
    let js = sha(&bytes);
    let css = sha(CSS.as_bytes());
    let csp = format!(
        "default-src 'none'; script-src 'sha256-{js}'; style-src 'sha256-{css}'; connect-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors {parent}; sandbox allow-scripts allow-same-origin"
    );
    let body = format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="compasify-parent" content="{parent}"><meta name="viewport" content="width=device-width,initial-scale=1"><style>{CSS}</style><script defer integrity="sha256-{js}" src="{SCRIPT}{digest}"></script></head><body><main id="app"></main></body></html>"#
    );
    Ok(secured(
        Response::new(body)
            .with_header("content-type", "text/html; charset=utf-8")
            .with_header("content-security-policy", csp),
    ))
}

async fn script(Params(digest): Params<String>) -> laravel::Result<Response> {
    let bytes = Box::pin(wasm::asset(&digest)).await?;
    Ok(secured(
        Response::new(bytes)
            .with_header("content-type", "text/javascript; charset=utf-8")
            .with_header("cross-origin-resource-policy", "same-origin")
            .with_header("content-security-policy", "default-src 'none'; frame-ancestors 'none'"),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    issue_id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestId {
    request_id: i64,
}

fn parent_channel(request: &Request) -> laravel::Result<String> {
    let (parent, panel) = origins()?;
    abort_unless(
        request.origin() == parent
            && request.header("origin") == Some(parent.as_str())
            && request.headers().get_all("origin").iter().count() == 1
            && request.header("content-type").is_some_and(|v| {
                v.split(';')
                    .next()
                    .is_some_and(|s| s.trim().eq_ignore_ascii_case("application/json"))
            }),
        403,
    )?;
    Ok(panel)
}

pub async fn open(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    if !wasm::any_enabled() {
        return Ok(Json(Value::Null));
    }
    let panel = parent_channel(&request)?;
    let selected = serde_json::from_value::<Selection>(request.json::<Value>()?).map_err(|_| laravel::abort(422))?;
    Ok(Json(Box::pin(wasm::open(&user, selected.issue_id, &panel)).await?))
}

pub async fn invoke(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Json<Value>> {
    parent_channel(&request)?;
    Ok(Json(Box::pin(wasm::invoke(&user, request.json::<Value>()?)).await?))
}

pub async fn probe(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let parent = std::env::var("APP_URL").unwrap_or_default();
    abort_unless(
        canonical(&parent).is_some()
            && request.origin() == parent
            && request.header("origin") == Some(parent.as_str())
            && request.headers().get_all("origin").iter().count() == 1
            && request.header("content-type").is_some_and(|v| {
                v.split(';')
                    .next()
                    .is_some_and(|s| s.trim().eq_ignore_ascii_case("application/json"))
            }),
        403,
    )?;
    let result = Box::pin(crate::actions::apps::egress::probe(&user, request.json::<Value>()?)).await?;
    Ok(secured(Json(result).into_response()))
}

pub async fn retention(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let selected = serde_json::from_value::<RequestId>(request.json::<Value>()?).map_err(|_| laravel::abort(422))?;
    let value = Box::pin(wasm::retention(&user, selected.request_id)).await?;
    Ok(secured(Json(value).into_response()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_canonical_https_origins() {
        assert!(canonical("https://panels.example.org").is_some());
        for origin in [
            "http://panels.example.org",
            "https://panels.example.org/path",
            "https://user@panel.example.org",
            "null",
        ] {
            assert!(canonical(origin).is_none());
        }
    }
}
