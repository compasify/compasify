//! Interface designs: how their `.fig` files are kept, copied and cleaned up. The file is drawn and
//! edited in the browser only; the server never changes what is in it.

use std::io::{Cursor, Read};

use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Serialize;

use crate::events::PageInterfaceSaved;
use crate::models::{Page, PageInterface, User};
use crate::services::{docs, file_storage};

/// Saves closer together than this replace each other, so working for an hour leaves a few versions.
const VERSION_EVERY_SECS: i64 = 10 * 60;
const MAX_UNNAMED_VERSIONS: i64 = 60;
const MAX_TEXT_CHARS: usize = 200_000;
const MAX_THUMBNAIL_BYTES: u64 = 8 * 1024 * 1024;

pub async fn of_page(page: &Page) -> laravel::Result<Option<PageInterface>> {
    PageInterface::query()
        .filter(PageInterface::page_id.eq(page.id))
        .order_by(PageInterface::version.desc())
        .first()
        .await
}

pub async fn bytes(state: &PageInterface) -> laravel::Result<Vec<u8>> {
    read(&state.storage_disk, &state.storage_path).await
}

pub async fn thumbnail(state: &PageInterface) -> laravel::Result<Option<Vec<u8>>> {
    match &state.thumbnail_path {
        Some(path) => Ok(Some(read(&state.storage_disk, path).await?)),
        None => Ok(None),
    }
}

async fn read(disk: &str, path: &str) -> laravel::Result<Vec<u8>> {
    Ok(file_storage::disk_for_stored(disk).await?.get(path).await?.to_vec())
}

/// The picture inside a design file, or an error when this is not one.
fn inspect(file: &[u8]) -> Result<Option<Vec<u8>>, &'static str> {
    const NOT_A_DESIGN: &str = "This is not a design file. Choose a .fig file.";
    // Older files are the drawing itself, without the archive around it.
    if file.starts_with(b"fig-") {
        return Ok(None);
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).map_err(|_| NOT_A_DESIGN)?;
    archive.by_name("canvas.fig").map_err(|_| NOT_A_DESIGN)?;
    let Ok(entry) = archive.by_name("thumbnail.png") else {
        return Ok(None);
    };
    let mut picture = Vec::new();
    let is_read = entry.take(MAX_THUMBNAIL_BYTES).read_to_end(&mut picture).is_ok();
    // A design that could not be drawn carries a picture of a single dot.
    let is_picture =
        is_read && picture.starts_with(b"\x89PNG") && picture.get(16..24) != Some(&[0, 0, 0, 1, 0, 0, 0, 1]);
    Ok(is_picture.then_some(picture))
}

struct Stored {
    disk: String,
    path: String,
    thumbnail_path: Option<String>,
    size_bytes: i64,
}

impl Stored {
    async fn discard(&self) {
        for path in std::iter::once(&self.path).chain(&self.thumbnail_path) {
            let _ = file_storage::delete_stored(&self.disk, path).await;
        }
    }
}

async fn store(page: &Page, file: Vec<u8>) -> laravel::Result<Stored> {
    let settings = file_storage::resolve_settings().await?;
    let size_bytes = file.len() as i64;
    if let Err(message) = file_storage::enforce_limits(
        page.organization_id,
        size_bytes as u64,
        file_storage::UploadPolicy::PageAsset,
        &settings,
    )
    .await?
    {
        invalid!(file => message);
    }
    let inspected = tokio::task::spawn_blocking(move || inspect(&file).map(|picture| (file, picture))).await;
    let (file, picture) = match inspected {
        Ok(Ok(found)) => found,
        Ok(Err(message)) => invalid!(file => message),
        Err(error) => return Err(laravel::abort_with(500, format!("The file could not be read: {error}"))),
    };
    let (disk_name, disk) = file_storage::active_disk(&settings)?;
    let path = format!("interfaces/{}/{}.fig", page.id, laravel::str::random(24));
    disk.put(&path, &file).await?;
    // Without a new picture the last one still shows what the design looks like.
    let picture = match (picture, of_page(page).await?) {
        (None, Some(last)) => thumbnail(&last).await.unwrap_or_default(),
        (picture, _) => picture,
    };
    let mut thumbnail_path = None;
    if let Some(picture) = picture {
        let beside = format!("{path}.png");
        disk.put(&beside, &picture).await?;
        thumbnail_path = Some(beside);
    }
    Ok(Stored {
        disk: disk_name,
        path,
        thumbnail_path,
        size_bytes,
    })
}

pub struct Save {
    pub file: Vec<u8>,
    /// What the design says, for search. Left as it was when missing.
    pub text: Option<String>,
    /// The version the changes were made on; 0 for a page that was never saved.
    pub based_on: i32,
    /// Whether this takes the place of the whole design, so that the state before it is kept.
    pub replaces: bool,
    /// The browser tab that saved it.
    pub client: Option<String>,
    /// The version of the library inside the file.
    pub library_revision: Option<String>,
}

/// Saves the next state, or returns the current version when someone else saved in the meantime.
pub async fn save(page: &Page, actor: &User, save: Save) -> laravel::Result<Result<PageInterface, i32>> {
    let stored = store(page, save.file).await?;
    let text = save
        .text
        .map(|text| text.chars().take(MAX_TEXT_CHARS).collect::<String>());
    let done = db::transaction(async |_| {
        // The page is locked, not its state, as there is none before the first save.
        let mut page = Page::query()
            .filter(Page::id.eq(page.id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;
        let last = of_page(&page).await?;
        let current = last.as_ref().map_or(0, |state| state.version);
        if current != save.based_on {
            return Ok(Err(current));
        }
        if let Some(mut last) = last.filter(|_| save.replaces) {
            update!(last { is_kept: true }).await?;
        }
        let state = create!(PageInterface {
            organization_id: page.organization_id,
            page_id: page.id,
            version: current + 1,
            name: None,
            storage_disk: &stored.disk,
            storage_path: &stored.path,
            thumbnail_path: stored.thumbnail_path.as_deref(),
            size_bytes: stored.size_bytes,
            library_revision: save.library_revision.as_deref(),
            created_by_id: Some(actor.id),
            created_at: laravel::now(),
        })
        .await?;
        let text = text.clone().or_else(|| page.content_stripped.clone());
        update!(page {
            content_stripped: text.as_deref(),
            updated_by_id: Some(actor.id),
        })
        .await?;
        let unneeded = drop_unneeded(&page).await?;
        Ok(Ok((page, state, unneeded)))
    })
    .await;

    match done {
        Ok(Ok((mut page, state, unneeded))) => {
            delete_files(unneeded).await;
            docs::on_page_content_or_title_changed(&mut page, actor.id).await?;
            // A tab that misses this is told when it saves.
            let _ = broadcast::event(PageInterfaceSaved {
                page_id: page.id,
                actor_id: actor.id,
                actor_name: actor.name.clone(),
                client: save.client,
                version: state.version,
            })
            .await;
            Ok(Ok(state))
        }
        Ok(Err(current)) => {
            stored.discard().await;
            Ok(Err(current))
        }
        Err(error) => {
            stored.discard().await;
            Err(error)
        }
    }
}

#[derive(db::FromRow)]
struct FileRow {
    storage_disk: String,
    storage_path: String,
    thumbnail_path: Option<String>,
}

impl FileRow {
    fn paths(self) -> impl Iterator<Item = (String, String)> {
        let disk = self.storage_disk;
        std::iter::once(self.storage_path)
            .chain(self.thumbnail_path)
            .map(move |path| (disk.clone(), path))
    }
}

/// Forgets unnamed states: ones saved shortly after the state before them, and the oldest of too many.
/// The current state always stays, and so does the last one before the whole design was replaced, until
/// it is among the oldest.
async fn drop_unneeded(page: &Page) -> laravel::Result<Vec<(String, String)>> {
    let page_id = page.id as i64;
    let rows = db::query!(
        "DELETE FROM page_interfaces WHERE id IN (
             SELECT id FROM (
                 SELECT id, name, is_kept, version, created_at,
                        MAX(version) OVER () AS newest,
                        LAG(created_at) OVER (ORDER BY version) AS before,
                        ROW_NUMBER() OVER (PARTITION BY name IS NULL ORDER BY version DESC) AS place
                 FROM page_interfaces WHERE page_id = {page_id}
             ) states
             WHERE name IS NULL AND version < newest
               AND (place > {MAX_UNNAMED_VERSIONS}
                    OR NOT is_kept AND created_at - before < make_interval(secs => {VERSION_EVERY_SECS}::float8))
         )
         RETURNING storage_disk, storage_path, thumbnail_path"
    )
    .select_as::<FileRow>()
    .await?;
    Ok(rows.into_iter().flat_map(FileRow::paths).collect())
}

/// Every file these pages keep, to delete once the pages are gone.
pub async fn files_of(page_ids: &[i64]) -> laravel::Result<Vec<(String, String)>> {
    if page_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = db::query!(
        "SELECT storage_disk, storage_path, thumbnail_path FROM page_interfaces WHERE page_id IN ({...page_ids})"
    )
    .select_as::<FileRow>()
    .await?;
    Ok(rows.into_iter().flat_map(FileRow::paths).collect())
}

pub async fn delete_files(files: Vec<(String, String)>) {
    for (disk, path) in files {
        let _ = file_storage::delete_stored(&disk, &path).await;
    }
}

#[derive(db::FromRow, Serialize)]
pub struct VersionSummary {
    pub id: i64,
    pub version: i32,
    pub name: Option<String>,
    pub author: Option<String>,
    pub size_bytes: i64,
    pub created_at: laravel::time::Timestamp,
}

pub async fn versions(page: &Page) -> laravel::Result<Vec<VersionSummary>> {
    let page_id = page.id as i64;
    db::query!(
        "SELECT v.id, v.version, v.name, u.name AS author, v.size_bytes, v.created_at
         FROM page_interfaces v LEFT JOIN users u ON u.id = v.created_by_id
         WHERE v.page_id = {page_id} ORDER BY v.version DESC LIMIT 200"
    )
    .select_as::<VersionSummary>()
    .await
}

/// Gives `target` its own copy of the current design of `source`.
pub async fn copy(source: &Page, target: &Page) -> laravel::Result<()> {
    let Some(found) = of_page(source).await? else {
        return Ok(());
    };
    let stored = store(target, bytes(&found).await?).await?;
    create!(PageInterface {
        organization_id: target.organization_id,
        page_id: target.id,
        version: 1,
        name: None,
        storage_disk: &stored.disk,
        storage_path: &stored.path,
        thumbnail_path: stored.thumbnail_path.as_deref(),
        size_bytes: stored.size_bytes,
        // A copy publishes under its own name once someone asks for it.
        library_revision: None,
        created_by_id: Some(target.owned_by_id),
        created_at: laravel::now(),
    })
    .await?;
    Ok(())
}
