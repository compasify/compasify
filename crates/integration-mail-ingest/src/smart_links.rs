use std::collections::HashMap;

use integration_sdk::{SdkError, SdkResult, SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use url::Url;

use crate::mime::decode_basic_html_entities;
use crate::types::{SmartLinkKind, SmartLinkMetadata};

const MAX_SMART_LINK_BODY_BYTES: usize = 256 * 1024;

/// Classifies a URL into a known provider [`SmartLinkKind`] (`Confluence`, `GitLabMr`, `GitHubPr`,
/// `Figma`, `Grafana`, `Sentry`, or `Generic`).
pub fn classify_smart_link(raw_url: &str) -> SmartLinkKind {
    let Ok(parsed) = Url::parse(raw_url.trim()) else {
        return SmartLinkKind::Generic;
    };
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let path = parsed.path().to_ascii_lowercase();
    let query = parsed.query().unwrap_or("").to_ascii_lowercase();

    if path.contains("/-/merge_requests/") {
        return SmartLinkKind::GitLabMr;
    }

    if (host == "github.com" || host.ends_with(".github.com") || host.contains("github")) && is_github_pr_path(&path) {
        return SmartLinkKind::GitHubPr;
    }

    if host == "figma.com" || host.ends_with(".figma.com") {
        return SmartLinkKind::Figma;
    }

    if host == "sentry.io"
        || host.ends_with(".sentry.io")
        || host.contains("sentry")
        || (path.contains("/organizations/") && path.contains("/issues/"))
    {
        return SmartLinkKind::Sentry;
    }

    if host.contains("confluence")
        || (host.ends_with(".atlassian.net") && path.starts_with("/wiki"))
        || path.contains("/pages/viewpage.action")
        || path.starts_with("/wiki/spaces/")
        || path.starts_with("/wiki/display/")
    {
        return SmartLinkKind::Confluence;
    }

    if host.contains("grafana")
        || path.starts_with("/grafana/")
        || (path.starts_with("/d/") && (query.contains("orgid=") || query.contains("viewpanel=")))
    {
        return SmartLinkKind::Grafana;
    }

    SmartLinkKind::Generic
}

fn is_github_pr_path(path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    segments.len() >= 4
        && segments[2] == "pull"
        && !segments[3].is_empty()
        && segments[3].chars().all(|c| c.is_ascii_digit())
}

/// Resolves a Smart Link URL by enforcing `http`/`https` scheme + [`SsrfPolicy::validate_http_url_with_dns`],
/// fetching up to 256 KB via [`SelfHostedHttpClient`], and extracting OpenGraph `<meta property="og:*">`
/// and `<title>` metadata.
pub async fn resolve_smart_link(
    raw_url: &str,
    ssrf: &SsrfPolicy,
    tls: &SelfHostedTlsConfig,
) -> SdkResult<SmartLinkMetadata> {
    let validated = ssrf.validate_http_url_with_dns(raw_url).await?;
    let client = SelfHostedHttpClient::build_client(tls, Some(&validated))?;
    let kind = classify_smart_link(&validated.url);

    let mut resp = client
        .get(&validated.url)
        .header(
            reqwest::header::ACCEPT,
            "text/html,application/xhtml+xml;q=0.9,*/*;q=0.8",
        )
        .header(reqwest::header::USER_AGENT, "Compasify-SmartLink/1.0")
        .send()
        .await
        .map_err(|err| SdkError::Transport(format!("Smart Link fetch failed for '{}': {err}", validated.url)))?;

    if !resp.status().is_success() {
        return Err(SdkError::Transport(format!(
            "Smart Link target '{}' returned HTTP {}",
            validated.url,
            resp.status().as_u16()
        )));
    }

    let mut buf = Vec::with_capacity(16 * 1024);
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|err| SdkError::Transport(format!("Smart Link body read failed: {err}")))?
    {
        let remaining = MAX_SMART_LINK_BODY_BYTES.saturating_sub(buf.len());
        if remaining == 0 {
            break;
        }
        let take = chunk.len().min(remaining);
        buf.extend_from_slice(&chunk[..take]);
        if buf.len() >= MAX_SMART_LINK_BODY_BYTES {
            break;
        }
    }

    let html = String::from_utf8_lossy(&buf);
    Ok(extract_smart_link_metadata(&validated.url, kind, &html))
}

/// Extracts OpenGraph (`og:title`, `og:description`, `og:site_name`, `og:image`), `<title>`,
/// and `<link rel="icon">` metadata from an HTML document string.
pub fn extract_smart_link_metadata(url: &str, kind: SmartLinkKind, html: &str) -> SmartLinkMetadata {
    let base_url = Url::parse(url).ok();
    let mut og_title: Option<String> = None;
    let mut og_description: Option<String> = None;
    let mut og_site_name: Option<String> = None;
    let mut og_image: Option<String> = None;
    let mut meta_description: Option<String> = None;
    let mut twitter_title: Option<String> = None;
    let mut twitter_description: Option<String> = None;
    let mut icon_url: Option<String> = None;

    for tag in iter_html_tags(html) {
        let lower_tag = tag.to_ascii_lowercase();
        if lower_tag.starts_with("meta ") || lower_tag.starts_with("meta\t") || lower_tag.starts_with("meta\n") {
            let attrs = parse_html_tag_attrs(tag);
            let content = attrs
                .get("content")
                .map(|s| decode_basic_html_entities(s).trim().to_owned())
                .filter(|s| !s.is_empty());
            let Some(content) = content else {
                continue;
            };
            let key = attrs
                .get("property")
                .or_else(|| attrs.get("name"))
                .map(|s| s.trim().to_ascii_lowercase());
            match key.as_deref() {
                Some("og:title") if og_title.is_none() => og_title = Some(content),
                Some("og:description") if og_description.is_none() => og_description = Some(content),
                Some("og:site_name") if og_site_name.is_none() => og_site_name = Some(content),
                Some("og:image") | Some("og:image:url") if og_image.is_none() => {
                    og_image = resolve_relative_url(base_url.as_ref(), &content);
                }
                Some("twitter:title") if twitter_title.is_none() => twitter_title = Some(content),
                Some("twitter:description") if twitter_description.is_none() => twitter_description = Some(content),
                Some("description") if meta_description.is_none() => meta_description = Some(content),
                _ => {}
            }
        } else if (lower_tag.starts_with("link ") || lower_tag.starts_with("link\t") || lower_tag.starts_with("link\n"))
            && icon_url.is_none()
        {
            let attrs = parse_html_tag_attrs(tag);
            let rel = attrs.get("rel").map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            if rel.split_whitespace().any(|tok| tok == "icon")
                && let Some(href) = attrs
                    .get("href")
                    .map(|s| decode_basic_html_entities(s).trim().to_owned())
                && !href.is_empty()
            {
                icon_url = resolve_relative_url(base_url.as_ref(), &href);
            }
        }
    }

    let html_title = extract_html_title_tag(html);
    let title = og_title.or(twitter_title).or(html_title);
    let description = og_description.or(twitter_description).or(meta_description);

    SmartLinkMetadata {
        url: url.to_owned(),
        kind,
        title,
        description,
        site_name: og_site_name,
        icon_url,
        image_url: og_image,
        provider_label: kind.provider_label().to_owned(),
    }
}

fn resolve_relative_url(base: Option<&Url>, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(abs) = Url::parse(trimmed) {
        if matches!(abs.scheme(), "http" | "https") {
            return Some(abs.to_string());
        }
        return None;
    }
    if let Some(base_url) = base
        && let Ok(joined) = base_url.join(trimmed)
        && matches!(joined.scheme(), "http" | "https")
    {
        return Some(joined.to_string());
    }
    None
}

fn extract_html_title_tag(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start_pos = lower.find("<title")?;
    let after_open_bracket = &html[start_pos..];
    let gt = after_open_bracket.find('>')?;
    let content_start = start_pos + gt + 1;
    let rest_lower = &lower[content_start..];
    let end_rel = rest_lower.find("</title>")?;
    let raw_title = &html[content_start..content_start + end_rel];
    let decoded = decode_basic_html_entities(raw_title);
    let collapsed: String = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() { None } else { Some(collapsed) }
}

fn iter_html_tags(html: &str) -> Vec<&str> {
    let mut tags = Vec::new();
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let start = i + 1;
            let mut j = start;
            let mut quote: Option<u8> = None;
            while j < bytes.len() {
                let b = bytes[j];
                if let Some(q) = quote {
                    if b == q {
                        quote = None;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    break;
                }
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'>' {
                if let Some(tag_slice) = html.get(start..j) {
                    tags.push(tag_slice.trim());
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    tags
}

fn parse_html_tag_attrs(tag_inner: &str) -> HashMap<String, String> {
    let mut attrs = HashMap::new();
    let chars: Vec<char> = tag_inner.chars().collect();
    let len = chars.len();
    let mut i = 0;

    // Skip tag name
    while i < len && !chars[i].is_whitespace() && chars[i] != '/' {
        i += 1;
    }

    while i < len {
        while i < len && (chars[i].is_whitespace() || chars[i] == '/') {
            i += 1;
        }
        if i >= len {
            break;
        }

        let name_start = i;
        while i < len && !chars[i].is_whitespace() && chars[i] != '=' && chars[i] != '/' {
            i += 1;
        }
        let name: String = chars[name_start..i].iter().collect::<String>().to_ascii_lowercase();
        if name.is_empty() {
            i += 1;
            continue;
        }

        while i < len && chars[i].is_whitespace() {
            i += 1;
        }

        if i < len && chars[i] == '=' {
            i += 1;
            while i < len && chars[i].is_whitespace() {
                i += 1;
            }
            let val = if i < len && (chars[i] == '"' || chars[i] == '\'') {
                let q = chars[i];
                i += 1;
                let v_start = i;
                while i < len && chars[i] != q {
                    i += 1;
                }
                let s: String = chars[v_start..i].iter().collect();
                if i < len && chars[i] == q {
                    i += 1;
                }
                s
            } else {
                let v_start = i;
                while i < len && !chars[i].is_whitespace() {
                    i += 1;
                }
                chars[v_start..i].iter().collect()
            };
            attrs.insert(name, val);
        } else {
            attrs.insert(name, String::new());
        }
    }

    attrs
}
