use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::http::{Response, header};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};

use crate::http::handlers::page_synced_blocks;
use crate::models::{Page, PagePolicy, PagePublicLink, PageSpace, User};
use crate::services::docs_publishing::PublicPage;
use crate::services::{docs, docs_macros, tiptap};

#[derive(Serialize)]
struct ApiPageFrontmatter<'a> {
    id: u64,
    title: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    space_key: Option<&'a str>,
    content_type: &'a str,
    verification_status: &'a str,
    approval_status: &'a str,
    updated_at: String,
}

#[derive(Serialize)]
struct PublicPageFrontmatter<'a> {
    id: u64,
    title: &'a str,
    verification_status: &'a str,
    updated_at: String,
}

pub fn wants_markdown(request: &Request, md_suffix: bool) -> bool {
    if md_suffix {
        return true;
    }

    if let Some((_, query)) = request.full_url().split_once('?') {
        for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
            if k.eq_ignore_ascii_case("format") && matches!(v.trim().to_ascii_lowercase().as_str(), "markdown" | "md") {
                return true;
            }
        }
    }

    if request.header("x-inertia").is_some() {
        return false;
    }

    let Some(accept) = request.header(header::ACCEPT) else {
        return false;
    };

    let mut md_q: Option<f32> = None;
    let mut json_q: Option<f32> = None;
    let mut html_q: Option<f32> = None;

    for part in accept.split(',') {
        let mut segments = part.split(';');
        let media_type = segments.next().unwrap_or("").trim().to_ascii_lowercase();
        if media_type.is_empty() {
            continue;
        }
        let mut q = 1.0_f32;
        for param in segments {
            let trimmed = param.trim();
            if let Some(val) = trimmed.strip_prefix("q=").or_else(|| trimmed.strip_prefix("Q="))
                && let Ok(parsed) = val.trim().parse::<f32>()
            {
                q = parsed.clamp(0.0, 1.0);
            }
        }
        if matches!(media_type.as_str(), "text/markdown" | "text/x-markdown") {
            md_q = Some(md_q.map_or(q, |prev| prev.max(q)));
        } else if matches!(media_type.as_str(), "application/json" | "text/json") {
            json_q = Some(json_q.map_or(q, |prev| prev.max(q)));
        } else if matches!(media_type.as_str(), "text/html" | "application/xhtml+xml") {
            html_q = Some(html_q.map_or(q, |prev| prev.max(q)));
        }
    }

    let Some(md) = md_q else {
        return false;
    };
    if md <= 0.0 {
        return false;
    }
    if json_q.is_some_and(|jq| jq > md) {
        return false;
    }
    if html_q.is_some_and(|hq| hq > md) {
        return false;
    }
    true
}

pub fn markdown_response(markdown: String) -> Response {
    Response::new(markdown)
        .with_header(header::CONTENT_TYPE, "text/markdown; charset=utf-8")
        .with_header(header::VARY, "Accept")
}

fn format_timestamp_iso(ts: laravel::time::Timestamp) -> String {
    serde_json::to_value(ts)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| ts.to_string())
}

fn prepend_frontmatter<T: Serialize>(meta: &T, body: &str) -> String {
    let yaml = serde_yml::to_string(meta).unwrap_or_default();
    let trimmed = yaml.trim_start_matches("---\n").trim_end();
    if trimmed.is_empty() {
        body.to_owned()
    } else {
        format!("---\n{trimmed}\n---\n\n{body}")
    }
}

pub async fn render_api_page_markdown(
    page: &Page,
    user: &User,
    space: Option<&PageSpace>,
    is_guest: bool,
) -> laravel::Result<String> {
    let frontmatter = ApiPageFrontmatter {
        id: page.id,
        title: &page.title,
        space_key: if is_guest { None } else { space.map(|s| s.key.as_str()) },
        content_type: page.content_type.as_str(),
        verification_status: page.verification_status.as_str(),
        approval_status: page.approval_status.as_str(),
        updated_at: format_timestamp_iso(page.updated_at),
    };

    let body = if user.is_agent() {
        let agent_doc = tiptap::agent_document(&page.content_json);
        tiptap::to_markdown(&page.title, &agent_doc, false, &HashMap::new())
    } else {
        let hydrated = page_synced_blocks::hydrate_synced_blocks_for_viewer(user, &page.content_json).await?;
        let filtered_doc = redact_unauthorized_page_embeds(user, page.organization_id, &hydrated).await?;
        let summaries = docs::issue_summaries_for_export(user, page).await?;
        let macros = docs_macros::resolve_for_document(user, page, &filtered_doc).await?;
        tiptap::to_markdown_with_macros(&page.title, &filtered_doc, true, &summaries, &macros)
    };

    Ok(prepend_frontmatter(&frontmatter, &body))
}

pub fn render_public_page_markdown(
    link: &PagePublicLink,
    page: &PublicPage,
    allowed_public_page_ids: &HashSet<u64>,
) -> String {
    let frontmatter = PublicPageFrontmatter {
        id: page.id,
        title: &page.title,
        verification_status: page.verification_status.as_str(),
        updated_at: format_timestamp_iso(page.updated_at),
    };

    let sanitized = tiptap::sanitize_doc_for_public(&page.content_json, &link.token, allowed_public_page_ids);
    let public_doc = rewrite_public_page_embeds_for_markdown(&sanitized);
    let body = tiptap::to_markdown(&page.title, &public_doc, true, &HashMap::new());
    prepend_frontmatter(&frontmatter, &body)
}

async fn redact_unauthorized_page_embeds(user: &User, organization_id: u64, doc: &Value) -> laravel::Result<Value> {
    let mut referenced_set: HashSet<u64> = tiptap::extract_page_links(doc).into_iter().collect();
    collect_smart_link_page_ids(doc, &mut referenced_set);
    if referenced_set.is_empty() {
        return Ok(doc.clone());
    }
    let referenced_ids: Vec<u64> = referenced_set.into_iter().collect();

    let pages: HashMap<u64, Page> = Page::query()
        .filter(
            Page::id.is_in(&referenced_ids) & Page::organization_id.eq(organization_id) & Page::deleted_at.is_null(),
        )
        .get()
        .await?
        .into_iter()
        .map(|p| (p.id, p))
        .collect();

    let mut allowed_ids = HashSet::new();
    for id in referenced_ids {
        if let Some(target) = pages.get(&id)
            && target.moved_to_page_id.is_none()
            && PagePolicy::view(user, target).await? == Access::allow()
        {
            allowed_ids.insert(id);
        }
    }

    Ok(redact_doc_page_embeds(doc, &allowed_ids))
}

fn collect_smart_link_page_ids(node: &Value, out: &mut HashSet<u64>) {
    let Some(obj) = node.as_object() else {
        return;
    };
    if obj.get("type").and_then(Value::as_str) == Some("smartLink")
        && let Some(url) = obj.get("attrs").and_then(|a| a.get("url")).and_then(Value::as_str)
        && let Some(pid) = page_id_from_doc_href(url)
    {
        out.insert(pid);
    }
    if let Some(children) = obj.get("content").and_then(Value::as_array) {
        for child in children {
            collect_smart_link_page_ids(child, out);
        }
    }
}

fn page_id_from_doc_href(href: &str) -> Option<u64> {
    let href = href.trim();
    let path = match href.find("://") {
        Some(idx) => {
            let rest = &href[idx + 3..];
            &rest[rest.find('/')?..]
        }
        None => href,
    };
    if !path.starts_with('/') {
        return None;
    }
    let path = path.split(['?', '#']).next()?.trim_end_matches('/');
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match segments.as_slice() {
        ["docs", id] | ["projects", _, "docs", id] => id.parse().ok(),
        _ => None,
    }
}

fn redact_doc_page_embeds(node: &Value, allowed_page_ids: &HashSet<u64>) -> Value {
    let Some(obj) = node.as_object() else {
        return node.clone();
    };
    let node_type = obj.get("type").and_then(Value::as_str).unwrap_or_default();
    if node_type == "pageEmbed" {
        let pid = obj.get("attrs").and_then(|a| a.get("page_id")).and_then(Value::as_u64);
        if pid.is_none_or(|id| !allowed_page_ids.contains(&id)) {
            return json!({ "type": "text", "text": "[Restricted Page]" });
        }
    }
    if node_type == "smartLink"
        && let Some(url) = obj.get("attrs").and_then(|a| a.get("url")).and_then(Value::as_str)
        && let Some(pid) = page_id_from_doc_href(url)
        && !allowed_page_ids.contains(&pid)
    {
        return json!({ "type": "text", "text": "[Restricted Page]" });
    }

    let mut out = obj.clone();
    if node_type == "text"
        && let Some(marks) = obj.get("marks").and_then(Value::as_array)
    {
        let mut redacted_link = false;
        let mut next_marks = Vec::with_capacity(marks.len());
        for mark in marks {
            if mark.get("type").and_then(Value::as_str) == Some("link")
                && let Some(href) = mark.get("attrs").and_then(|a| a.get("href")).and_then(Value::as_str)
                && let Some(pid) = page_id_from_doc_href(href)
                && !allowed_page_ids.contains(&pid)
            {
                redacted_link = true;
                continue;
            }
            next_marks.push(mark.clone());
        }
        if redacted_link {
            out.insert("text".to_owned(), Value::String("[Restricted Page]".to_owned()));
        }
        if next_marks.is_empty() {
            out.remove("marks");
        } else {
            out.insert("marks".to_owned(), Value::Array(next_marks));
        }
    }
    if let Some(children) = obj.get("content").and_then(Value::as_array) {
        let next: Vec<Value> = children
            .iter()
            .map(|c| redact_doc_page_embeds(c, allowed_page_ids))
            .collect();
        out.insert("content".to_owned(), Value::Array(next));
    }
    Value::Object(out)
}

fn rewrite_public_page_embeds_for_markdown(node: &Value) -> Value {
    let Some(obj) = node.as_object() else {
        return node.clone();
    };
    if obj.get("type").and_then(Value::as_str) == Some("pageEmbed")
        && let Some(public_url) = obj
            .get("attrs")
            .and_then(|a| a.get("public_url"))
            .and_then(Value::as_str)
    {
        let title = obj
            .get("attrs")
            .and_then(|a| a.get("title"))
            .and_then(Value::as_str)
            .unwrap_or("Untitled");
        return json!({
            "type": "smartLink",
            "attrs": {
                "url": public_url,
                "title": title,
            }
        });
    }

    let mut out = obj.clone();
    if let Some(children) = obj.get("content").and_then(Value::as_array) {
        let next: Vec<Value> = children.iter().map(rewrite_public_page_embeds_for_markdown).collect();
        out.insert("content".to_owned(), Value::Array(next));
    }
    Value::Object(out)
}
