use laravel::http::Response;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Page, PagePolicy, User};
use crate::services::{docs, docs_export, tiptap};

#[laravel::query]
pub struct ExportQuery {
    pub format: Option<String>,
    pub include_assets: Option<String>,
}

pub async fn export(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<ExportQuery>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::view, &page).await?;
    let include_assets = !matches!(query.include_assets.as_deref(), Some("false" | "0"));
    let summaries = docs::issue_summaries_for_export(&user, &page).await?;
    let filename = export_filename(&page);

    let (body, content_type, extension) = match query.format.as_deref().unwrap_or("md") {
        "md" | "markdown" => (
            tiptap::to_markdown(&page.title, &page.content_json, include_assets, &summaries).into_bytes(),
            "text/markdown; charset=utf-8",
            "md",
        ),
        "html" => {
            let body_html = tiptap::to_clean_html(&page.title, &page.content_json, include_assets, &summaries);
            (
                docs_export::html_document(&page.title, &body_html).into_bytes(),
                "text/html; charset=utf-8",
                "html",
            )
        }
        "pdf" => (
            docs_export::to_pdf(&page.title, &page.content_json, include_assets, &summaries),
            "application/pdf",
            "pdf",
        ),
        _ => invalid!(format => "Format must be md, html, or pdf."),
    };

    Ok(Response::new(body)
        .with_header("content-type", content_type)
        .with_header(
            "content-disposition",
            format!("attachment; filename=\"{filename}.{extension}\""),
        ))
}

pub async fn print_view(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    user.authorize(PagePolicy::view, &page).await?;
    let summaries = docs::issue_summaries_for_export(&user, &page).await?;
    let body_html = tiptap::to_clean_html(&page.title, &page.content_json, true, &summaries);
    Ok(Response::new(docs_export::html_document(&page.title, &body_html))
        .with_header("content-type", "text/html; charset=utf-8"))
}

fn export_filename(page: &Page) -> String {
    let ascii: String = docs_export::transliterate(&page.title)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let slug = ascii
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if slug.is_empty() {
        format!("page-{}", page.id)
    } else {
        slug.chars().take(80).collect()
    }
}
