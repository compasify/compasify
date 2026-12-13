use std::collections::{HashMap, HashSet};

use krilla::image::Image;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::invalid;

use crate::models::{Page, PageAsset, PageAssetKind, PagePolicy, User};
use crate::services::{docs, docs_export, file_storage::imported, tiptap};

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
        "pdf" => {
            let images = if include_assets {
                pdf_images(&page).await?
            } else {
                HashMap::new()
            };
            let body = tokio::task::spawn_blocking(move || {
                docs_export::to_pdf(&page.title, &page.content_json, include_assets, &summaries, &images)
            })
            .await
            .map_err(|err| {
                tracing::error!(?err, "Docs PDF renderer stopped unexpectedly");
                laravel::abort(500)
            })??;
            (body, "application/pdf", "pdf")
        }
        _ => invalid!(format => "Format must be md, html, or pdf."),
    };

    Ok(Response::new(body)
        .with_header("content-type", content_type)
        .with_header(
            "content-disposition",
            format!("attachment; filename=\"{filename}.{extension}\""),
        ))
}

async fn pdf_images(page: &Page) -> laravel::Result<HashMap<String, Image>> {
    const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
    let mut remaining_bytes = 64 * 1024 * 1024;
    let mut remaining_pixels = 40_000_000;
    let mut sources = HashSet::new();
    let prefix = format!("/docs/{}/assets/", page.id);
    let ids: Vec<u64> = docs_export::media_sources(&page.content_json)
        .filter_map(|src| src.strip_prefix(&prefix)?.parse().ok())
        .filter(|id| sources.insert(*id))
        .collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }

    let mut assets: HashMap<u64, PageAsset> = PageAsset::query()
        .filter(PageAsset::page_id.eq(page.id) & PageAsset::id.is_in(&ids))
        .get()
        .await?
        .into_iter()
        .map(|asset| (asset.id, asset))
        .collect();
    let mut images = HashMap::new();
    for id in ids {
        let Some(asset) = assets.remove(&id) else { continue };
        let limit = remaining_bytes.min(MAX_IMAGE_BYTES);
        if asset.kind != PageAssetKind::Image || asset.size_bytes > limit as i64 || limit == 0 {
            continue;
        }
        let bytes = if asset.storage_disk == imported::DISK {
            let Ok(bytes) = imported::page_bytes(&asset).await else {
                continue;
            };
            bytes
        } else {
            let Ok(bytes) = storage::disk(&asset.storage_disk)?
                .get_with_limit(&asset.storage_path, limit as u64)
                .await
            else {
                continue;
            };
            bytes.to_vec()
        };
        remaining_bytes -= bytes.len();
        let Some(image) = docs_export::pdf_image(bytes) else {
            continue;
        };
        let (width, height) = image.size();
        let pixels = u64::from(width) * u64::from(height);
        if pixels <= remaining_pixels {
            remaining_pixels -= pixels;
            images.insert(asset.url(), image);
        }
    }
    Ok(images)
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
