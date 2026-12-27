use std::collections::HashSet;
use std::io::Write;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use compasify_core::services::org_context::ensure_user_has_organization;
use compasify_design::export::{self, PdfOptions};
use compasify_design::{Document, Op};
use laravel::http::{Created, Response, UploadedFile};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Map, Value, json};

use crate::http::guards;
use crate::http::handlers::api_v1::docs::{enforce_agent_docs_write, ensure_api_page_token_scope};
use crate::http::handlers::page_ai::map_ai_error;
use crate::models::{
    BrandFileKind, DesignBrandFile, OrganizationPolicy, Page, PageAccess, PageContentType, PageDesignVersion,
    PagePolicy, PageSpacePolicy, Project, User,
};
use crate::services::docs::{self, NewSpacePage};
use crate::services::docs_designs::{self, BrandKit, Edited, NewBrandFile};
use crate::services::{design_library, docs_design_assist, docs_permissions, docs_presentations, docs_spaces};

const MAX_REPORTED_PROBLEMS: usize = 40;
/// About ninety A4 pages at 300 dots per inch.
const MAX_EXPORT_PIXELS: f64 = 800_000_000.0;

fn ensure_design(page: &Page) -> laravel::Result<()> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    if !page.content_type.is_design() {
        invalid!(design => "This page is not a design.");
    }
    Ok(())
}

async fn may_view(user: &User, page: &Page, request: &Request) -> laravel::Result<()> {
    ensure_api_page_token_scope(page, request).await?;
    user.authorize(PagePolicy::view, page).await?;
    ensure_design(page)
}

async fn may_edit(user: &User, page: &Page, request: &Request) -> laravel::Result<()> {
    ensure_api_page_token_scope(page, request).await?;
    enforce_agent_docs_write(user, page.organization_id, page.project_id().await?, None, request).await?;
    user.authorize(PagePolicy::update, page).await?;
    ensure_design(page)
}

/// Pages by number, id or range: `2`, `1,3-5`, `p7`. Everything when nothing is asked for.
fn picked(document: &Document, wanted: Option<&str>) -> laravel::Result<Vec<usize>> {
    let Some(wanted) = wanted.map(str::trim).filter(|wanted| !wanted.is_empty()) else {
        return Ok((0..document.pages.len()).collect());
    };
    let mut found = Vec::new();
    for part in wanted.split(',').map(str::trim) {
        let number = |text: &str| {
            text.parse::<usize>()
                .ok()
                .filter(|number| (1..=document.pages.len()).contains(number))
        };
        if let Some(index) = document.pages.iter().position(|sheet| sheet.id == part) {
            found.push(index);
        } else if let Some(number) = number(part) {
            found.push(number - 1);
        } else if let Some((from, to)) = part.split_once('-')
            && let (Some(from), Some(to)) = (number(from), number(to))
        {
            found.extend(from.min(to) - 1..from.max(to));
        } else {
            invalid!(page => format!("There is no page \"{part}\"; the design has {}.", document.pages.len()));
        }
    }
    // Each page once, in the order they were asked for.
    let mut seen = HashSet::new();
    found.retain(|index| seen.insert(*index));
    Ok(found)
}

fn outline(document: &Document) -> Value {
    document
        .pages
        .iter()
        .enumerate()
        .map(|(index, sheet)| {
            json!({ "number": index + 1, "id": sheet.id, "name": sheet.name, "elements": sheet.elements.len() })
        })
        .collect()
}

#[laravel::query]
pub struct ShowDesignQuery {
    /// Only these pages in full.
    pub page: Option<String>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<ShowDesignQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    may_view(&user, &page, &request).await?;
    let (mut document, version) = docs_designs::document(&page).await?;
    let outline = outline(&document);
    if query.page.is_some() {
        let wanted = picked(&document, query.page.as_deref())?;
        document.pages = wanted.into_iter().map(|index| document.pages[index].clone()).collect();
    }
    Ok(Json(json!({
        "version": version,
        "title": page.title,
        "outline": outline,
        "document": document,
    })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditDesignInput {
    pub ops: Value,
    /// Names the browser tab that makes the edit.
    #[validate(max_length(64))]
    pub client: Option<String>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<EditDesignInput>,
) -> laravel::Result<Json<Value>> {
    let (input, request) = input.into_parts();
    may_edit(&user, &page, &request).await?;
    let is_browser = input.client.is_some();
    let ops = docs_designs::read_ops(&page, &user, input.ops).await?;
    let edited = docs_designs::edit(&page, &user, ops, input.client).await?;
    if is_browser {
        return Ok(Json(json!({ "version": edited.version, "ops": edited.ops })));
    }
    Ok(Json(report(&page, &edited).await?))
}

/// What an assistant needs to go on: where things ended up and what is still wrong.
async fn report(page: &Page, edited: &Edited) -> laravel::Result<Value> {
    let mut touched: Vec<&str> = Vec::new();
    for op in &edited.ops {
        match op {
            Op::Add { elements, .. } => touched.extend(elements.iter().map(|element| element.id.as_str())),
            Op::AddPage { page, .. } => touched.extend(page.elements.iter().map(|element| element.id.as_str())),
            Op::Update { ids, .. } => touched.extend(ids.iter().map(String::as_str)),
            _ => {}
        }
    }
    let boxes: Map<String, Value> = edited
        .document
        .elements()
        .filter(|element| touched.contains(&element.id.as_str()))
        .take(300)
        .map(|element| (element.id.clone(), json!([element.x, element.y, element.w, element.h])))
        .collect();
    let problems = docs_designs::problems(page, edited.document.clone()).await?;
    Ok(json!({
        "page_id": page.id,
        "url": page.url_for(page.project_id().await?),
        "version": edited.version,
        "pages": outline(&edited.document),
        "boxes": boxes,
        "problems": &problems[..problems.len().min(MAX_REPORTED_PROBLEMS)],
        "problem_count": problems.len(),
    }))
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateDesignInput {
    /// The project it belongs to. Without one it goes to the designs outside projects.
    pub project_id: Option<u64>,
    #[validate(max_length(64))]
    pub project_key: Option<String>,
    /// Shows the design on this issue.
    #[validate(max_length(64))]
    pub issue_key: Option<String>,
    #[validate(required, max_length(500))]
    pub title: String,
    /// `design` for print and posts, or `interface` for screens, which has no paper size.
    #[validate(max_length(20))]
    pub kind: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    #[validate(max_length(4))]
    pub unit: Option<String>,
    pub ops: Option<Value>,
    pub agent_run_id: Option<u64>,
}

/// The operation that gives a new design its size, once it is known to work.
fn sized(fonts: &compasify_design::Fonts, set: Map<String, Value>) -> Result<Vec<Op>, String> {
    let ops = compasify_design::parse(json!([{ "op": "update_design", "set": set }]))?;
    let mut context = compasify_design::Context {
        fonts,
        new_id: &mut || laravel::str::random(8),
        strict: true,
    };
    compasify_design::apply(&Document::default(), ops.clone(), &mut context)?;
    Ok(ops)
}

/// Makes a design page and, in the same call, what is on it.
pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<CreateDesignInput>,
) -> laravel::Result<Created<Value>> {
    let (input, request) = input.into_parts();
    let org = ensure_user_has_organization(&mut user).await?;
    let wanted = input.project_id.map(|id| id.to_string()).or(input.project_key);
    let space = match wanted.as_deref().map(str::trim).filter(|key| !key.is_empty()) {
        Some(key) => docs_spaces::resolve_space(org.id, key).await?.or_abort(404)?,
        None => docs_spaces::ensure_default_workspace_space(org.id, user.id).await?,
    };
    let project = match space.project_id {
        Some(id) => Project::find(id).await?,
        None => None,
    };
    if let Some(allowed) = guards::token_allowed_project_ids(&request)
        && space.project_id.is_none_or(|id| !allowed.contains(&id))
    {
        return Err(laravel::abort_with(
            403,
            "API token is not authorized for this project.",
        ));
    }
    enforce_agent_docs_write(
        &user,
        space.organization_id,
        space.project_id,
        input.agent_run_id,
        &request,
    )
    .await?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    if !docs_permissions::can_create_in_space(&user, &space, None).await? {
        return Err(laravel::abort_with(
            403,
            "You do not have permission to create designs here.",
        ));
    }

    let content_type = match input.kind.as_deref() {
        None | Some("design") => PageContentType::Design,
        Some("interface") => PageContentType::Interface,
        Some(_) => invalid!(kind => "Kind must be design or interface."),
    };
    let issue_id = match input.issue_key.as_deref().map(str::trim).filter(|key| !key.is_empty()) {
        Some(key) => {
            let host = crate::host::current();
            let key = key.to_ascii_uppercase();
            let issue = host
                .resolve_issue_keys(org.id, std::slice::from_ref(&key))
                .await?
                .remove(&key);
            match issue {
                Some(issue) if host.can_link_issue(&user, issue.id).await? => Some(issue.id),
                _ => invalid!(issue_key => "There is no such issue, or you cannot add to it."),
            }
        }
        None => None,
    };

    // Sides are given in the unit; a design counts whole pixels at 96 per inch.
    let pixels = match input.unit.as_deref() {
        Some("mm") => 96.0 / 25.4,
        Some("cm") => 96.0 / 2.54,
        Some("in") => 96.0,
        _ => 1.0,
    };
    let mut set = Map::new();
    for (key, side) in [("width", input.width), ("height", input.height)] {
        if let Some(side) = side {
            set.insert(key.to_owned(), json!((side * pixels).round()));
        }
    }
    if set.contains_key("width") || input.unit.is_some() {
        set.insert("unit".to_owned(), json!(input.unit.as_deref().unwrap_or("px")));
    }
    // Checked before there is a page, so a mistake does not leave an empty one behind.
    let fonts = docs_designs::fonts(space.organization_id).await?;
    let ready = match sized(&fonts, set) {
        Ok(ready) => ready,
        Err(message) => invalid!(width => message),
    };

    let page = docs::create_page_in_space(
        &user,
        NewSpacePage {
            organization_id: space.organization_id,
            space: &space,
            project: project.as_ref(),
            parent_id: None,
            title: input.title,
            icon_emoji: None,
            cover_color: None,
            access: PageAccess::Public,
            content_type,
            content_json: None,
            external: None,
        },
    )
    .await?;
    if let Some(issue_id) = issue_id {
        design_library::show_on_issue(&user, &page, issue_id).await?;
    }
    if content_type == PageContentType::Interface {
        let url = page.url_for(project.as_ref().map(|project| project.id));
        return Ok(Created(json!({ "page_id": page.id, "url": url })));
    }
    let edited = docs_designs::edit(&page, &user, ready, None).await?;
    let mut answer = report(&page, &edited).await?;
    if let Some(ops) = input.ops {
        // The page stays when this fails, so the work can go on with design_edit.
        let done = async {
            let ops = docs_designs::read_ops(&page, &user, ops).await?;
            docs_designs::edit(&page, &user, ops, None).await
        };
        match done.await {
            Ok(edited) => answer = report(&page, &edited).await?,
            Err(error) => {
                answer["error"] = json!(format!(
                    "The page was made, but its content was not added. Send corrected operations with design_edit. {error}"
                ));
            }
        }
    }
    Ok(Created(answer))
}

pub async fn problems(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    may_view(&user, &page, &request).await?;
    let (document, version) = docs_designs::document(&page).await?;
    Ok(Json(
        json!({ "version": version, "problems": docs_designs::problems(&page, document).await? }),
    ))
}

#[laravel::query]
pub struct PreviewQuery {
    pub page: Option<String>,
    pub width: Option<f64>,
    /// The version the picture is for, so that the browser can keep it.
    pub v: Option<i32>,
}

pub async fn preview(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<PreviewQuery>,
    request: Request,
) -> laravel::Result<Response> {
    may_view(&user, &page, &request).await?;
    let (document, version) = docs_designs::document(&page).await?;
    let index = picked(&document, query.page.as_deref())?[0];
    let width = query.width.unwrap_or(1000.0).clamp(64.0, 2000.0);
    let png = docs_designs::preview(&page, document, index, width).await?;
    let cache = if query.v == Some(version) {
        "private, max-age=604800"
    } else {
        "private, no-store"
    };
    Ok(Response::new(png)
        .with_header("content-type", "image/png")
        .with_header("cache-control", cache))
}

#[laravel::query]
pub struct ExportDesignQuery {
    pub format: Option<String>,
    pub page: Option<String>,
    /// 1 is the size on screen; 3.125 is 300 dots per inch.
    pub scale: Option<f64>,
    pub quality: Option<u8>,
    pub transparent: Option<bool>,
    pub bleed: Option<bool>,
    pub crop_marks: Option<bool>,
}

pub async fn export(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<ExportDesignQuery>,
    request: Request,
) -> laravel::Result<Response> {
    may_view(&user, &page, &request).await?;
    user.authorize(PagePolicy::export, &page).await?;
    let (mut document, _) = docs_designs::document(&page).await?;
    let wanted = picked(&document, query.page.as_deref())?;
    document.pages = wanted.into_iter().map(|index| document.pages[index].clone()).collect();
    let (extension, mime) = match query.format.as_deref().unwrap_or("pdf") {
        "pdf" => ("pdf", "application/pdf"),
        "png" => ("png", "image/png"),
        "jpg" | "jpeg" => ("jpg", "image/jpeg"),
        "svg" => ("svg", "image/svg+xml"),
        "pptx" => (
            "pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        _ => invalid!(format => "Format must be pdf, png, jpg, svg or pptx."),
    };
    let fonts = docs_designs::fonts(page.organization_id).await?;
    let assets = docs_designs::load_assets(&page, &document.pages).await?;
    let title = page.title.clone();
    let scale = query.scale.unwrap_or(2.0).clamp(0.1, 8.0);
    if matches!(extension, "png" | "jpg") {
        let pixels: f64 = document
            .pages
            .iter()
            .map(|sheet| export::pixels(&document, sheet, scale))
            .sum();
        if pixels > MAX_EXPORT_PIXELS {
            invalid!(scale => "These are too many large pictures for one file. Export fewer pages or a smaller size.");
        }
    }
    let quality = query.quality.unwrap_or(90).clamp(10, 100);
    let transparent = query.transparent.unwrap_or_default();
    let print = PdfOptions {
        bleed: query.bleed.unwrap_or_default(),
        crop_marks: query.crop_marks.unwrap_or_default(),
    };
    let (body, extension, mime) = docs_designs::draw(move || {
        if extension == "pdf" {
            let pages: Vec<_> = document.pages.iter().collect();
            return Ok((
                export::pdf(&document, &pages, &title, &fonts, &assets, print)?,
                extension,
                mime,
            ));
        }
        if extension == "pptx" {
            return Ok((compasify_slides::write(&document, &fonts, &assets)?, extension, mime));
        }
        let mut files = Vec::new();
        for sheet in &document.pages {
            files.push(match extension {
                "png" => export::png(&document, sheet, &fonts, &assets, scale, transparent)?,
                "jpg" => export::jpeg(&document, sheet, &fonts, &assets, scale, quality)?,
                _ => export::svg(&document, sheet, &fonts, &assets, |bytes| STANDARD.encode(bytes)).into_bytes(),
            });
        }
        if files.len() == 1 {
            return Ok((files.remove(0), extension, mime));
        }
        Ok((
            zipped(files, extension).map_err(|error| error.to_string())?,
            "zip",
            "application/zip",
        ))
    })
    .await?;
    let ascii: String = page
        .title
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
        .take(80)
        .collect();
    let full: String = url::form_urlencoded::byte_serialize(page.title.as_bytes()).collect();
    Ok(Response::new(body).with_header("content-type", mime).with_header(
        "content-disposition",
        format!(
            "attachment; filename=\"{ascii}.{extension}\"; filename*=UTF-8''{}.{extension}",
            full.replace('+', "%20")
        ),
    ))
}

fn zipped(files: Vec<Vec<u8>>, extension: &str) -> zip::result::ZipResult<Vec<u8>> {
    let mut archive = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (index, file) in files.into_iter().enumerate() {
        archive.start_file(
            format!("{:02}.{extension}", index + 1),
            zip::write::SimpleFileOptions::default(),
        )?;
        archive.write_all(&file)?;
    }
    Ok(archive.finish()?.into_inner())
}

#[laravel::input]
#[validate(authenticated)]
pub struct AddImageInput {
    #[validate(max_length(4000))]
    pub url: Option<String>,
    /// The file itself, as base64.
    pub data: Option<String>,
    #[validate(max_length(200))]
    pub name: Option<String>,
    /// A logo of the brand kit.
    pub logo_id: Option<u64>,
}

pub async fn add_image(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<AddImageInput>,
) -> laravel::Result<Created<Value>> {
    let (input, request) = input.into_parts();
    may_edit(&user, &page, &request).await?;
    let (name, bytes) = if let Some(url) = input.url {
        match docs_designs::fetch_image(&url).await {
            Ok(bytes) => (input.name.unwrap_or(url), bytes),
            Err(message) => invalid!(url => message),
        }
    } else if let Some(data) = input.data {
        let raw = data.rsplit("base64,").next().unwrap_or_default().trim();
        match STANDARD.decode(raw) {
            Ok(bytes) => (input.name.unwrap_or_default(), bytes),
            Err(_) => invalid!(data => "The picture is not valid base64."),
        }
    } else if let Some(id) = input.logo_id {
        let logo = DesignBrandFile::find(id).await?.or_abort(404)?;
        if logo.organization_id != page.organization_id {
            return Err(laravel::abort(404));
        }
        (logo.name.clone(), docs_designs::brand_file_bytes(&logo).await?)
    } else {
        invalid!(url => "Give the address of a picture.");
    };
    let asset = docs_designs::add_image(&page, &user, &name, &bytes).await?;
    Ok(Created(docs_designs::image_dto(&asset, &bytes)))
}

#[laravel::input]
#[validate(authenticated)]
pub struct AssistInput {
    #[validate(required, max_length(4000))]
    pub prompt: String,
    #[validate(max_length(64))]
    pub sheet: Option<String>,
    pub ids: Option<Vec<String>>,
    #[validate(max_length(64))]
    pub client: Option<String>,
}

pub async fn assist(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<AssistInput>,
) -> laravel::Result<Response> {
    let (input, request) = input.into_parts();
    may_edit(&user, &page, &request).await?;
    let answer = docs_design_assist::design(
        &page,
        &user,
        docs_design_assist::Request {
            prompt: &input.prompt,
            sheet: input.sheet.as_deref().unwrap_or_default(),
            ids: &input.ids.unwrap_or_default(),
            client: input.client,
        },
    )
    .await;
    match answer {
        Ok(answer) => Ok(Json(json!({
            "version": answer.version,
            "undo": answer.undo,
            "problems": answer.problems,
        }))
        .into_response()),
        Err(error) => map_ai_error(error),
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct ImportSlidesInput {
    #[validate(required, file)]
    pub file: UploadedFile,
}

/// Puts the slides of a PowerPoint file in the place of what is there, and names what was lost.
pub async fn import(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<ImportSlidesInput>,
) -> laravel::Result<Json<Value>> {
    let (input, request) = input.into_parts();
    may_edit(&user, &page, &request).await?;
    let file = input.file.bytes().await?.to_vec();
    let (edited, lost) = docs_presentations::import(&page, &user, file).await?;
    Ok(Json(
        json!({ "version": edited.version, "undo": edited.undo, "lost": lost }),
    ))
}

// Versions

pub async fn versions(
    Authenticated(user): Authenticated<User>,
    page: Page,
    request: Request,
) -> laravel::Result<Json<Value>> {
    may_view(&user, &page, &request).await?;
    Ok(Json(json!({ "versions": docs_designs::versions(&page).await? })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct KeepVersionInput {
    #[validate(required, max_length(160))]
    pub name: String,
}

pub async fn keep_version(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<KeepVersionInput>,
) -> laravel::Result<Created<Value>> {
    let (input, request) = input.into_parts();
    may_edit(&user, &page, &request).await?;
    let Some(current) = docs_designs::of_page(&page).await? else {
        invalid!(name => "This design is still empty.");
    };
    let kept = docs_designs::keep_version(&page, &current, Some(input.name.trim())).await?;
    Ok(Created(
        json!({ "id": kept.id, "version": kept.version, "name": kept.name }),
    ))
}

async fn version_of(page: &Page, id: u64) -> laravel::Result<PageDesignVersion> {
    PageDesignVersion::query()
        .filter(PageDesignVersion::page_id.eq(page.id) & PageDesignVersion::id.eq(id))
        .first()
        .await?
        .or_abort(404)
}

pub async fn show_version(
    Authenticated(user): Authenticated<User>,
    Params((page, version)): Params<(u64, u64)>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let page = Page::find(page).await?.or_abort(404)?;
    may_view(&user, &page, &request).await?;
    let found = version_of(&page, version).await?;
    Ok(Json(
        json!({ "id": found.id, "version": found.version, "document": found.document }),
    ))
}

pub async fn restore_version(
    Authenticated(user): Authenticated<User>,
    Params((page, version)): Params<(u64, u64)>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let page = Page::find(page).await?.or_abort(404)?;
    may_edit(&user, &page, &request).await?;
    let found = version_of(&page, version).await?;
    let edited = docs_designs::restore(&page, &user, &found).await?;
    Ok(Json(
        json!({ "version": edited.version, "document": edited.document, "undo": edited.undo }),
    ))
}

// Shared by all designs of an organization

pub async fn guide(Authenticated(_user): Authenticated<User>) -> Json<Value> {
    Json(json!({
        "guide": compasify_design::GUIDE,
        "shapes": compasify_design::shape_names().collect::<Vec<_>>(),
    }))
}

#[laravel::query]
pub struct IconQuery {
    #[default]
    pub q: String,
    pub style: Option<String>,
    pub limit: Option<usize>,
}

pub async fn icons(
    Authenticated(_user): Authenticated<User>,
    Query(query): Query<IconQuery>,
) -> laravel::Result<Json<Value>> {
    let limit = query.limit.unwrap_or(60).clamp(1, 200);
    let found = docs_designs::search_icons(&query.q, query.style.as_deref(), limit)?;
    Ok(Json(json!({ "icons": found })))
}

#[laravel::query]
pub struct PhotoQuery {
    #[default]
    pub q: String,
    pub page: Option<u32>,
    /// tall, wide or square
    pub shape: Option<String>,
}

pub async fn photos(
    Authenticated(_user): Authenticated<User>,
    Query(query): Query<PhotoQuery>,
) -> laravel::Result<Json<Value>> {
    let words = query.q.trim();
    if words.is_empty() || words.chars().count() > 200 {
        invalid!(q => "Say what the photo should show.");
    }
    match docs_designs::search_photos(words, query.page.unwrap_or(1), query.shape.as_deref()).await {
        Ok(photos) => Ok(Json(json!({ "photos": photos }))),
        Err(message) => invalid!(q => message),
    }
}

pub async fn brand(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    let mut brand = docs_designs::brand(org.id).await?;
    brand["can_edit"] = json!(user.can(OrganizationPolicy::update, &org).await?);
    Ok(Json(brand))
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateBrandInput {
    pub kit: Value,
}

pub async fn update_brand(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<UpdateBrandInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::update, &org).await?;
    let kit: BrandKit = match serde_json::from_value(input.kit) {
        Ok(kit) => kit,
        Err(error) => invalid!(kit => error.to_string()),
    };
    docs_designs::save_brand_kit(org.id, &kit).await?;
    Ok(Json(json!({ "kit": kit })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreBrandFileInput {
    #[validate(required, file)]
    pub file: UploadedFile,
    #[validate(required, max_length(20))]
    pub kind: String,
    #[validate(required, max_length(120))]
    pub name: String,
    pub weight: Option<i32>,
    pub italic: Option<bool>,
}

pub async fn store_brand_file(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreBrandFileInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::update, &org).await?;
    let kind = match input.kind.as_str() {
        "font" => BrandFileKind::Font,
        "logo" => BrandFileKind::Logo,
        _ => invalid!(kind => "Kind must be font or logo."),
    };
    let name = input.name.trim();
    if name.is_empty() {
        invalid!(name => "Give it a name.");
    }
    let file = docs_designs::add_brand_file(
        org.id,
        &user,
        NewBrandFile {
            kind,
            name,
            weight: input.weight.unwrap_or(400),
            italic: input.italic.unwrap_or_default(),
            bytes: input.file.bytes().await?.to_vec(),
        },
    )
    .await?;
    Ok(Created(json!({ "id": file.id })))
}

async fn brand_file(user: &User, id: u64) -> laravel::Result<(DesignBrandFile, crate::models::Organization)> {
    let file = DesignBrandFile::find(id).await?.or_abort(404)?;
    let org = crate::models::Organization::find(file.organization_id)
        .await?
        .or_abort(404)?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    Ok((file, org))
}

pub async fn show_brand_file(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<u64>,
) -> laravel::Result<Response> {
    let (file, _) = brand_file(&user, id).await?;
    let bytes = docs_designs::brand_file_bytes(&file).await?;
    Ok(Response::new(bytes)
        .with_header("content-type", file.mime_type.clone())
        .with_header("cache-control", "private, max-age=31536000, immutable"))
}

pub async fn destroy_brand_file(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<u64>,
) -> laravel::Result<Json<Value>> {
    let (file, org) = brand_file(&user, id).await?;
    user.authorize(OrganizationPolicy::update, &org).await?;
    let (disk, path) = (file.storage_disk.clone(), file.storage_path.clone());
    file.delete().await?;
    let _ = crate::services::file_storage::delete_stored(&disk, &path).await;
    Ok(Json(json!({ "deleted": true })))
}
