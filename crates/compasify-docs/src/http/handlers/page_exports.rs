use std::collections::{HashMap, HashSet};

use laravel::http::Response;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::page_synced_blocks;
use crate::models::{Page, PageAsset, PageAssetKind, PagePolicy, User};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs_archive_export::ArchiveFormat;
use crate::services::docs_export::{PdfImage, PdfSection};
use crate::services::{
    docs, docs_archive_export, docs_export, docs_macros, docx_export, file_storage, file_storage::imported, tiptap,
};

#[laravel::query]
pub struct ExportQuery {
    pub format: Option<String>,
    pub scope: Option<String>,
    pub bundle_format: Option<String>,
    pub include_assets: Option<String>,
}

pub async fn export(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<ExportQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::export, &page).await?;
    let include_assets = !matches!(query.include_assets.as_deref(), Some("false" | "0"));
    let scope = match query.scope.as_deref().unwrap_or("single") {
        "single" => "single",
        "subtree" => "subtree",
        _ => invalid!(scope => "Scope must be single or subtree."),
    };
    let bundle_format = match query.bundle_format.as_deref().unwrap_or("md") {
        "md" | "markdown" => ArchiveFormat::Markdown,
        "html" => ArchiveFormat::Html,
        _ => invalid!(bundle_format => "Bundle format must be md or html."),
    };
    let filename = export_filename(&page);
    let format_name = query.format.as_deref().unwrap_or("md").to_owned();
    let page_title = page.title.clone();
    let page_id = page.id;
    let org_id = page.organization_id;

    let (body, content_type, extension) = match format_name.as_str() {
        "md" | "markdown" => {
            let doc = page_synced_blocks::hydrate_synced_blocks_for_viewer(&user, &page.content_json).await?;
            let summaries = docs::issue_summaries_for_export(&user, &page).await?;
            let macros = docs_macros::resolve_for_document(&user, &page, &doc).await?;
            let text = tiptap::to_markdown_with_frontmatter(
                &page.title,
                &doc,
                include_assets,
                &summaries,
                &page.properties,
                &macros,
            );
            (text.into_bytes(), "text/markdown; charset=utf-8", "md")
        }
        "html" => {
            let doc = page_synced_blocks::hydrate_synced_blocks_for_viewer(&user, &page.content_json).await?;
            let summaries = docs::issue_summaries_for_export(&user, &page).await?;
            let macros = docs_macros::resolve_for_document(&user, &page, &doc).await?;
            let body_html = tiptap::to_clean_html_with_macros(&page.title, &doc, include_assets, &summaries, &macros);
            (
                docs_export::html_document(&page.title, &body_html).into_bytes(),
                "text/html; charset=utf-8",
                "html",
            )
        }
        "pdf" => {
            if scope == "subtree" {
                let pages = docs_archive_export::collect_authorized_subtree(&user, &page).await?;
                let mut resolved_sections = Vec::with_capacity(pages.len());
                for mut sub_page in pages {
                    sub_page.content_json =
                        page_synced_blocks::hydrate_synced_blocks_for_viewer(&user, &sub_page.content_json).await?;
                    let summaries = docs::issue_summaries_for_export(&user, &sub_page).await?;
                    let macros = docs_macros::resolve_for_document(&user, &sub_page, &sub_page.content_json).await?;
                    let images = if include_assets {
                        pdf_images(&sub_page).await?
                    } else {
                        HashMap::new()
                    };
                    resolved_sections.push((sub_page, summaries, images, macros));
                }
                let root_title = page.title.clone();
                let body = tokio::task::spawn_blocking(move || {
                    let refs: Vec<PdfSection<'_>> = resolved_sections
                        .iter()
                        .map(|(p, summaries, images, macros)| PdfSection {
                            title: &p.title,
                            doc: &p.content_json,
                            issue_summaries: summaries,
                            images,
                            macros,
                        })
                        .collect();
                    docs_export::to_combined_pdf(&root_title, &refs, include_assets)
                })
                .await
                .map_err(|err| {
                    tracing::error!(?err, "Docs combined PDF renderer stopped unexpectedly");
                    laravel::abort(500)
                })?
                .map_err(|err| {
                    tracing::error!(?err, "Docs combined PDF generation failed");
                    laravel::abort(500)
                })?;
                (body, "application/pdf", "pdf")
            } else {
                let doc = page_synced_blocks::hydrate_synced_blocks_for_viewer(&user, &page.content_json).await?;
                let summaries = docs::issue_summaries_for_export(&user, &page).await?;
                let macros = docs_macros::resolve_for_document(&user, &page, &doc).await?;
                let images = if include_assets {
                    pdf_images(&page).await?
                } else {
                    HashMap::new()
                };
                let title = page.title.clone();
                let body = tokio::task::spawn_blocking(move || {
                    docs_export::to_pdf_with_macros(&title, &doc, include_assets, &summaries, &images, &macros)
                })
                .await
                .map_err(|err| {
                    tracing::error!(?err, "Docs PDF renderer stopped unexpectedly");
                    laravel::abort(500)
                })?
                .map_err(|err| {
                    tracing::error!(?err, "Docs PDF generation failed");
                    laravel::abort(500)
                })?;
                (body, "application/pdf", "pdf")
            }
        }
        "docx" => {
            let doc = page_synced_blocks::hydrate_synced_blocks_for_viewer(&user, &page.content_json).await?;
            let summaries = docs::issue_summaries_for_export(&user, &page).await?;
            let macros = docs_macros::resolve_for_document(&user, &page, &doc).await?;
            let images = if include_assets {
                raw_images(&page).await?
            } else {
                HashMap::new()
            };
            let title = page.title.clone();
            let body = tokio::task::spawn_blocking(move || {
                docx_export::to_docx(&title, &doc, include_assets, &summaries, &images, &macros)
            })
            .await
            .map_err(|err| {
                tracing::error!(?err, "Docs DOCX renderer stopped unexpectedly");
                laravel::abort(500)
            })?
            .map_err(|err| {
                tracing::error!(?err, "Docs DOCX generation failed");
                laravel::abort(500)
            })?;
            (
                body,
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                "docx",
            )
        }
        "zip" => {
            let body = docs_archive_export::export_subtree_zip(&user, &page, bundle_format, include_assets).await?;
            (body, "application/zip", "zip")
        }
        _ => invalid!(format => "Format must be md, html, pdf, docx, or zip."),
    };

    AuditLogger::record_from_request(
        &request,
        org_id,
        user.id,
        "docs",
        "page.exported",
        Some("page"),
        Some(page_id),
        format!("Exported page '{}' ({}/{})", page_title, extension, scope),
        serde_json::json!({
            "format": extension,
            "scope": scope,
            "include_assets": include_assets,
        }),
    )
    .await?;

    Ok(Response::new(body)
        .with_header("content-type", content_type)
        .with_header(
            "content-disposition",
            format!("attachment; filename=\"{filename}.{extension}\""),
        ))
}

async fn raw_images(page: &Page) -> laravel::Result<HashMap<String, Vec<u8>>> {
    const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
    let mut remaining_bytes = 64 * 1024 * 1024;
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
            let Ok(disk) = file_storage::disk_for_stored(&asset.storage_disk).await else {
                continue;
            };
            let Ok(bytes) = disk.get_with_limit(&asset.storage_path, limit as u64).await else {
                continue;
            };
            bytes.to_vec()
        };
        remaining_bytes -= bytes.len();
        images.insert(asset.url(), bytes);
    }
    Ok(images)
}

async fn pdf_images(page: &Page) -> laravel::Result<HashMap<String, PdfImage>> {
    let mut remaining_pixels = 40_000_000u64;
    let raw = raw_images(page).await?;
    let mut images = HashMap::new();
    for (url, bytes) in raw {
        let Some(image) = docs_export::pdf_image(bytes) else {
            continue;
        };
        let (width, height) = image.size();
        let pixels = u64::from(width) * u64::from(height);
        if pixels <= remaining_pixels {
            remaining_pixels -= pixels;
            images.insert(url, image);
        }
    }
    Ok(images)
}

pub async fn print_view(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::export, &page).await?;
    let doc = page_synced_blocks::hydrate_synced_blocks_for_viewer(&user, &page.content_json).await?;
    let summaries = docs::issue_summaries_for_export(&user, &page).await?;
    let macros = docs_macros::resolve_for_document(&user, &page, &doc).await?;
    let body_html = tiptap::to_clean_html_with_macros(&page.title, &doc, true, &summaries, &macros);
    AuditLogger::record_from_request(
        &request,
        page.organization_id,
        user.id,
        "docs",
        "page.printed",
        Some("page"),
        Some(page.id),
        format!("Opened print view for page '{}'", page.title),
        serde_json::json!({ "format": "print" }),
    )
    .await?;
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
