use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Write};

use laravel::auth::Access;
use laravel::db;
use laravel::prelude::*;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::models::{Page, PageAsset, PageAssetKind, PagePolicy, User};
use crate::services::page_search::{DocsVisibility, project_ids_for_pages};
use crate::services::{docs, docs_export, docs_macros, file_storage, file_storage::imported, tiptap};

const MAX_ARCHIVE_ASSET_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ARCHIVE_TOTAL_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFormat {
    Markdown,
    Html,
}

impl ArchiveFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Html => "html",
        }
    }
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

#[derive(Clone)]
struct SubtreeNode {
    page: Page,
    zip_path: String,
}

pub async fn collect_authorized_subtree(user: &User, root_page: &Page) -> laravel::Result<Vec<Page>> {
    user.authorize(PagePolicy::view, root_page).await?;

    let root_id = root_page.id as i64;
    let oid = root_page.organization_id as i64;
    let scope_str = root_page.scope.as_str();

    let rows = db::query!(
        "WITH RECURSIVE tree AS (
             SELECT id FROM pages
             WHERE id = {root_id} AND organization_id = {oid} AND deleted_at IS NULL AND moved_to_page_id IS NULL
             UNION
             SELECT p.id FROM pages p
             INNER JOIN tree t ON p.parent_id = t.id
             WHERE p.organization_id = {oid}
               AND p.scope = {scope_str}
               AND p.deleted_at IS NULL
               AND p.moved_to_page_id IS NULL
         )
         SELECT id FROM tree"
    )
    .select_as::<IdRow>()
    .await?;

    let candidate_ids: Vec<u64> = rows.into_iter().map(|r| r.id as u64).collect();
    if candidate_ids.is_empty() {
        return Ok(vec![root_page.clone()]);
    }

    let pages = Page::query()
        .filter(Page::id.is_in(&candidate_ids) & Page::deleted_at.is_null())
        .get()
        .await?;
    let page_projects = project_ids_for_pages(&candidate_ids).await?;
    let visibility = DocsVisibility::for_user(user, root_page.organization_id).await?;

    let mut children_map: HashMap<Option<u64>, Vec<Page>> = HashMap::new();
    let mut root_resolved = root_page.clone();
    for p in pages {
        if p.id == root_page.id {
            root_resolved = p;
        } else {
            children_map.entry(p.parent_id).or_default().push(p);
        }
    }
    for siblings in children_map.values_mut() {
        siblings.sort_by(|a, b| {
            a.sort_order
                .as_bytes()
                .cmp(b.sort_order.as_bytes())
                .then(a.id.cmp(&b.id))
        });
    }

    let mut ordered = vec![root_resolved];
    let mut stack: Vec<u64> = vec![root_page.id];
    let mut visited = HashSet::new();
    visited.insert(root_page.id);

    // Pre-order DFS so unauthorized Private subtrees are skipped completely.
    while let Some(parent_id) = stack.pop() {
        if let Some(children) = children_map.get(&Some(parent_id)) {
            let mut accepted_children = Vec::new();
            for child in children {
                if !visited.insert(child.id) {
                    continue;
                }
                let proj_id = page_projects.get(&child.id).copied();
                if !visibility.can_view(child, proj_id) {
                    continue;
                }
                if PagePolicy::view(user, child).await? != Access::allow() {
                    continue;
                }
                accepted_children.push(child.clone());
            }
            for child in accepted_children.iter().rev() {
                stack.push(child.id);
            }
            // Insert accepted children right after their parent in pre-order.
            if !accepted_children.is_empty()
                && let Some(pos) = ordered.iter().position(|p| p.id == parent_id)
            {
                let tail = ordered.split_off(pos + 1);
                ordered.extend(accepted_children);
                ordered.extend(tail);
            }
        }
    }

    Ok(ordered)
}

pub async fn export_subtree_zip(
    user: &User,
    root_page: &Page,
    format: ArchiveFormat,
    include_assets: bool,
) -> laravel::Result<Vec<u8>> {
    let pages = collect_authorized_subtree(user, root_page).await?;
    let nodes = assign_zip_paths(&pages, root_page.id, format.extension());

    let page_zip_map: HashMap<u64, String> = nodes.iter().map(|n| (n.page.id, n.zip_path.clone())).collect();
    let exported_page_ids: HashSet<u64> = page_zip_map.keys().copied().collect();

    let (asset_zip_map, asset_bytes_map) = if include_assets {
        collect_subtree_assets(&nodes, &exported_page_ids).await?
    } else {
        (HashMap::new(), HashMap::new())
    };

    let mut rendered_files: Vec<(String, Vec<u8>)> = Vec::with_capacity(nodes.len());
    for node in &nodes {
        let hydrated_doc =
            crate::http::handlers::page_synced_blocks::hydrate_synced_blocks_for_viewer(user, &node.page.content_json)
                .await?;
        let summaries = docs::issue_summaries_for_export(user, &node.page).await?;
        let macros = docs_macros::resolve_for_document(user, &node.page, &hydrated_doc).await?;
        let raw_text = match format {
            ArchiveFormat::Markdown => tiptap::to_markdown_with_frontmatter(
                &node.page.title,
                &hydrated_doc,
                include_assets,
                &summaries,
                &node.page.properties,
                &macros,
            ),
            ArchiveFormat::Html => {
                let body = tiptap::to_clean_html_with_macros(
                    &node.page.title,
                    &hydrated_doc,
                    include_assets,
                    &summaries,
                    &macros,
                );
                docs_export::html_document(&node.page.title, &body)
            }
        };
        let rewritten = rewrite_export_links(&raw_text, &node.zip_path, &page_zip_map, &asset_zip_map, include_assets);
        rendered_files.push((node.zip_path.clone(), rewritten.into_bytes()));
    }

    let cursor = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(cursor);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

    for (path, bytes) in rendered_files {
        zip.start_file(&path, deflated).map_err(|err| {
            tracing::error!(?err, path, "Could not start ZIP page entry");
            laravel::abort(500)
        })?;
        zip.write_all(&bytes).map_err(|err| {
            tracing::error!(?err, path, "Could not write ZIP page entry");
            laravel::abort(500)
        })?;
    }

    let mut sorted_assets: Vec<(&String, &Vec<u8>)> = asset_bytes_map.iter().collect();
    sorted_assets.sort_by(|a, b| a.0.cmp(b.0));
    for (path, bytes) in sorted_assets {
        zip.start_file(path, stored).map_err(|err| {
            tracing::error!(?err, path, "Could not start ZIP asset entry");
            laravel::abort(500)
        })?;
        zip.write_all(bytes).map_err(|err| {
            tracing::error!(?err, path, "Could not write ZIP asset entry");
            laravel::abort(500)
        })?;
    }

    let finished = zip.finish().map_err(|err| {
        tracing::error!(?err, "Could not finalize subtree ZIP");
        laravel::abort(500)
    })?;
    Ok(finished.into_inner())
}

fn assign_zip_paths(pages: &[Page], root_id: u64, ext: &str) -> Vec<SubtreeNode> {
    let mut children_by_parent: HashMap<Option<u64>, Vec<&Page>> = HashMap::new();
    let mut root_opt: Option<&Page> = None;
    for page in pages {
        if page.id == root_id {
            root_opt = Some(page);
        } else {
            children_by_parent.entry(page.parent_id).or_default().push(page);
        }
    }
    let Some(root) = root_opt else {
        return Vec::new();
    };

    let mut out = Vec::with_capacity(pages.len());
    let mut root_slug = safe_slug(&root.title, root.id);
    if root_slug == "assets" {
        root_slug = format!("assets-{}", root.id);
    }
    out.push(SubtreeNode {
        page: root.clone(),
        zip_path: format!("{root_slug}.{ext}"),
    });

    fn walk_children(
        parent_id: u64,
        parent_dir: &str,
        ext: &str,
        children_by_parent: &HashMap<Option<u64>, Vec<&Page>>,
        out: &mut Vec<SubtreeNode>,
    ) {
        let Some(children) = children_by_parent.get(&Some(parent_id)) else {
            return;
        };
        let mut used_slugs = HashSet::new();
        for child in children {
            let mut slug = safe_slug(&child.title, child.id);
            if !used_slugs.insert(slug.clone()) {
                slug = format!("{slug}-{}", child.id);
                used_slugs.insert(slug.clone());
            }
            let zip_path = format!("{parent_dir}/{slug}.{ext}");
            let child_dir = format!("{parent_dir}/{slug}");
            out.push(SubtreeNode {
                page: (*child).clone(),
                zip_path,
            });
            walk_children(child.id, &child_dir, ext, children_by_parent, out);
        }
    }

    walk_children(root.id, &root_slug, ext, &children_by_parent, &mut out);
    out
}

async fn collect_subtree_assets(
    nodes: &[SubtreeNode],
    exported_page_ids: &HashSet<u64>,
) -> laravel::Result<(HashMap<(u64, u64), String>, HashMap<String, Vec<u8>>)> {
    let mut wanted: Vec<(u64, u64)> = Vec::new();
    let mut seen_pair = HashSet::new();
    for node in nodes {
        for src in docs_export::media_sources(&node.page.content_json) {
            if let Some((pid, aid)) = parse_asset_url(&src)
                && exported_page_ids.contains(&pid)
                && seen_pair.insert((pid, aid))
            {
                wanted.push((pid, aid));
            }
        }
    }
    if wanted.is_empty() {
        return Ok((HashMap::new(), HashMap::new()));
    }

    let asset_ids: Vec<u64> = wanted.iter().map(|(_, aid)| *aid).collect();
    let assets: HashMap<u64, PageAsset> = PageAsset::query()
        .filter(PageAsset::id.is_in(&asset_ids))
        .get()
        .await?
        .into_iter()
        .map(|a| (a.id, a))
        .collect();

    let mut asset_zip_map = HashMap::new();
    let mut asset_bytes_map = HashMap::new();
    let mut total_bytes: usize = 0;

    for (pid, aid) in wanted {
        let Some(asset) = assets.get(&aid) else {
            continue;
        };
        if asset.page_id != pid {
            continue;
        }
        let remaining = MAX_ARCHIVE_TOTAL_BYTES.saturating_sub(total_bytes);
        let limit = (remaining as u64).min(MAX_ARCHIVE_ASSET_BYTES);
        if asset.size_bytes <= 0 || asset.size_bytes as u64 > limit || limit == 0 {
            continue;
        }

        let bytes = if asset.storage_disk == imported::DISK {
            let Ok(bytes) = imported::page_bytes(asset).await else {
                continue;
            };
            bytes
        } else {
            let Ok(disk) = file_storage::disk_for_stored(&asset.storage_disk).await else {
                continue;
            };
            let Ok(bytes) = disk.get_with_limit(&asset.storage_path, limit).await else {
                continue;
            };
            bytes.to_vec()
        };

        total_bytes = total_bytes.saturating_add(bytes.len());
        let safe_name = sanitize_asset_filename(&asset.filename, asset.kind, asset.id);
        let zip_path = format!("assets/{}-{}", asset.id, safe_name);
        asset_zip_map.insert((pid, aid), zip_path.clone());
        asset_bytes_map.insert(zip_path, bytes);
    }

    Ok((asset_zip_map, asset_bytes_map))
}

fn rewrite_export_links(
    input: &str,
    current_zip_path: &str,
    page_zip_map: &HashMap<u64, String>,
    asset_zip_map: &HashMap<(u64, u64), String>,
    include_assets: bool,
) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        let starts_candidate = (input[i..].starts_with("/docs/") || input[i..].starts_with("/projects/"))
            && (i == 0
                || matches!(
                    bytes[i - 1],
                    b'(' | b'"' | b'\'' | b'=' | b' ' | b'\t' | b'\n' | b'\r' | b'<'
                ));

        if starts_candidate {
            let end = input[i..]
                .find(|c: char| matches!(c, ' ' | '\t' | '\r' | '\n' | ')' | ']' | '"' | '\'' | '>' | '<'))
                .map(|off| i + off)
                .unwrap_or(input.len());
            let token = &input[i..end];
            let (path_part, suffix) = split_path_and_suffix(token);

            if include_assets
                && let Some((pid, aid)) = parse_asset_url(path_part)
                && let Some(target_asset_path) = asset_zip_map.get(&(pid, aid))
            {
                out.push_str(&relative_path(current_zip_path, target_asset_path));
                i = end;
                continue;
            }
            if let Some(target_pid) = parse_page_url(path_part)
                && let Some(target_page_path) = page_zip_map.get(&target_pid)
            {
                out.push_str(&relative_path(current_zip_path, target_page_path));
                if suffix.starts_with('#') {
                    out.push_str(suffix);
                }
                i = end;
                continue;
            }
        }

        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn split_path_and_suffix(token: &str) -> (&str, &str) {
    match token.find(['?', '#']) {
        Some(idx) => (&token[..idx], &token[idx..]),
        None => (token, ""),
    }
}

fn parse_asset_url(path: &str) -> Option<(u64, u64)> {
    let clean = path.split(['?', '#']).next()?.trim_end_matches('/');
    let segs: Vec<&str> = clean.trim_start_matches('/').split('/').collect();
    match segs.as_slice() {
        ["docs", pid, "assets", aid] => Some((pid.parse().ok()?, aid.parse().ok()?)),
        _ => None,
    }
}

fn parse_page_url(path: &str) -> Option<u64> {
    let clean = path.split(['?', '#']).next()?.trim_end_matches('/');
    let segs: Vec<&str> = clean.trim_start_matches('/').split('/').collect();
    match segs.as_slice() {
        ["docs", pid] | ["projects", _, "docs", pid] => pid.parse().ok(),
        _ => None,
    }
}

fn relative_path(from_file: &str, to_file: &str) -> String {
    let from_dir = from_file.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let from_parts: Vec<&str> = if from_dir.is_empty() {
        Vec::new()
    } else {
        from_dir.split('/').collect()
    };
    let to_parts: Vec<&str> = to_file.split('/').collect();

    let mut common = 0usize;
    while common < from_parts.len()
        && common < to_parts.len().saturating_sub(1)
        && from_parts[common] == to_parts[common]
    {
        common += 1;
    }

    let mut rel = Vec::new();
    for _ in common..from_parts.len() {
        rel.push("..");
    }
    for part in &to_parts[common..] {
        rel.push(part);
    }
    rel.join("/")
}

fn safe_slug(title: &str, id: u64) -> String {
    let ascii: String = docs_export::transliterate(title)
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
        format!("page-{id}")
    } else {
        slug.chars().take(64).collect()
    }
}

fn sanitize_asset_filename(filename: &str, kind: PageAssetKind, id: u64) -> String {
    let base = filename.rsplit(['/', '\\']).next().unwrap_or(filename).trim();
    let ascii = docs_export::transliterate(base);
    let clean: String = ascii
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = clean.trim_matches(['.', '-']);
    if trimmed.is_empty() {
        let ext = match kind {
            PageAssetKind::Image => "png",
            PageAssetKind::Video => "mp4",
            PageAssetKind::File => "bin",
        };
        format!("asset-{id}.{ext}")
    } else {
        trimmed.chars().take(80).collect()
    }
}
