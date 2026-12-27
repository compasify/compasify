//! Designs of design pages: how they are kept, edited, drawn and copied. What a design is made of
//! and how it looks is decided by `compasify_design`, which the browser runs as well.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use compasify_design::export::{self, Assets};
use compasify_design::{
    Context, Document, Element, Fill, Fonts, Kind, Op, Page as Sheet, Problem, Unit, apply, check, diff, parse,
};
use integration_sdk::{SelfHostedHttpClient, SelfHostedTlsConfig, SsrfPolicy};
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::events::PageDesignEdited;
use crate::models::{
    BrandFileKind, DesignBrand, DesignBrandFile, Page, PageAsset, PageContentType, PageDesign, PageDesignVersion, User,
};
use crate::services::{docs, file_storage};

const MAX_DOCUMENT_BYTES: usize = 12 * 1024 * 1024;
/// Larger changes are fetched instead of sent to everyone.
const MAX_BROADCAST_BYTES: usize = 8 * 1024;
const SNAPSHOT_EVERY_SECS: i64 = 10 * 60;
const MAX_AUTO_VERSIONS: i64 = 60;
const MAX_NAMED_VERSIONS: u64 = 100;
/// Pictures of shared designs that are kept in memory.
const MAX_SHARED_PICTURES: usize = 64;
const MAX_TEXT_CHARS: usize = 200_000;
const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
/// The size PowerPoint gives new slides, in pixels.
const SLIDE_WIDTH: f64 = 1280.0;
const SLIDE_HEIGHT: f64 = 720.0;
const MAX_PHOTOS_PER_EDIT: usize = 12;

pub async fn of_page(page: &Page) -> laravel::Result<Option<PageDesign>> {
    PageDesign::query()
        .filter(PageDesign::page_id.eq(page.id))
        .first()
        .await
}

/// What a page nobody edited yet shows: a sheet of paper, or a slide.
fn blank(page: &Page) -> Document {
    match page.content_type {
        PageContentType::Presentation => slides(SLIDE_WIDTH, SLIDE_HEIGHT),
        _ => Document::default(),
    }
}

pub fn slides(width: f64, height: f64) -> Document {
    Document {
        width,
        height,
        unit: Unit::Px,
        ..Document::default()
    }
}

/// The design and its version, which is 0 for a page nobody edited yet.
pub async fn document(page: &Page) -> laravel::Result<(Document, i32)> {
    match of_page(page).await? {
        Some(found) => Ok((read(found.document)?, found.version)),
        None => Ok((blank(page), 0)),
    }
}

fn read(value: Value) -> laravel::Result<Document> {
    serde_json::from_value(value)
        .map_err(|error| laravel::abort_with(500, format!("The design cannot be read: {error}")))
}

fn text_of(document: &Document) -> String {
    document.text().chars().take(MAX_TEXT_CHARS).collect()
}

pub struct Edited {
    pub document: Document,
    pub version: i32,
    /// What changed, for everyone who has the version before.
    pub ops: Vec<Op>,
    /// Takes back this edit alone, whatever others changed since.
    pub undo: Vec<Op>,
}

/// Applies operations to the newest version, so people and assistants can edit at the same time.
/// With `client`, the browser tab the edit comes from, changes to things that are gone are skipped;
/// without one they are reported.
pub async fn edit(page: &Page, actor: &User, ops: Vec<Op>, client: Option<String>) -> laravel::Result<Edited> {
    let fonts = fonts(page.organization_id).await?;
    let is_strict = client.is_none();
    if is_strict {
        ensure_own_images(page, &ops).await?;
    }
    change(page, actor, client, false, move |before| {
        apply(
            before,
            ops.clone(),
            &mut Context {
                fonts: &fonts,
                new_id: &mut || laravel::str::random(8),
                strict: is_strict,
            },
        )
    })
    .await
}

pub async fn restore(page: &Page, actor: &User, version: &PageDesignVersion) -> laravel::Result<Edited> {
    replace(page, actor, read(version.document.clone())?).await
}

/// Puts another document in the place of the current one, which is kept as a version first.
pub async fn replace(page: &Page, actor: &User, document: Document) -> laravel::Result<Edited> {
    if let Some(current) = of_page(page).await? {
        keep_version(page, &current, None).await?;
    }
    change(page, actor, None, true, move |_| Ok(document.clone())).await
}

/// With `replaces`, the change does not build on the current state, which may then be one that
/// cannot be read.
async fn change(
    page: &Page,
    actor: &User,
    client: Option<String>,
    replaces: bool,
    next: impl Fn(&Document) -> Result<Document, String> + Send + Sync + 'static,
) -> laravel::Result<Edited> {
    let next = Arc::new(next);
    let (page, edited) = db::transaction(async |_| {
        // The page is locked, not the design, as there is none before the first edit.
        let mut page = Page::query()
            .filter(Page::id.eq(page.id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;
        let found = of_page(&page).await?;
        let version = found.as_ref().map_or(0, |design| design.version);
        let before = match found.as_ref().map(|found| read(found.document.clone())) {
            Some(Err(_)) if replaces => blank(&page),
            Some(before) => before?,
            None => blank(&page),
        };
        // Measuring texts takes a while when there are many.
        let next = Arc::clone(&next);
        let worked = tokio::task::spawn_blocking(move || {
            let after = next(&before)?;
            let (ops, undo) = (diff(&before, &after), diff(&after, &before));
            Ok::<_, String>((after, ops, undo))
        });
        let (after, ops, undo) = match worked.await {
            Ok(Ok(done)) => done,
            Ok(Err(message)) => invalid!(ops => message),
            Err(error) => return Err(laravel::abort_with(500, format!("The edit stopped: {error}"))),
        };
        if ops.is_empty() && version > 0 {
            return Ok((
                None,
                Edited {
                    document: after,
                    version,
                    ops,
                    undo,
                },
            ));
        }
        let document = serde_json::to_value(&after)?;
        if document.to_string().len() > MAX_DOCUMENT_BYTES {
            invalid!(ops => "This design is too large. Split it into several pages or designs.");
        }
        let version = version + 1;
        match found {
            Some(mut design) => {
                if is_snapshot_due(&page).await? {
                    keep_version(&page, &design, None).await?;
                }
                update!(design {
                    document,
                    version,
                    updated_by_id: Some(actor.id),
                })
                .await?;
            }
            None => {
                create!(PageDesign {
                    organization_id: page.organization_id,
                    page_id: page.id,
                    document,
                    version,
                    updated_by_id: Some(actor.id),
                })
                .await?;
            }
        }
        let text = text_of(&after);
        update!(page {
            content_stripped: Some(text.as_str()),
            updated_by_id: Some(actor.id),
        })
        .await?;
        Ok((
            Some(page),
            Edited {
                document: after,
                version,
                ops,
                undo,
            },
        ))
    })
    .await?;

    if let Some(mut page) = page {
        docs::on_page_content_or_title_changed(&mut page, actor.id).await?;
        let ops = serde_json::to_value(&edited.ops)?;
        let is_small = ops.to_string().len() <= MAX_BROADCAST_BYTES;
        // A tab that misses this sees the gap in the version numbers and loads the design again.
        let _ = broadcast::event(PageDesignEdited {
            page_id: page.id,
            actor_id: actor.id,
            actor_name: actor.name.clone(),
            client,
            version: edited.version,
            ops: is_small.then_some(ops),
        })
        .await;
    }
    Ok(edited)
}

async fn is_snapshot_due(page: &Page) -> laravel::Result<bool> {
    let page_id = page.id as i64;
    let latest =
        db::query!("SELECT created_at FROM page_design_versions WHERE page_id = {page_id} ORDER BY id DESC LIMIT 1")
            .select_as::<KeptAt>()
            .await?;
    let now: laravel::time::Timestamp = laravel::now().into();
    Ok(latest
        .first()
        .is_none_or(|latest| now.as_second() - latest.created_at.as_second() >= SNAPSHOT_EVERY_SECS))
}

#[derive(db::FromRow)]
struct KeptAt {
    created_at: laravel::time::Timestamp,
}

/// What a list of versions shows; the designs themselves are large.
#[derive(db::FromRow, Serialize)]
pub struct VersionSummary {
    pub id: i64,
    pub version: i32,
    pub name: Option<String>,
    pub author: Option<String>,
    pub created_at: laravel::time::Timestamp,
}

pub async fn versions(page: &Page) -> laravel::Result<Vec<VersionSummary>> {
    let page_id = page.id as i64;
    db::query!(
        "SELECT v.id, v.version, v.name, u.name AS author, v.created_at
         FROM page_design_versions v LEFT JOIN users u ON u.id = v.created_by_id
         WHERE v.page_id = {page_id} ORDER BY v.id DESC LIMIT 200"
    )
    .select_as::<VersionSummary>()
    .await
}

pub async fn keep_version(page: &Page, design: &PageDesign, name: Option<&str>) -> laravel::Result<PageDesignVersion> {
    if name.is_some() {
        let named = PageDesignVersion::query()
            .filter(PageDesignVersion::page_id.eq(page.id) & PageDesignVersion::name.is_not_null())
            .count()
            .await?;
        if named >= MAX_NAMED_VERSIONS {
            invalid!(name => format!("A design keeps up to {MAX_NAMED_VERSIONS} named versions."));
        }
    }
    let kept = create!(PageDesignVersion {
        page_id: page.id,
        document: design.document.clone(),
        version: design.version,
        name,
        created_by_id: design.updated_by_id,
        created_at: laravel::now(),
    })
    .await?;
    let page_id = page.id as i64;
    db::query!(
        "DELETE FROM page_design_versions
         WHERE page_id = {page_id} AND name IS NULL AND id NOT IN (
             SELECT id FROM page_design_versions
             WHERE page_id = {page_id} AND name IS NULL ORDER BY id DESC LIMIT {MAX_AUTO_VERSIONS}
         )"
    )
    .delete()
    .await?;
    Ok(kept)
}

/// Gives `target` its own copy of the design of `source`, and returns the text of it. `assets` maps
/// the files of the source to their copies.
pub async fn copy(source: &Page, target: &Page, assets: &HashMap<u64, u64>) -> laravel::Result<Option<String>> {
    let Some(found) = of_page(source).await? else {
        return Ok(None);
    };
    let mut document = read(found.document)?;
    for sheet in &mut document.pages {
        for source in images_of(sheet) {
            if let Some(new) = asset_id(source).and_then(|id| assets.get(&id)) {
                *source = format!("asset:{new}");
            }
        }
    }
    create!(PageDesign {
        organization_id: target.organization_id,
        page_id: target.id,
        document: serde_json::to_value(&document)?,
        version: 1,
        updated_by_id: Some(target.owned_by_id),
    })
    .await?;
    Ok(Some(text_of(&document)))
}

pub(super) fn images_of(sheet: &mut Sheet) -> impl Iterator<Item = &mut String> {
    fn of_fill(fill: Option<&mut Fill>) -> Option<&mut String> {
        match fill {
            Some(Fill::Image(image)) => Some(&mut image.image),
            _ => None,
        }
    }
    of_fill(sheet.background.as_mut())
        .into_iter()
        .chain(sheet.elements.iter_mut().flat_map(|element| {
            let Element { src, fill, .. } = element;
            src.iter_mut().chain(of_fill(fill.as_mut()))
        }))
}

fn asset_id(source: &str) -> Option<u64> {
    source.strip_prefix("asset:")?.parse().ok()
}

fn collect_assets(value: &Value, found: &mut BTreeSet<u64>) {
    match value {
        Value::String(text) => found.extend(asset_id(text)),
        Value::Array(items) => items.iter().for_each(|item| collect_assets(item, found)),
        Value::Object(fields) => fields.values().for_each(|item| collect_assets(item, found)),
        _ => {}
    }
}

async fn ensure_own_images(page: &Page, ops: &[Op]) -> laravel::Result<()> {
    let mut wanted = BTreeSet::new();
    collect_assets(&serde_json::to_value(ops)?, &mut wanted);
    if wanted.is_empty() {
        return Ok(());
    }
    let ids: Vec<u64> = wanted.iter().copied().collect();
    let found = PageAsset::query()
        .filter(PageAsset::page_id.eq(page.id) & PageAsset::id.is_in(&ids))
        .pluck(PageAsset::id)
        .await?;
    if let Some(missing) = wanted.iter().find(|id| !found.contains(id)) {
        invalid!(ops => format!("There is no image asset:{missing} on this page. Add the image to this page first."));
    }
    Ok(())
}

/// The bytes of every picture the given sheets show.
pub async fn load_assets(page: &Page, sheets: &[Sheet]) -> laravel::Result<Assets> {
    let mut ids = BTreeSet::new();
    for sheet in sheets {
        ids.extend(images_of(&mut sheet.clone()).filter_map(|source| asset_id(source)));
    }
    let ids: Vec<u64> = ids.into_iter().collect();
    let mut loaded = Assets::new();
    if ids.is_empty() {
        return Ok(loaded);
    }
    let found = PageAsset::query()
        .filter(PageAsset::page_id.eq(page.id) & PageAsset::id.is_in(&ids))
        .get()
        .await?;
    for asset in found {
        // A picture whose file is gone leaves an empty frame; the rest of the page can still be drawn.
        match asset_bytes(&asset).await {
            Ok(bytes) => {
                loaded.insert(asset.id.to_string(), Arc::new(bytes));
            }
            Err(error) => tracing::warn!(asset_id = asset.id, %error, "Failed to read a picture of a design"),
        }
    }
    Ok(loaded)
}

async fn asset_bytes(asset: &PageAsset) -> laravel::Result<Vec<u8>> {
    if asset.storage_disk == file_storage::imported::DISK {
        return file_storage::imported::page_bytes(asset).await;
    }
    let disk = file_storage::disk_for_stored(&asset.storage_disk).await?;
    Ok(disk.get(&asset.storage_path).await?.to_vec())
}

/// Runs drawing work away from the threads that answer requests, a few pieces at a time, as each may
/// need hundreds of megabytes.
pub async fn draw<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> laravel::Result<T> {
    static SEATS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let _seat = SEATS
        .acquire()
        .await
        .map_err(|error| laravel::abort_with(503, format!("Drawing is not available: {error}")))?;
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(done)) => Ok(done),
        Ok(Err(message)) => invalid!(design => message),
        Err(error) => Err(laravel::abort_with(500, format!("Drawing stopped: {error}"))),
    }
}

/// One page as a PNG that is about `width` pixels wide.
pub async fn preview(page: &Page, document: Document, index: usize, width: f64) -> laravel::Result<Vec<u8>> {
    let fonts = fonts(page.organization_id).await?;
    let assets = load_assets(page, &document.pages[index..=index]).await?;
    draw(move || {
        let sheet = &document.pages[index];
        let (w, h) = document.size_of(sheet);
        // Tall pages are limited by their height, so long posters stay a sensible size.
        let scale = (width / w).min(width * 1.6 / h).clamp(0.02, 4.0);
        export::png(&document, sheet, &fonts, &assets, scale, false)
    })
    .await
}

/// What a designer would fix in a design.
pub async fn problems(page: &Page, document: Document) -> laravel::Result<Vec<Problem>> {
    let fonts = fonts(page.organization_id).await?;
    draw(move || Ok(check(&document, &fonts))).await
}

/// The picture outsiders see of one page. It is drawn once for a version, however many people open
/// the link.
pub async fn shared_picture(page: &Page, document: Document, version: i32, index: usize) -> laravel::Result<Vec<u8>> {
    type Key = (u64, i32, usize);
    static KEPT: Mutex<VecDeque<(Key, Arc<Vec<u8>>)>> = Mutex::new(VecDeque::new());
    let key = (page.id, version, index);
    let known = KEPT.lock().ok().and_then(|kept| {
        kept.iter()
            .find(|(of, _)| *of == key)
            .map(|(_, picture)| Arc::clone(picture))
    });
    if let Some(picture) = known {
        return Ok(picture.to_vec());
    }
    let picture = preview(page, document, index, 1600.0).await?;
    if let Ok(mut kept) = KEPT.lock() {
        kept.push_front((key, Arc::new(picture.clone())));
        kept.truncate(MAX_SHARED_PICTURES);
    }
    Ok(picture)
}

// Fonts

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FontFamily {
    pub family: String,
    pub category: String,
    pub files: Vec<FontFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FontFile {
    pub weight: u16,
    pub italic: bool,
    pub file: String,
}

fn shared() -> laravel::Result<&'static (Vec<FontFamily>, Fonts)> {
    static SHARED: OnceLock<(Vec<FontFamily>, Fonts)> = OnceLock::new();
    if let Some(found) = SHARED.get() {
        return Ok(found);
    }
    let folder = laravel::config().app.public_path("fonts/design");
    let families: Vec<FontFamily> = serde_json::from_slice(&std::fs::read(folder.join("fonts.json"))?)?;
    let mut fonts = Fonts::default();
    for family in &families {
        for file in &family.files {
            let data = std::fs::read(folder.join(&file.file))?;
            if let Err(message) = fonts.add(&family.family, file.weight, file.italic, data) {
                tracing::error!(message, "A bundled design font is unusable");
            }
        }
    }
    Ok(SHARED.get_or_init(|| (families, fonts)))
}

async fn brand_files(organization_id: u64) -> laravel::Result<Vec<DesignBrandFile>> {
    DesignBrandFile::query()
        .filter(DesignBrandFile::organization_id.eq(organization_id))
        .order_by(DesignBrandFile::id.asc())
        .get()
        .await
}

/// The bundled fonts and those the organization added.
pub async fn fonts(organization_id: u64) -> laravel::Result<Arc<Fonts>> {
    type Kept = HashMap<u64, (Vec<u64>, Arc<Fonts>)>;
    static KEPT: OnceLock<Mutex<Kept>> = OnceLock::new();
    let kept = KEPT.get_or_init(Mutex::default);

    let mut files = brand_files(organization_id).await?;
    files.retain(|file| file.kind == BrandFileKind::Font);
    let ids: Vec<u64> = files.iter().map(|file| file.id).collect();
    if let Ok(kept) = kept.lock()
        && let Some((of, fonts)) = kept.get(&organization_id)
        && *of == ids
    {
        return Ok(Arc::clone(fonts));
    }
    let mut fonts = shared()?.1.clone();
    for file in &files {
        let bytes = brand_file_bytes(file).await?;
        let _ = fonts.add(&file.name, file.weight.clamp(100, 900) as u16, file.italic, bytes);
    }
    let fonts = Arc::new(fonts);
    if let Ok(mut kept) = kept.lock() {
        kept.insert(organization_id, (ids, Arc::clone(&fonts)));
    }
    Ok(fonts)
}

// Brand

/// What an organization keeps the same across its designs.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BrandKit {
    pub colors: Vec<BrandColor>,
    pub heading_font: Option<String>,
    pub body_font: Option<String>,
    /// How the organization wants to look and sound, for people and assistants.
    pub guidance: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrandColor {
    #[serde(default)]
    pub name: String,
    pub color: String,
}

pub async fn brand_kit(organization_id: u64) -> laravel::Result<BrandKit> {
    let found = DesignBrand::query()
        .filter(DesignBrand::organization_id.eq(organization_id))
        .first()
        .await?;
    Ok(found
        .and_then(|brand| serde_json::from_value(brand.kit).ok())
        .unwrap_or_default())
}

pub async fn save_brand_kit(organization_id: u64, kit: &BrandKit) -> laravel::Result<()> {
    if kit.colors.len() > 60 || kit.guidance.chars().count() > 4_000 {
        invalid!(kit => "A brand kit holds up to 60 colors and 4000 characters of guidance.");
    }
    if let Some(bad) = kit
        .colors
        .iter()
        .find(|color| !compasify_design::is_color(&color.color))
    {
        invalid!(kit => format!("\"{}\" is not a color. Write it like #1d4ed8.", bad.color));
    }
    let known = fonts(organization_id).await?;
    if let Some(bad) = [&kit.heading_font, &kit.body_font]
        .into_iter()
        .flatten()
        .find(|font| !known.has(font))
    {
        invalid!(kit => format!("The font \"{bad}\" is not available."));
    }
    let value = serde_json::to_value(kit)?;
    let found = DesignBrand::query()
        .filter(DesignBrand::organization_id.eq(organization_id))
        .first()
        .await?;
    match found {
        Some(mut brand) => update!(brand { kit: value }).await?,
        None => {
            create!(DesignBrand {
                organization_id,
                kit: value,
            })
            .await?;
        }
    }
    Ok(())
}

/// Every font a design of the organization can use. `url_of` says where to load one it added itself.
pub async fn font_families(organization_id: u64, url_of: impl Fn(u64) -> String) -> laravel::Result<Vec<Value>> {
    let files = brand_files(organization_id).await?;
    font_families_of(&files, url_of)
}

/// A font the organization added; `None` for its other files and those of others.
pub async fn brand_font(organization_id: u64, id: u64) -> laravel::Result<Option<DesignBrandFile>> {
    Ok(DesignBrandFile::find(id)
        .await?
        .filter(|file| file.organization_id == organization_id && file.kind == BrandFileKind::Font))
}

fn font_families_of(files: &[DesignBrandFile], url_of: impl Fn(u64) -> String) -> laravel::Result<Vec<Value>> {
    let mut families: Vec<Value> = Vec::new();
    for file in files.iter().filter(|file| file.kind == BrandFileKind::Font) {
        let entry = json!({
            "weight": file.weight,
            "italic": file.italic,
            "url": url_of(file.id),
            "id": file.id,
        });
        match families.iter_mut().find(|family| family["family"] == file.name) {
            Some(family) => {
                if let Some(files) = family["files"].as_array_mut() {
                    files.push(entry);
                }
            }
            None => families.push(json!({ "family": file.name, "category": "brand", "files": [entry] })),
        }
    }
    for family in &shared()?.0 {
        let files: Vec<Value> = family
            .files
            .iter()
            .map(|file| {
                json!({
                    "weight": file.weight,
                    "italic": file.italic,
                    "url": format!("/fonts/design/{}", file.file),
                })
            })
            .collect();
        families.push(json!({ "family": family.family, "category": family.category, "files": files }));
    }
    Ok(families)
}

/// The kit, its files and every font a design of the organization can use.
pub async fn brand(organization_id: u64) -> laravel::Result<Value> {
    let files = brand_files(organization_id).await?;
    let families = font_families_of(&files, |id| format!("/design/brand/files/{id}"))?;
    let logos: Vec<Value> = files
        .iter()
        .filter(|file| file.kind == BrandFileKind::Logo)
        .map(|file| json!({ "id": file.id, "name": file.name, "url": format!("/design/brand/files/{}", file.id) }))
        .collect();
    Ok(json!({ "kit": brand_kit(organization_id).await?, "logos": logos, "fonts": families }))
}

pub struct NewBrandFile<'a> {
    pub kind: BrandFileKind,
    pub name: &'a str,
    pub weight: i32,
    pub italic: bool,
    pub bytes: Vec<u8>,
}

pub async fn add_brand_file(
    organization_id: u64,
    actor: &User,
    file: NewBrandFile<'_>,
) -> laravel::Result<DesignBrandFile> {
    let (mime_type, extension) = match file.kind {
        BrandFileKind::Font => {
            if let Err(message) = Fonts::default().add(file.name, 400, false, file.bytes.clone()) {
                invalid!(file => format!("{message} Upload a .ttf or .otf file."));
            }
            ("font/ttf", "ttf")
        }
        BrandFileKind::Logo => match image_kind(&file.bytes) {
            Some(kind) => kind,
            None => invalid!(file => "A logo must be a PNG, JPEG, GIF or WebP picture."),
        },
    };
    let settings = file_storage::resolve_settings().await?;
    let size = file.bytes.len();
    if let Err(message) = file_storage::enforce_limits(
        organization_id,
        size as u64,
        file_storage::UploadPolicy::PageAsset,
        &settings,
    )
    .await?
    {
        invalid!(file => message);
    }
    let (storage_disk, disk) = file_storage::active_disk(&settings)?;
    let storage_path = format!(
        "design-brand/{organization_id}/{}.{extension}",
        laravel::str::random(24)
    );
    disk.put(&storage_path, &file.bytes).await?;
    create!(DesignBrandFile {
        organization_id,
        kind: file.kind,
        name: file.name,
        weight: file.weight.clamp(100, 900),
        italic: file.italic,
        storage_disk: &storage_disk,
        storage_path: &storage_path,
        mime_type,
        size_bytes: size as i64,
        uploaded_by_id: Some(actor.id),
        created_at: laravel::now(),
    })
    .await
}

pub async fn brand_file_bytes(file: &DesignBrandFile) -> laravel::Result<Vec<u8>> {
    let disk = file_storage::disk_for_stored(&file.storage_disk).await?;
    Ok(disk.get(&file.storage_path).await?.to_vec())
}

fn image_kind(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some(("image/png", "png")),
        [0xff, 0xd8, ..] => Some(("image/jpeg", "jpg")),
        [b'G', b'I', b'F', b'8', ..] => Some(("image/gif", "gif")),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(("image/webp", "webp")),
        _ => None,
    }
}

// Pictures

/// Keeps a picture with the page, so the design still shows it when the original is gone.
/// Whether `add_image` takes this file.
pub fn is_picture(bytes: &[u8]) -> bool {
    image_kind(bytes).is_some() && export::can_open(bytes)
}

pub async fn add_image(page: &Page, actor: &User, name: &str, bytes: &[u8]) -> laravel::Result<PageAsset> {
    let Some((mime, extension)) = image_kind(bytes) else {
        invalid!(url => "This is not a PNG, JPEG, GIF or WebP picture. Add an SVG drawing as an svg element.");
    };
    if !export::can_open(bytes) {
        invalid!(url => "This picture has more than 60 megapixels or cannot be read. Make it smaller first.");
    }
    let stem: String = name
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .split(['?', '#', '.'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .take(80)
        .collect();
    let stem = if stem.trim().is_empty() { "image" } else { stem.trim() };
    docs::store_asset_bytes(page, actor.id, &format!("{stem}.{extension}"), mime, bytes).await
}

pub fn image_dto(asset: &PageAsset, bytes: &[u8]) -> Value {
    let (width, height) = compasify_design::image_size(bytes).unwrap_or((0.0, 0.0));
    json!({
        "id": asset.id,
        "src": format!("asset:{}", asset.id),
        "url": asset.url(),
        "filename": asset.filename,
        "width": width,
        "height": height,
    })
}

async fn fetch(url: &str, accept: &str, limit: usize) -> Result<Vec<u8>, String> {
    const TIMEOUT: Duration = Duration::from_secs(20);
    let target = SsrfPolicy::strict()
        .validate_http_url_with_dns(url.trim())
        .await
        .map_err(|error| format!("This address cannot be opened: {error}"))?;
    let client = SelfHostedHttpClient::build_client(
        &SelfHostedTlsConfig {
            custom_ca_pem: None,
            allow_insecure_tls: false,
            timeout_secs: TIMEOUT.as_secs(),
        },
        Some(&target),
    )
    .map_err(|error| error.to_string())?;
    let request = client
        .get(&target.url)
        .header("Accept", accept)
        .header("User-Agent", "Mozilla/5.0 (compatible; DesignImport/1.0)");
    let mut response = tokio::time::timeout(TIMEOUT, request.send())
        .await
        .map_err(|_| "The address did not answer in time.".to_owned())?
        .map_err(|error| format!("The address could not be read: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "The address answered with HTTP {}.",
            response.status().as_u16()
        ));
    }
    let mut bytes = Vec::new();
    while let Some(part) = tokio::time::timeout(TIMEOUT, response.chunk())
        .await
        .map_err(|_| "The address did not answer in time.".to_owned())?
        .map_err(|error| format!("The address could not be read: {error}"))?
    {
        bytes.extend_from_slice(&part);
        if bytes.len() > limit {
            return Err("The file is too large.".to_owned());
        }
    }
    Ok(bytes)
}

pub async fn fetch_image(url: &str) -> Result<Vec<u8>, String> {
    fetch(url, "image/png, image/jpeg, image/webp, image/gif", MAX_IMAGE_BYTES).await
}

#[derive(Clone, Debug, Serialize)]
pub struct Photo {
    pub title: String,
    pub creator: String,
    /// The full picture; pass it on to add it to a page.
    pub url: String,
    pub thumbnail: String,
    pub width: u64,
    pub height: u64,
    pub source: String,
}

/// Photos anyone may use for anything without naming the author.
pub async fn search_photos(query: &str, page: u32, shape: Option<&str>) -> Result<Vec<Photo>, String> {
    let mut url = url::Url::parse("https://api.openverse.org/v1/images/").map_err(|error| error.to_string())?;
    url.query_pairs_mut()
        .append_pair("q", query)
        .append_pair("license", "cc0,pdm")
        .append_pair("category", "photograph")
        .append_pair("page_size", "20")
        .append_pair("page", &page.max(1).to_string());
    if let Some(shape @ ("tall" | "wide" | "square")) = shape {
        url.query_pairs_mut().append_pair("aspect_ratio", shape);
    }
    let bytes = fetch(url.as_str(), "application/json", 4 * 1024 * 1024)
        .await
        .map_err(|error| format!("Photo search is not available: {error}"))?;
    let answer: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    let text = |item: &Value, key: &str| item[key].as_str().unwrap_or_default().to_owned();
    Ok(answer["results"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|item| Photo {
            title: text(item, "title"),
            creator: text(item, "creator"),
            url: text(item, "url"),
            thumbnail: text(item, "thumbnail"),
            width: item["width"].as_u64().unwrap_or_default(),
            height: item["height"].as_u64().unwrap_or_default(),
            source: text(item, "foreign_landing_url"),
        })
        .filter(|photo| photo.url.starts_with("https://"))
        .collect())
}

// Icons

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Icon {
    pub name: String,
    pub style: String,
    #[serde(skip_serializing)]
    pub tags: String,
    pub svg: String,
}

impl Icon {
    /// What an element's `icon` field calls it.
    fn key(&self) -> String {
        match self.style.as_str() {
            "line" => self.name.clone(),
            style => format!("{style}/{}", self.name),
        }
    }

    fn drawing(&self) -> String {
        match self.style.as_str() {
            "line" => format!(
                r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
                self.svg
            ),
            _ => format!(r#"<svg viewBox="0 0 256 256" fill="currentColor">{}</svg>"#, self.svg),
        }
    }
}

fn icons() -> laravel::Result<&'static [Icon]> {
    static ICONS: OnceLock<Vec<Icon>> = OnceLock::new();
    if let Some(found) = ICONS.get() {
        return Ok(found);
    }
    let file = laravel::config().app.public_path("design/icons.json");
    let icons = serde_json::from_slice(&std::fs::read(file)?)?;
    Ok(ICONS.get_or_init(|| icons))
}

/// Icons whose name or tags hold every word of the query, names first.
pub fn search_icons(query: &str, style: Option<&str>, limit: usize) -> laravel::Result<Vec<Value>> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut found: Vec<(u8, &Icon)> = icons()?
        .iter()
        .filter(|icon| style.is_none_or(|style| icon.style == style))
        .filter_map(|icon| {
            let ranks = words.iter().map(|word| {
                if icon.name == *word {
                    0
                } else if icon.name.split('-').any(|part| part == word) {
                    1
                } else if icon.name.contains(word.as_str()) {
                    2
                } else if icon.tags.split(' ').any(|tag| tag == word) {
                    3
                } else if icon.tags.contains(word.as_str()) {
                    4
                } else {
                    u8::MAX
                }
            });
            let worst = ranks.max().unwrap_or(0);
            (worst < u8::MAX).then_some((worst, icon))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    Ok(found
        .into_iter()
        .take(limit)
        .map(|(_, icon)| json!({ "icon": icon.key(), "style": icon.style, "svg": icon.drawing() }))
        .collect())
}

/// The drawing of an icon. Assistants often guess a name, so the closest one is used when no icon
/// has exactly that name.
fn icon(key: &str) -> laravel::Result<Option<String>> {
    let icons = icons()?;
    if let Some(exact) = icons.iter().find(|icon| icon.key() == key) {
        return Ok(Some(exact.drawing()));
    }
    let (style, name) = key.split_once('/').unwrap_or(("line", key));
    let words = name.replace(['-', '_'], " ").to_lowercase();
    let queries = std::iter::once(words.as_str()).chain(words.split_whitespace());
    for query in queries.filter(|query| query.len() > 2) {
        for style in [Some(style), None] {
            if let Some(found) = search_icons(query, style, 1)?.first() {
                return Ok(found["svg"].as_str().map(str::to_owned));
            }
        }
    }
    Ok(None)
}

/// Reads operations as assistants and people write them. An svg element may name an `icon`, and an
/// image a `photo` to search for or a `url` to fetch, instead of the drawing or file itself.
pub async fn read_ops(page: &Page, actor: &User, mut ops: Value) -> laravel::Result<Vec<Op>> {
    let mut photos = 0;
    let Some(items) = ops.as_array_mut() else {
        invalid!(ops => "Send the operations as a list.");
    };
    for item in items {
        let mut elements: Vec<&mut Value> = Vec::new();
        if let Some(fields) = item.as_object_mut() {
            for (key, value) in fields.iter_mut() {
                match (key.as_str(), value) {
                    ("elements", Value::Array(list)) => elements.extend(list),
                    ("page", Value::Object(page)) => {
                        if let Some(Value::Array(list)) = page.get_mut("elements") {
                            elements.extend(list);
                        }
                    }
                    ("element" | "set", value) => elements.push(value),
                    _ => {}
                }
            }
        }
        for element in elements.into_iter().filter_map(Value::as_object_mut) {
            if let Some(Value::String(key)) = element.remove("icon") {
                match icon(&key)? {
                    Some(svg) => element.insert("svg".to_owned(), json!(svg)),
                    None => invalid!(ops => format!("There is no icon \"{key}\". Search the icons first.")),
                };
            }
            let photo = element.remove("photo");
            let url = element.remove("url");
            if photo.is_some() || url.is_some() {
                photos += 1;
                if photos > MAX_PHOTOS_PER_EDIT {
                    invalid!(ops => format!("Add up to {MAX_PHOTOS_PER_EDIT} photos at a time."));
                }
            }
            let found = match (photo, url) {
                (Some(Value::String(query)), _) => match find_photo(&query, element).await {
                    Ok(found) => Some((query, found)),
                    Err(message) => invalid!(ops => message),
                },
                (_, Some(Value::String(url))) => match fetch_image(&url).await {
                    Ok(bytes) => Some((url, bytes)),
                    Err(message) => invalid!(ops => format!("{url}: {message}")),
                },
                _ => None,
            };
            if let Some((name, bytes)) = found {
                let asset = add_image(page, actor, &name, &bytes).await?;
                element.insert("src".to_owned(), json!(format!("asset:{}", asset.id)));
            }
        }
    }
    let mut parsed = match parse(ops) {
        Ok(parsed) => parsed,
        Err(message) => invalid!(ops => message),
    };
    fill_ratios(page, &mut parsed).await?;
    Ok(parsed)
}

/// What to search for when a description finds nothing: the collection wants every word to match, so
/// long descriptions find no photo at all.
fn simpler(query: &str) -> Vec<String> {
    const SMALL: [&str; 12] = [
        "a", "an", "the", "of", "in", "on", "at", "with", "and", "around", "near", "for",
    ];
    let words: Vec<&str> = query
        .split_whitespace()
        .filter(|word| !SMALL.contains(&word.to_lowercase().as_str()))
        .collect();
    let mut tries = vec![query.to_owned()];
    for (from, to) in [(0, 3), (1, 3), (0, 2), (0, 1)] {
        if let Some(part) = words.get(from..to.min(words.len())).filter(|part| !part.is_empty()) {
            let part = part.join(" ");
            if !tries.contains(&part) {
                tries.push(part);
            }
        }
    }
    tries
}

async fn find_photo(query: &str, element: &serde_json::Map<String, Value>) -> Result<Vec<u8>, String> {
    let side = |key: &str| element.get(key).and_then(Value::as_f64);
    let shape = match (side("w"), side("h")) {
        (Some(w), Some(h)) if w > h * 1.2 => Some("wide"),
        (Some(w), Some(h)) if h > w * 1.2 => Some("tall"),
        _ => None,
    };
    let mut found = search_photos(query, 1, shape).await?;
    for words in simpler(query) {
        if !found.is_empty() {
            break;
        }
        found = search_photos(&words, 1, None).await?;
    }
    // An address of the collection may be gone; the next one usually works.
    for photo in found.iter().take(4) {
        if let Ok(bytes) = fetch_image(&photo.url).await
            && image_kind(&bytes).is_some()
        {
            return Ok(bytes);
        }
    }
    Err(format!(
        "No free photo was found for \"{query}\". Try simpler English words."
    ))
}

/// Images are written without knowing their proportions, which decide how they are cut and how tall
/// they are when no height is given.
async fn fill_ratios(page: &Page, ops: &mut [Op]) -> laravel::Result<()> {
    let mut known: HashMap<u64, Option<f64>> = HashMap::new();
    for op in ops {
        let elements = match op {
            Op::Add { elements, .. } => elements,
            Op::AddPage { page, .. } => &mut page.elements,
            Op::Update { set, .. } => {
                if let Some(id) = set.get("src").and_then(Value::as_str).and_then(asset_id)
                    && !set.contains_key("ratio")
                {
                    let ratio = ratio_of(page, id, &mut known).await?;
                    set.insert("ratio".to_owned(), json!(ratio));
                }
                continue;
            }
            _ => continue,
        };
        for element in elements.iter_mut().filter(|element| element.kind == Kind::Image) {
            if element.ratio.is_none()
                && let Some(id) = element.src.as_deref().and_then(asset_id)
            {
                element.ratio = ratio_of(page, id, &mut known).await?;
            }
        }
    }
    Ok(())
}

async fn ratio_of(page: &Page, id: u64, known: &mut HashMap<u64, Option<f64>>) -> laravel::Result<Option<f64>> {
    if let Some(ratio) = known.get(&id) {
        return Ok(*ratio);
    }
    let asset = PageAsset::query()
        .filter(PageAsset::page_id.eq(page.id) & PageAsset::id.eq(id))
        .first()
        .await?;
    let ratio = match asset {
        Some(asset) => compasify_design::image_size(&asset_bytes(&asset).await?)
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .map(|(w, h)| (w / h * 10_000.0).round() / 10_000.0),
        None => None,
    };
    known.insert(id, ratio);
    Ok(ratio)
}
