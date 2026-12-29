use std::collections::{HashMap, HashSet};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use laravel::cookie::{Cookie, SameSite};
use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::{ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::http::handlers::pages::wants_json;
use crate::models::{
    Page, PageAccess, PageAsset, PageAssetKind, PageContentType, PagePolicy, PagePublicLink, PageViewSource, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::docs_publishing::{self, PublicPage};
use crate::services::{docs_analytics, docs_designs, docs_interfaces, docs_markdown, file_storage, tiptap};

const MAX_UNLOCK_ATTEMPTS: i32 = 5;
const UNLOCK_WINDOW_SECS: i64 = 15 * 60;
const UNLOCK_COOKIE_TTL_SECS: i64 = 24 * 60 * 60;

#[laravel::input]
#[validate(authenticated)]
pub struct StorePublicLinkInput {
    #[validate(max_length(120))]
    pub label: Option<String>,
    #[serde(default)]
    pub include_subpages: bool,
    #[validate(max_length(72))]
    pub password: Option<String>,
    pub expires_at: Option<Timestamp>,
    #[validate(min_value(1), max_value(3650))]
    pub expires_in_days: Option<i64>,
    #[serde(default)]
    pub allow_search_index: bool,
}

#[laravel::input]
#[derive(Default)]
struct UnlockInput {
    #[serde(default)]
    password: String,
}

#[laravel::query]
pub struct PublicAssetQuery {
    pub download: Option<String>,
}

#[derive(Serialize)]
struct PublicLinkDto {
    id: u64,
    page_id: u64,
    token: String,
    url: String,
    label: Option<String>,
    include_subpages: bool,
    has_password: bool,
    expires_at: Option<Timestamp>,
    revoked_at: Option<Timestamp>,
    is_expired: bool,
    allow_search_index: bool,
    last_accessed_at: Option<Timestamp>,
    created_at: Timestamp,
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

#[derive(db::FromRow)]
struct RateLimitRow {
    attempts: i32,
    window_expires_at: Timestamp,
}

fn public_link_dto(link: &PagePublicLink) -> PublicLinkDto {
    PublicLinkDto {
        id: link.id,
        page_id: link.page_id,
        token: link.token.clone(),
        url: format!("/public/docs/{}", link.token),
        label: link.label.clone(),
        include_subpages: link.include_subpages,
        has_password: link.has_password(),
        expires_at: link.expires_at,
        revoked_at: link.revoked_at,
        is_expired: link.is_expired(),
        allow_search_index: link.allow_search_index,
        last_accessed_at: link.last_accessed_at,
        created_at: link.created_at,
    }
}

pub async fn list_for_page_dtos(page_id: u64) -> laravel::Result<Vec<Value>> {
    let links = PagePublicLink::query()
        .filter(PagePublicLink::page_id.eq(page_id) & PagePublicLink::revoked_at.is_null())
        .order_by(PagePublicLink::created_at.desc())
        .get()
        .await?;
    Ok(links
        .iter()
        .filter_map(|l| serde_json::to_value(public_link_dto(l)).ok())
        .collect())
}

pub async fn index(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    user.authorize(PagePolicy::manage_access, &page).await?;
    let allow_public_links = page
        .resolve_space()
        .await?
        .is_none_or(|space| space.allow_public_links());

    let links: Vec<PublicLinkDto> = PagePublicLink::query()
        .filter(PagePublicLink::page_id.eq(page.id) & PagePublicLink::revoked_at.is_null())
        .order_by(PagePublicLink::created_at.desc())
        .get()
        .await?
        .into_iter()
        .map(|l| public_link_dto(&l))
        .collect();

    Ok(Json(json!({
        "links": links,
        "allow_public_links": allow_public_links,
    }))
    .into_response())
}

pub async fn store_inner(
    user: &User,
    page: &Page,
    form: StorePublicLinkInput,
    request: &Request,
) -> laravel::Result<Value> {
    user.authorize(PagePolicy::manage_access, page).await?;
    if page.is_deleted() || page.is_archived() || page.moved_to_page_id.is_some() {
        return Err(laravel::abort(404));
    }

    if page
        .resolve_space()
        .await?
        .is_some_and(|space| !space.allow_public_links())
    {
        return Err(laravel::abort_with(
            403,
            "Public links are turned off for this project.",
        ));
    }
    docs_publishing::ensure_shareable(page).await?;

    let now: Timestamp = laravel::now().into();

    let expires_at = if let Some(ts) = form.expires_at {
        if ts <= now {
            invalid!(expires_at => "Expiration must be in the future.");
        }
        Some(ts)
    } else {
        form.expires_in_days
            .map(|days| laravel::now().plus(days.days()).timestamp())
    };

    let password_hash = if let Some(raw_pw) = form.password.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if raw_pw.len() > laravel::hash::MAX_PASSWORD_BYTES {
            invalid!(password => "Password must be 72 bytes or fewer.");
        }
        Some(laravel::hash::make(raw_pw).await?.into_string())
    } else {
        None
    };

    let label = form
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let random_bytes = rand::random::<[u8; 32]>();
    let token = URL_SAFE_NO_PAD.encode(random_bytes);

    let link = create!(PagePublicLink {
        organization_id: page.organization_id,
        page_id: page.id,
        token: &token,
        label: label.as_deref(),
        include_subpages: form.include_subpages,
        password_hash: password_hash.as_deref(),
        expires_at,
        allow_search_index: form.allow_search_index,
        created_by_id: user.id,
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        request,
        page.organization_id,
        user.id,
        "docs",
        "page.public_link.created",
        Some("PagePublicLink"),
        Some(link.id),
        format!("Created public link for page '{}'", page.title),
        json!({
            "page_id": page.id,
            "include_subpages": link.include_subpages,
            "has_password": link.has_password(),
            "allow_search_index": link.allow_search_index,
            "expires_at": link.expires_at,
        }),
    )
    .await;

    Ok(json!({ "link": public_link_dto(&link) }))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<StorePublicLinkInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let payload = match store_inner(&user, &page, form, &request).await {
        Ok(payload) => payload,
        Err(error) => return docs_publishing::approval_required_response(error),
    };
    if wants_json(&request) {
        return Ok(Created(payload).into_response());
    }
    inertia::flash("toast", "Public link created.")?;
    Ok(Redirect::back().into_response())
}

pub async fn revoke_inner(
    user: &User,
    page: &Page,
    mut link: PagePublicLink,
    request: &Request,
) -> laravel::Result<Value> {
    if link.page_id != page.id || link.organization_id != page.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::manage_access, page).await?;

    if link.revoked_at.is_none() {
        update!(link {
            revoked_at: Some(laravel::now().timestamp()),
        })
        .await?;

        let _ = AuditLogger::record_from_request(
            request,
            page.organization_id,
            user.id,
            "docs",
            "page.public_link.revoked",
            Some("PagePublicLink"),
            Some(link.id),
            format!("Revoked public link for page '{}'", page.title),
            json!({ "page_id": page.id }),
        )
        .await;
    }

    Ok(json!({ "revoked": true, "id": link.id }))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params((page_id, link_id)): Params<(u64, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let page = Page::find(page_id).await?.or_abort(404)?;
    let link = PagePublicLink::find(link_id).await?.or_abort(404)?;
    let payload = revoke_inner(&user, &page, link, &request).await?;

    if wants_json(&request) {
        return Ok(Json(payload).into_response());
    }
    inertia::flash("toast", "Public link revoked.")?;
    Ok(Redirect::back().into_response())
}

pub async fn show(Params(token): Params<String>, request: Request) -> laravel::Result<Response> {
    let Some((mut link, root_page)) = resolve_active_link(&token).await? else {
        return Ok(public_not_found(&request));
    };

    if !is_unlocked(&request, &link) {
        return Ok(render_password_prompt(&link, &request, StatusCode::UNAUTHORIZED, false));
    }

    let subtree = collect_public_subtree(&link, &root_page).await?;
    let Some(root) = subtree.first() else {
        return Ok(not_published_response(&link, &request, false));
    };
    touch_last_accessed(&mut link).await;
    render_public_page(&link, root, &subtree, &request, false).await
}

pub async fn show_subpage(
    Params((token, raw_page)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let (id_str, md_suffix) = match raw_page.strip_suffix(".md") {
        Some(s) => (s, true),
        None => (raw_page.as_str(), false),
    };
    let Ok(target_page_id) = id_str.parse::<u64>() else {
        return Ok(public_not_found(&request));
    };

    let Some((mut link, root_page)) = resolve_active_link(&token).await? else {
        return Ok(public_not_found(&request));
    };

    if !link.include_subpages {
        return Ok(public_not_found(&request));
    }

    if !is_unlocked(&request, &link) {
        return Ok(render_password_prompt(
            &link,
            &request,
            StatusCode::UNAUTHORIZED,
            md_suffix,
        ));
    }

    let subtree = collect_public_subtree(&link, &root_page).await?;
    if subtree.is_empty() {
        return Ok(not_published_response(&link, &request, md_suffix));
    }
    let Some(target_page) = subtree.iter().find(|p| p.id == target_page_id) else {
        return Ok(public_not_found(&request));
    };

    touch_last_accessed(&mut link).await;
    render_public_page(&link, target_page, &subtree, &request, md_suffix).await
}

pub async fn unlock(Params(token): Params<String>, mut request: Request) -> laravel::Result<Response> {
    let Some((link, _root_page)) = resolve_active_link(&token).await? else {
        return Ok(public_not_found(&request));
    };

    let Some(password_hash) = link.password_hash.as_deref() else {
        if request.header("x-inertia").is_some() {
            let res = Redirect::to(format!("/public/docs/{}", link.token)).into_response();
            return Ok(with_public_headers(res, link.allow_search_index));
        }
        let res = Json(json!({ "unlocked": true, "token": link.token })).into_response();
        return Ok(with_public_headers(res, link.allow_search_index));
    };

    let ip = request.ip().to_string();
    let key_hash = rate_limit_key_hash(&ip, &link.token);
    let now: Timestamp = laravel::now().into();

    if let Some(rl) = current_rate_limit(&key_hash).await?
        && rl.window_expires_at > now
        && rl.attempts >= MAX_UNLOCK_ATTEMPTS
    {
        let retry_after = (rl.window_expires_at.as_second() - now.as_second()).max(1);
        return Ok(rate_limited_response(retry_after));
    }

    let _ = request.load_input().await;
    let submitted: UnlockInput = request.parse().unwrap_or_default();
    let candidate = submitted.password.trim();

    let verified = !candidate.is_empty() && laravel::hash::check(candidate, password_hash).await;
    if !verified {
        let rl = record_failed_attempt(&key_hash, now).await?;
        if rl.attempts >= MAX_UNLOCK_ATTEMPTS {
            let retry_after = (rl.window_expires_at.as_second() - now.as_second()).max(1);
            return Ok(rate_limited_response(retry_after));
        }
        return Ok(invalid_password_response(&request));
    }

    clear_rate_limit(&key_hash).await;

    let Some(cookie) = build_unlock_cookie(&link, now) else {
        let res = Response::new("Service Unavailable").with_status(StatusCode::SERVICE_UNAVAILABLE);
        return Ok(with_public_headers(res, false));
    };

    if request.header("x-inertia").is_some() {
        let res = Redirect::to(format!("/public/docs/{}", link.token))
            .with_cookie(cookie)
            .into_response();
        return Ok(with_public_headers(res, link.allow_search_index));
    }

    let res = Json(json!({ "unlocked": true, "token": link.token }))
        .into_response()
        .with_cookie(cookie);
    Ok(with_public_headers(res, link.allow_search_index))
}

pub async fn show_asset(
    Params((token, asset_id)): Params<(String, u64)>,
    Query(query): Query<PublicAssetQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let Some((link, root_page)) = resolve_active_link(&token).await? else {
        return Ok(public_not_found(&request));
    };

    if !is_unlocked(&request, &link) {
        return Ok(render_password_prompt(&link, &request, StatusCode::UNAUTHORIZED, false));
    }

    let Some(asset) = PageAsset::find(asset_id).await? else {
        return Ok(public_not_found(&request));
    };
    if asset.organization_id != link.organization_id {
        return Ok(public_not_found(&request));
    }

    let subtree = collect_public_subtree(&link, &root_page).await?;
    let allowed_page_ids: HashSet<u64> = subtree.iter().map(|p| p.id).collect();
    let shown = subtree.iter().any(|page| {
        page.asset_ids(&link.token, &allowed_page_ids)
            .is_none_or(|ids| ids.contains(&asset.id))
    });
    if !allowed_page_ids.contains(&asset.page_id) || !shown {
        return Ok(public_not_found(&request));
    }

    let wants_download = matches!(query.download.as_deref(), Some("1" | "true"));
    let download_name = (wants_download || asset.kind == PageAssetKind::File || asset.mime_type.contains("svg"))
        .then_some(asset.filename.as_str());

    let res = file_storage::imported::page_response(&asset, download_name).await?;
    Ok(with_public_headers(res, link.allow_search_index))
}

/// One page of a shared design as a picture, so readers need neither its fonts nor its parts.
pub async fn show_design(
    Params((token, page_id, number)): Params<(String, u64, usize)>,
    request: Request,
) -> laravel::Result<Response> {
    let Some((link, root_page)) = resolve_active_link(&token).await? else {
        return Ok(public_not_found(&request));
    };
    if !is_unlocked(&request, &link) {
        return Ok(render_password_prompt(&link, &request, StatusCode::UNAUTHORIZED, false));
    }
    let subtree = collect_public_subtree(&link, &root_page).await?;
    let Some(page) = subtree.iter().find(|page| page.id == page_id) else {
        return Ok(public_not_found(&request));
    };
    // Read before it is checked: an edit in between then fails the check instead of slipping through.
    let (document, version) = docs_designs::document(page).await?;
    if !docs_publishing::design_is_public(page).await? {
        return Ok(public_not_found(&request));
    }
    let Some(index) = number.checked_sub(1).filter(|index| *index < document.pages.len()) else {
        return Ok(public_not_found(&request));
    };
    let png = docs_designs::shared_picture(page, document, version, index).await?;
    let response = Response::new(png)
        .with_header("content-type", "image/png")
        .with_header("cache-control", "private, max-age=300");
    Ok(with_public_headers(response, link.allow_search_index))
}

/// The pages of a design for its public view: `null` for other pages, and an empty list while the
/// design has changes nobody has approved.
async fn public_design(link: &PagePublicLink, page: &PublicPage) -> laravel::Result<Value> {
    if !page.content_type.is_design() {
        return Ok(Value::Null);
    }
    let (document, version) = docs_designs::document(page).await?;
    if !docs_publishing::design_is_public(page).await? {
        return Ok(json!([]));
    }
    Ok(document
        .pages
        .iter()
        .enumerate()
        .map(|(index, sheet)| {
            let (width, height) = document.size_of(sheet);
            let number = index + 1;
            let texts: Vec<String> = sheet
                .elements
                .iter()
                .filter(|element| !element.hidden)
                .map(|element| element.plain_text())
                .collect();
            json!({
                "number": number,
                "width": width,
                "height": height,
                "text": texts.join(" ").trim(),
                "url": format!("/public/docs/{}/design/{}/{number}?v={version}", link.token, page.id),
            })
        })
        .collect())
}

/// The interface design a link opens, or the answer for those who may not see it.
async fn shared_interface(
    token: &str,
    page_id: u64,
    request: &Request,
) -> laravel::Result<Result<(PagePublicLink, PublicPage), Response>> {
    let Some((link, root_page)) = resolve_active_link(token).await? else {
        return Ok(Err(public_not_found(request)));
    };
    if !is_unlocked(request, &link) {
        return Ok(Err(render_password_prompt(
            &link,
            request,
            StatusCode::UNAUTHORIZED,
            false,
        )));
    }
    let subtree = collect_public_subtree(&link, &root_page).await?;
    Ok(subtree
        .into_iter()
        .find(|page| page.id == page_id && page.content_type == PageContentType::Interface)
        .map(|page| (link, page))
        .ok_or_else(|| public_not_found(request)))
}

/// The file of a shared interface design, which its readers draw themselves.
pub async fn show_interface(
    Params((token, page_id)): Params<(String, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let (link, page) = match shared_interface(&token, page_id, &request).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    // Read before it is checked: an edit in between then fails the check instead of slipping through.
    let state = docs_interfaces::of_page(&page).await?;
    if !docs_publishing::design_is_public(&page).await? {
        return Ok(public_not_found(&request));
    }
    let Some(state) = state else {
        return Ok(public_not_found(&request));
    };
    let response = Response::new(docs_interfaces::bytes(&state).await?)
        .with_header("content-type", "application/octet-stream")
        .with_header("x-content-type-options", "nosniff")
        .with_header("cache-control", "private, max-age=300");
    Ok(with_public_headers(response, link.allow_search_index))
}

/// A font of the organization, for the text of a shared interface design.
pub async fn show_interface_font(
    Params((token, page_id, file)): Params<(String, u64, u64)>,
    request: Request,
) -> laravel::Result<Response> {
    let (link, page) = match shared_interface(&token, page_id, &request).await? {
        Ok(found) => found,
        Err(answer) => return Ok(answer),
    };
    let Some(font) = docs_designs::brand_font(page.organization_id, file).await? else {
        return Ok(public_not_found(&request));
    };
    let response = Response::new(docs_designs::brand_file_bytes(&font).await?)
        .with_header("content-type", font.mime_type.clone())
        .with_header("cache-control", "private, max-age=86400");
    Ok(with_public_headers(response, link.allow_search_index))
}

/// How the public view opens an interface design: `null` for other pages, and no file while the
/// design is empty or has changes nobody has approved.
async fn public_interface(link: &PagePublicLink, page: &PublicPage) -> laravel::Result<Value> {
    if page.content_type != PageContentType::Interface {
        return Ok(Value::Null);
    }
    let base = format!("/public/docs/{}/interface/{}", link.token, page.id);
    let state = docs_interfaces::of_page(page).await?;
    let is_public = docs_publishing::design_is_public(page).await?;
    Ok(json!({
        "file_url": state.filter(|_| is_public).map(|state| format!("{base}/file?v={}", state.version)),
        "is_waiting": !is_public,
        "fonts": docs_designs::font_families(page.organization_id, |id| format!("{base}/fonts/{id}")).await?,
    }))
}

async fn resolve_active_link(token: &str) -> laravel::Result<Option<(PagePublicLink, Page)>> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let Some(link) = PagePublicLink::first_where(PagePublicLink::token.eq(trimmed)).await? else {
        return Ok(None);
    };
    if !link.is_active() || !compasify_core::services::organization_lifecycle::is_active(link.organization_id).await? {
        return Ok(None);
    }

    let Some(root_page) = Page::find(link.page_id).await? else {
        return Ok(None);
    };
    if root_page.organization_id != link.organization_id
        || root_page.is_deleted()
        || root_page.is_archived()
        || root_page.moved_to_page_id.is_some()
    {
        return Ok(None);
    }

    if root_page
        .resolve_space()
        .await?
        .is_some_and(|space| !space.allow_public_links())
    {
        return Ok(None);
    }

    Ok(Some((link, root_page)))
}

/// Every page the link opens, its own page first. Empty while that page has nothing published.
async fn collect_public_subtree(link: &PagePublicLink, root_page: &Page) -> laravel::Result<Vec<PublicPage>> {
    let mut pages = docs_publishing::public_pages(vec![root_page.clone()]).await?;
    if !link.include_subpages || pages.is_empty() {
        return Ok(pages);
    }

    let root_id = root_page.id as i64;
    let oid = link.organization_id as i64;
    let space_id = root_page.space_id.map(|id| id as i64);

    let rows = db::query!(
        "WITH RECURSIVE sub AS (
             SELECT p.id, ARRAY[p.id] AS path, 1 AS depth
             FROM pages p
             WHERE p.parent_id = {root_id}
               AND p.organization_id = {oid}
               AND p.deleted_at IS NULL
               AND p.archived_at IS NULL
               AND p.moved_to_page_id IS NULL
               AND p.access = 'public'
               AND p.content_type = 'page'
               AND p.space_id IS NOT DISTINCT FROM {space_id}::bigint
             UNION ALL
             SELECT c.id, sub.path || c.id, sub.depth + 1
             FROM pages c
             INNER JOIN sub ON c.parent_id = sub.id
             WHERE c.organization_id = {oid}
               AND c.deleted_at IS NULL
               AND c.archived_at IS NULL
               AND c.moved_to_page_id IS NULL
               AND c.access = 'public'
               AND c.content_type = 'page'
               AND c.space_id IS NOT DISTINCT FROM {space_id}::bigint
               AND sub.depth < 64
               AND NOT (c.id = ANY(sub.path))
         )
         SELECT id FROM sub"
    )
    .select_as::<IdRow>()
    .await?;

    let descendant_ids: Vec<u64> = rows.into_iter().map(|r| r.id as u64).collect();
    if descendant_ids.is_empty() {
        return Ok(pages);
    }

    let descendants = Page::query()
        .filter(
            Page::id.is_in(&descendant_ids)
                & Page::organization_id.eq(link.organization_id)
                & Page::deleted_at.is_null()
                & Page::archived_at.is_null()
                & Page::moved_to_page_id.is_null()
                & Page::access.eq(PageAccess::Public),
        )
        .get()
        .await?;

    // Double-check parent chain in Rust so any concurrent transition to Private fails closed. Pages
    // under one that is not published stay hidden with it.
    let mut by_id: HashMap<u64, PublicPage> = docs_publishing::public_pages(descendants)
        .await?
        .into_iter()
        .map(|p| (p.id, p))
        .collect();
    let mut allowed: HashSet<u64> = HashSet::from([root_page.id]);
    loop {
        let mut progressed = false;
        let candidates: Vec<u64> = by_id.keys().copied().collect();
        for cid in candidates {
            if allowed.contains(&cid) {
                continue;
            }
            if let Some(page) = by_id.get(&cid)
                && page.parent_id.is_some_and(|pid| allowed.contains(&pid))
            {
                allowed.insert(cid);
                if let Some(verified_page) = by_id.remove(&cid) {
                    pages.push(verified_page);
                }
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }

    pages[1..].sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then_with(|| a.id.cmp(&b.id)));
    Ok(pages)
}

async fn render_public_page(
    link: &PagePublicLink,
    active_page: &PublicPage,
    subtree: &[PublicPage],
    request: &Request,
    md_suffix: bool,
) -> laravel::Result<Response> {
    let allowed_page_ids: HashSet<u64> = subtree.iter().map(|p| p.id).collect();
    if docs_markdown::wants_markdown(request, md_suffix) {
        let viewer_key = docs_analytics::viewer_key_for_request(None, request);
        if let Err(err) = docs_analytics::record_page_view(active_page, None, PageViewSource::Public, &viewer_key).await
        {
            tracing::warn!(page_id = active_page.id, error = %err, "Failed to record public page view");
        }
        let markdown = docs_markdown::render_public_page_markdown(link, active_page, &allowed_page_ids);
        let res = docs_markdown::markdown_response(markdown);
        return Ok(with_public_headers(res, link.allow_search_index));
    }

    let sanitized_doc = tiptap::sanitize_doc_for_public(&active_page.content_json, &link.token, &allowed_page_ids);
    let public_html = tiptap::to_public_clean_html("", &sanitized_doc, &link.token, &allowed_page_ids);

    let shown_assets = active_page.asset_ids(&link.token, &allowed_page_ids);
    let public_assets: Vec<Value> = PageAsset::query()
        .filter(PageAsset::page_id.eq(active_page.id) & PageAsset::organization_id.eq(link.organization_id))
        .order_by(PageAsset::created_at.desc())
        .get()
        .await?
        .into_iter()
        .filter(|asset| shown_assets.as_ref().is_none_or(|ids| ids.contains(&asset.id)))
        .map(|asset| {
            let asset_url = format!("/public/docs/{}/assets/{}", link.token, asset.id);
            json!({
                "id": asset.id,
                "page_id": asset.page_id,
                "filename": asset.filename,
                "mime_type": asset.mime_type,
                "size_bytes": asset.size_bytes,
                "kind": asset.kind,
                "url": asset_url,
                "download_url": format!("{asset_url}?download=1"),
                "created_at": asset.created_at,
            })
        })
        .collect();

    let public_tree: Vec<Value> = if link.include_subpages {
        subtree
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "parent_id": if p.id == link.page_id { None } else { p.parent_id },
                    "title": p.title,
                    "slug": p.slug,
                    "icon_emoji": p.icon_emoji,
                    "sort_order": p.sort_order,
                    "url": if p.id == link.page_id {
                        format!("/public/docs/{}", link.token)
                    } else {
                        format!("/public/docs/{}/pages/{}", link.token, p.id)
                    },
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    let viewer_key = docs_analytics::viewer_key_for_request(None, request);
    if let Err(err) = docs_analytics::record_page_view(active_page, None, PageViewSource::Public, &viewer_key).await {
        tracing::warn!(page_id = active_page.id, error = %err, "Failed to record public page view");
    }

    let space = active_page.resolve_space().await?;
    let headings = tiptap::extract_headings(&sanitized_doc);

    let payload = json!({
        "requiresPassword": false,
        "token": link.token,
        "rootPageId": link.page_id,
        "includeSubpages": link.include_subpages,
        "allowSearchIndex": link.allow_search_index,
        "link": {
            "label": link.label,
            "include_subpages": link.include_subpages,
            "allow_search_index": link.allow_search_index,
            "expires_at": link.expires_at,
        },
        "page": {
            "id": active_page.id,
            "parent_id": if active_page.id == link.page_id { None } else { active_page.parent_id },
            "title": active_page.title,
            "slug": active_page.slug,
            "icon_emoji": active_page.icon_emoji,
            "cover_color": active_page.cover_color,
            "view_props": active_page.view_props,
            "content_json": sanitized_doc,
            "content_html": public_html,
            "updated_at": active_page.updated_at,
            "space_name": space.as_ref().map(|s| s.name.clone()),
            "space_key": space.as_ref().map(|s| s.key.clone()),
            "root_page_id": link.page_id,
            "stats": tiptap::doc_stats(&sanitized_doc),
            "headings": headings,
        },
        "design": public_design(link, active_page).await?,
        "interface": public_interface(link, active_page).await?,
        "subpagesTree": public_tree,
        "tree": public_tree,
        "headings": headings,
        "assets": public_assets,
    });

    let res = if wants_json(request) {
        Json(payload).into_response()
    } else {
        inertia::render("Docs/PublicShow", props! { "publicDoc" => payload }).into_response()
    };
    Ok(with_public_headers(res, link.allow_search_index))
}

fn render_password_prompt(
    link: &PagePublicLink,
    request: &Request,
    json_status: StatusCode,
    md_suffix: bool,
) -> Response {
    let payload = json!({
        "requiresPassword": true,
        "token": link.token,
        "label": link.label,
        "allowSearchIndex": false,
    });

    let res = if wants_json(request) || docs_markdown::wants_markdown(request, md_suffix) {
        (json_status, Json(payload)).into_response()
    } else {
        inertia::render("Docs/PublicShow", props! { "publicDoc" => payload })
            .into_response()
            .with_status(StatusCode::OK)
    };
    with_public_headers(res, false).with_header("cache-control", "private, no-store")
}

/// The link works, but its page has no approved version yet. Says nothing about the page itself.
fn not_published_response(link: &PagePublicLink, request: &Request, md_suffix: bool) -> Response {
    let payload = json!({
        "requiresPassword": false,
        "notPublished": true,
        "token": link.token,
        "allowSearchIndex": false,
    });
    let res = if wants_json(request) || docs_markdown::wants_markdown(request, md_suffix) {
        Json(payload).into_response()
    } else {
        inertia::render("Docs/PublicShow", props! { "publicDoc" => payload }).into_response()
    };
    with_public_headers(res.with_status(StatusCode::NOT_FOUND), false).with_header("cache-control", "private, no-store")
}

fn public_not_found(request: &Request) -> Response {
    let res = if wants_json(request) {
        (StatusCode::NOT_FOUND, Json(json!({ "message": "Not Found" }))).into_response()
    } else {
        Response::new("Not Found").with_status(StatusCode::NOT_FOUND)
    };
    with_public_headers(res, false)
}

fn rate_limited_response(retry_after_secs: i64) -> Response {
    let res = (
        StatusCode::TOO_MANY_REQUESTS,
        Json(json!({
            "message": "Too many failed password attempts. Please try again later.",
            "retry_after": retry_after_secs,
        })),
    )
        .into_response()
        .with_header("retry-after", retry_after_secs.to_string());
    with_public_headers(res, false).with_header("cache-control", "private, no-store")
}

fn invalid_password_response(request: &Request) -> Response {
    let msg = "The provided password is incorrect.";
    let res = if request.header("x-inertia").is_some() {
        Redirect::back()
            .with("errors", json!({ "default": { "password": [msg] } }))
            .into_response()
    } else {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "message": msg,
                "errors": { "password": [msg] },
            })),
        )
            .into_response()
    };
    with_public_headers(res, false).with_header("cache-control", "private, no-store")
}

fn with_public_headers(mut response: Response, allow_search_index: bool) -> Response {
    response = response.with_header("referrer-policy", "no-referrer");
    if !allow_search_index {
        response = response.with_header("x-robots-tag", "noindex, nofollow");
    }
    response
}

fn unlock_cookie_name(link_id: u64) -> String {
    format!("compasify_pub_link_{link_id}")
}

fn signing_key() -> Option<String> {
    laravel::config()
        .app
        .key
        .clone()
        .filter(|k| !k.trim().is_empty())
        .or_else(|| std::env::var("APP_KEY").ok().filter(|k| !k.trim().is_empty()))
}

fn password_fingerprint(password_hash: Option<&str>) -> String {
    let Some(hash) = password_hash else {
        return "none".to_owned();
    };
    let digest = hex::encode(Sha256::digest(hash.as_bytes()));
    digest[..16].to_owned()
}

fn sign_unlock_token(key: &str, link: &PagePublicLink, exp_ts: i64) -> Option<String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).ok()?;
    let fp = password_fingerprint(link.password_hash.as_deref());
    let payload = format!("{}:{}:{fp}:{exp_ts}", link.id, link.token);
    mac.update(payload.as_bytes());
    let sig_hex = hex::encode(mac.finalize().into_bytes());
    Some(format!("{exp_ts}.{sig_hex}"))
}

fn build_unlock_cookie(link: &PagePublicLink, now: Timestamp) -> Option<Cookie> {
    let key = signing_key()?;
    let now_ts = now.as_second();
    let max_exp = now_ts + UNLOCK_COOKIE_TTL_SECS;
    let exp_ts = match link.expires_at {
        Some(expires) => max_exp.min(expires.as_second()),
        None => max_exp,
    };
    if exp_ts <= now_ts {
        return None;
    }
    let ttl_secs = (exp_ts - now_ts).max(1);
    let value = sign_unlock_token(&key, link, exp_ts)?;
    Some(
        Cookie::new(unlock_cookie_name(link.id), value)
            .http_only(true)
            .same_site(SameSite::Lax)
            .path(format!("/public/docs/{}", link.token))
            .max_age(ttl_secs.seconds()),
    )
}

fn is_unlocked(request: &Request, link: &PagePublicLink) -> bool {
    if link.password_hash.is_none() {
        return true;
    }
    let Some(raw) = request.cookie(&unlock_cookie_name(link.id)) else {
        return false;
    };
    let Some((exp_str, sig_hex)) = raw.split_once('.') else {
        return false;
    };
    let Ok(exp_ts) = exp_str.parse::<i64>() else {
        return false;
    };
    let now_ts = laravel::now().timestamp().as_second();
    if exp_ts <= now_ts {
        return false;
    }
    let Ok(sig_bytes) = hex::decode(sig_hex) else {
        return false;
    };
    let Some(key) = signing_key() else {
        return false;
    };
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key.as_bytes()) else {
        return false;
    };
    let fp = password_fingerprint(link.password_hash.as_deref());
    let payload = format!("{}:{}:{fp}:{exp_ts}", link.id, link.token);
    mac.update(payload.as_bytes());
    mac.verify_slice(&sig_bytes).is_ok()
}

fn rate_limit_key_hash(client_ip: &str, token: &str) -> String {
    hex::encode(Sha256::digest(format!("{client_ip}:{token}").as_bytes()))
}

async fn current_rate_limit(key_hash: &str) -> laravel::Result<Option<RateLimitRow>> {
    db::query!("SELECT attempts, window_expires_at FROM public_link_rate_limits WHERE key_hash = {key_hash}")
        .select_one_as::<RateLimitRow>()
        .await
}

async fn record_failed_attempt(key_hash: &str, now: Timestamp) -> laravel::Result<RateLimitRow> {
    let next_window = Timestamp::from_second(now.as_second() + UNLOCK_WINDOW_SECS).unwrap_or(now);
    let row = db::query!(
        "INSERT INTO public_link_rate_limits (key_hash, attempts, window_expires_at)
         VALUES ({key_hash}, 1, {next_window})
         ON CONFLICT (key_hash) DO UPDATE
         SET attempts = CASE
                 WHEN public_link_rate_limits.window_expires_at <= {now} THEN 1
                 ELSE public_link_rate_limits.attempts + 1
             END,
             window_expires_at = CASE
                 WHEN public_link_rate_limits.window_expires_at <= {now} THEN {next_window}
                 ELSE public_link_rate_limits.window_expires_at
             END
         RETURNING attempts, window_expires_at"
    )
    .select_one_as::<RateLimitRow>()
    .await?
    .unwrap_or(RateLimitRow {
        attempts: 1,
        window_expires_at: next_window,
    });
    Ok(row)
}

async fn clear_rate_limit(key_hash: &str) {
    let _ = db::query!("DELETE FROM public_link_rate_limits WHERE key_hash = {key_hash}")
        .delete()
        .await;
}

async fn touch_last_accessed(link: &mut PagePublicLink) {
    let now: Timestamp = laravel::now().into();
    let should_touch = link
        .last_accessed_at
        .is_none_or(|prev| now.as_second() - prev.as_second() >= 60);
    if should_touch {
        let _ = update!(link {
            last_accessed_at: Some(now),
        })
        .await;
    }
}
