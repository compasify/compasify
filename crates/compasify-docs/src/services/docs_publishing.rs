//! Publishing a page: what a space that requires approval lets out, when an approved version is
//! published, and which text people outside the organization are shown.

use std::collections::{HashMap, HashSet};
use std::ops::Deref;

use compasify_approvals::{ApprovalRequest, Verdict};
use laravel::db;
use laravel::errors::Status;
use laravel::http::Response;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{Page, PageContentType, PageSpace, PageVersion, PageVersionReason, User};
use crate::services::docs_approval_content::keeps_content_elsewhere;
use crate::services::{docs, docs_approvals, docs_notifications, tiptap};

/// The space requires an approval that the page does not have.
#[derive(Debug, thiserror::Error, Status)]
#[error("This project requires approval before publishing. Send the page for approval first.")]
#[status(409)]
pub struct ApprovalRequired;

/// Answers [`ApprovalRequired`] in a form clients can tell apart from other conflicts; passes any
/// other error on.
pub fn approval_required_response(error: laravel::Error) -> laravel::Result<Response> {
    match error.downcast_ref::<ApprovalRequired>() {
        Some(required) => {
            let body = json!({ "approval_required": true, "message": required.to_string() });
            Ok((StatusCode::CONFLICT, Json(body)).into_response())
        }
        None => Err(error),
    }
}

/// Moving these pages would take them out of a project that requires approval while people outside
/// can open them by link.
#[derive(Debug, thiserror::Error, Status)]
#[error(
    "{public_links} public link(s) open the pages you are moving out of a project that requires approval. Confirm the move to continue."
)]
#[status(409)]
pub struct MoveNeedsConfirmation {
    pub public_links: i64,
}

/// Answers [`MoveNeedsConfirmation`] so that a client can ask and send the move again; passes any
/// other error on.
pub fn move_confirmation_response(error: laravel::Error) -> laravel::Result<Response> {
    match error.downcast_ref::<MoveNeedsConfirmation>() {
        Some(needed) => {
            let body = json!({
                "confirm_public_links": true,
                "public_links": needed.public_links,
                "message": needed.to_string(),
            });
            Ok((StatusCode::CONFLICT, Json(body)).into_response())
        }
        None => Err(error),
    }
}

/// How the sender wants the version published once it is approved. Kept on the approval request.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PublishIntent {
    pub version_name: Option<String>,
    pub version_note: Option<String>,
    pub notify_watchers: bool,
}

impl PublishIntent {
    pub fn of(request: &ApprovalRequest) -> Option<Self> {
        serde_json::from_value(request.subject_meta.get("publish")?.clone()).ok()
    }
}

/// The publishing part of an approval request, for the people who can see the request.
pub fn publish_dto(request: &ApprovalRequest) -> Option<Value> {
    let mut dto = json!(PublishIntent::of(request)?);
    dto["published_at"] = request.subject_meta["published_at"].clone();
    Some(dto)
}

pub async fn requires_approval(page: &Page) -> laravel::Result<bool> {
    Ok(page
        .resolve_space()
        .await?
        .is_some_and(|space| space.require_approval_to_publish()))
}

/// Whether the page may be published as it stands: its space asks for no approval, or its latest
/// approval is still in force and covers exactly this content.
async fn publish_allowed(page: &Page) -> laravel::Result<bool> {
    if !requires_approval(page).await? {
        return Ok(true);
    }
    let Some(request) = docs_approvals::latest_settled(page.id).await? else {
        return Ok(false);
    };
    if request.status != Verdict::Approved.as_str()
        || request.invalidated_at.is_some()
        || !docs_approvals::given_where_page_is(&request, page).await?
    {
        return Ok(false);
    }
    Ok(match docs_approvals::submitted_hash(&request).await? {
        Some(hash) => hash == docs_approvals::current_hash(page).await?,
        None => false,
    })
}

/// Records the page as it stands as a published version. The caller has authorized the change and
/// tells people about it.
pub async fn publish(
    page_id: u64,
    actor: &User,
    version_name: Option<&str>,
    version_note: Option<&str>,
) -> laravel::Result<PageVersion> {
    db::transaction(async |_| {
        docs_approvals::lock_page(page_id).await?;
        let current = Page::find_or_fail(page_id).await?;
        if !publish_allowed(&current).await? {
            return Err(ApprovalRequired.into());
        }
        let mut version = docs::snapshot(&current, actor.id, PageVersionReason::Manual).await?;
        name_version(&mut version, version_name, version_note).await?;
        set_publish_date(page_id).await?;
        Ok(version)
    })
    .await
}

async fn name_version(
    version: &mut PageVersion,
    version_name: Option<&str>,
    version_note: Option<&str>,
) -> laravel::Result<()> {
    if version_name.is_some() || version_note.is_some() {
        update!(version {
            version_name,
            version_note,
        })
        .await?;
    }
    Ok(())
}

/// A blog post gets its date the first time it is published.
async fn set_publish_date(page_id: u64) -> laravel::Result<()> {
    let id = page_id as i64;
    let blog_post = PageContentType::BlogPost.as_str();
    let now: Timestamp = laravel::now().into();
    db::query!(
        "UPDATE pages SET published_at = {now}
         WHERE id = {id} AND content_type = {blog_post} AND published_at IS NULL"
    )
    .update()
    .await?;
    Ok(())
}

/// Publishes the version an approved request was sent with, if its sender asked for that. Runs in
/// the transaction that approves the request, so an approval never stands without the publishing
/// it promised; people hear about it once that is committed.
pub(crate) async fn publish_approved(request: &ApprovalRequest, page: &Page) -> laravel::Result<()> {
    let (Some(intent), Some(version_id)) = (
        PublishIntent::of(request),
        docs_approvals::submitted_version_id(request),
    ) else {
        return Ok(());
    };
    if page.is_deleted() || page.moved_to_page_id.is_some() {
        return Ok(());
    }
    let Some(mut version) = PageVersion::find(version_id).await? else {
        return Ok(());
    };

    let published_at = laravel::now().timestamp().to_string();
    docs_approvals::merge_meta(request.id, json!({ "published_at": published_at })).await?;
    name_version(
        &mut version,
        intent.version_name.as_deref(),
        intent.version_note.as_deref(),
    )
    .await?;
    set_publish_date(page.id).await?;

    let page_id = page.id;
    let publisher_id = request.requester_id.unwrap_or(page.owned_by_id);
    db::after_commit(move || async move { announce_published(page_id, publisher_id, &version, &intent).await }).await
}

async fn announce_published(
    page_id: u64,
    publisher_id: u64,
    version: &PageVersion,
    intent: &PublishIntent,
) -> laravel::Result<()> {
    let Some(mut page) = Page::find(page_id).await? else {
        return Ok(());
    };
    // The page may have been renamed since; what is announced is the version that was approved.
    page.title = version.title.clone();
    page.slug = docs::slugify(&version.title);
    if intent.notify_watchers
        && let Some(publisher) = User::find(publisher_id).await?
        && let Err(error) = docs_notifications::dispatch_page_published(
            &page,
            &publisher,
            intent.version_name.as_deref(),
            intent.version_note.as_deref(),
        )
        .await
    {
        tracing::warn!(page_id, %error, "Failed to notify watchers of an approved version");
    }
    docs::dispatch_page_published_event(&page, publisher_id, version.version_number).await;
    Ok(())
}

#[derive(db::FromRow)]
struct ApprovedRevision {
    entity_id: i64,
    space_id: i64,
    subject_revision: String,
}

/// The version each page was last approved in, counting only approvals given in the space it is in
/// now. A later edit or a refused newer version does not take an approved version back. Approvals
/// given before submissions were kept have none.
async fn approved_versions(pages: &[&Page]) -> laravel::Result<HashMap<u64, PageVersion>> {
    if pages.is_empty() {
        return Ok(HashMap::new());
    }
    let mut spaces: HashMap<i64, i64> = HashMap::new();
    for page in pages {
        if let Some(space_id) = docs_approvals::space_id_of(page).await? {
            spaces.insert(page.id as i64, space_id as i64);
        }
    }
    let ids: Vec<i64> = pages.iter().map(|page| page.id as i64).collect();
    let entity_type = docs_approvals::ENTITY_TYPE;
    let rows = db::query!(
        "SELECT DISTINCT ON (entity_id, subject_meta->>'space_id')
             entity_id, (subject_meta->>'space_id')::bigint AS space_id, subject_revision
         FROM approval_requests
         WHERE entity_type = {entity_type} AND entity_id IN ({...ids})
           AND status = 'approved' AND subject_revision IS NOT NULL AND subject_meta->>'space_id' IS NOT NULL
         ORDER BY entity_id, subject_meta->>'space_id', id DESC"
    )
    .select_as::<ApprovedRevision>()
    .await?;

    let version_ids: Vec<u64> = rows
        .iter()
        .filter(|row| spaces.get(&row.entity_id) == Some(&row.space_id))
        .filter_map(|row| row.subject_revision.parse().ok())
        .collect();
    Ok(PageVersion::find_many(version_ids)
        .await?
        .into_iter()
        .map(|version| (version.page_id, version))
        .collect())
}

async fn approved_version(page: &Page) -> laravel::Result<Option<PageVersion>> {
    Ok(approved_versions(&[page]).await?.remove(&page.id))
}

/// Refuses to share a page outside before any version of it was approved or, for a blog post,
/// before it was published.
pub async fn ensure_shareable(page: &Page) -> laravel::Result<()> {
    if requires_approval(page).await? && approved_version(page).await?.is_none() {
        return Err(ApprovalRequired.into());
    }
    if page.is_draft_post() {
        invalid!(page => "Publish this blog post before sharing it.");
    }
    Ok(())
}

/// How many working public links lead to one of these pages, if the space requires approval. Their
/// readers saw approved versions only, which ends once the pages are elsewhere.
pub async fn links_leaving_approval(space: Option<&PageSpace>, page_ids: &[i64]) -> laravel::Result<i64> {
    if page_ids.is_empty() || !space.is_some_and(PageSpace::require_approval_to_publish) {
        return Ok(0);
    }
    let now: Timestamp = laravel::now().into();
    Ok(db::query!(
        "SELECT COUNT(*) FROM page_public_links
         WHERE page_id IN ({...page_ids}) AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > {now})"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0))
}

/// What a reader of the page needs to know in a space that requires approval; `None` elsewhere.
pub async fn publishing_dto(page: &Page, space: &PageSpace) -> laravel::Result<Option<Value>> {
    if !space.require_approval_to_publish() {
        return Ok(None);
    }
    let approved = approved_version(page).await?;
    Ok(Some(json!({
        "approved_version": approved.map(|version| json!({
            "id": version.id,
            "version_number": version.version_number,
        })),
    })))
}

/// What requiring approval would do to the space's working public links.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LinkImpact {
    /// Links to a page without an approved version: they stop showing anything.
    pub unapproved_public_links: i64,
    /// Links that keep working but lose subpages without an approved version.
    pub public_links_losing_subpages: i64,
}

#[derive(db::FromRow)]
struct LinkImpactRow {
    unapproved: i64,
    losing_subpages: i64,
}

pub async fn link_impact(space: &PageSpace) -> laravel::Result<LinkImpact> {
    let space_id = space.id as i64;
    let entity_type = docs_approvals::ENTITY_TYPE;
    let now: Timestamp = laravel::now().into();
    // Follows subpages the way a public link opens them.
    let row = db::query!(
        "WITH RECURSIVE opened AS (
             SELECT l.id AS link_id, l.include_subpages, p.id AS page_id, 0 AS depth, ARRAY[p.id] AS path
             FROM page_public_links l
             JOIN pages p ON p.id = l.page_id
             WHERE p.space_id = {space_id} AND p.deleted_at IS NULL AND p.archived_at IS NULL
               AND p.moved_to_page_id IS NULL
               AND l.revoked_at IS NULL AND (l.expires_at IS NULL OR l.expires_at > {now})
             UNION ALL
             SELECT o.link_id, o.include_subpages, c.id, o.depth + 1, o.path || c.id
             FROM opened o
             JOIN pages c ON c.parent_id = o.page_id
             WHERE o.include_subpages AND c.space_id = {space_id} AND c.deleted_at IS NULL
               AND c.archived_at IS NULL AND c.moved_to_page_id IS NULL
               AND c.access = 'public' AND c.content_type = 'page'
               AND o.depth < 64 AND NOT (c.id = ANY(o.path))
         ), per_link AS (
             SELECT o.link_id,
                 BOOL_OR(o.depth = 0 AND NOT a.approved) AS unapproved,
                 BOOL_OR(o.depth > 0 AND NOT a.approved) AS loses_subpages
             FROM opened o
             CROSS JOIN LATERAL (
                 SELECT EXISTS (
                     SELECT 1 FROM approval_requests r
                     WHERE r.entity_type = {entity_type} AND r.entity_id = o.page_id
                       AND r.status = 'approved' AND r.subject_revision IS NOT NULL
                       AND (r.subject_meta->>'space_id')::bigint = {space_id}
                 ) AS approved
             ) a
             GROUP BY o.link_id
         )
         SELECT COUNT(*) FILTER (WHERE unapproved) AS unapproved,
             COUNT(*) FILTER (WHERE loses_subpages AND NOT unapproved) AS losing_subpages
         FROM per_link"
    )
    .select_one_as::<LinkImpactRow>()
    .await?;
    Ok(row.map_or_else(LinkImpact::default, |row| LinkImpact {
        unapproved_public_links: row.unapproved,
        public_links_losing_subpages: row.losing_subpages,
    }))
}

/// A page as people outside the organization may see it. [`public_pages`] is the only way to get
/// one, so whatever is served without signing in goes through it.
#[derive(Clone, Debug)]
pub struct PublicPage {
    page: Page,
    is_approved_copy: bool,
}

impl Deref for PublicPage {
    type Target = Page;

    fn deref(&self) -> &Page {
        &self.page
    }
}

impl PublicPage {
    /// The assets this page may show under a public link, or `None` when nothing narrows them. An
    /// approved copy shows only what its text refers to: other files were attached without a
    /// reviewer seeing them.
    pub fn asset_ids(&self, token: &str, allowed_page_ids: &HashSet<u64>) -> Option<HashSet<u64>> {
        self.is_approved_copy.then(|| {
            let doc = tiptap::sanitize_doc_for_public(&self.page.content_json, token, allowed_page_ids);
            public_asset_ids(&doc, token)
        })
    }
}

/// Whether outsiders may see the design of this page. No copy of an approved design is kept, so in a
/// space that requires approval it shows only while it is still exactly what was approved.
pub async fn design_is_public(page: &PublicPage) -> laravel::Result<bool> {
    if !page.content_type.is_design() && page.content_type != PageContentType::Interface {
        return Ok(false);
    }
    if !page.is_approved_copy {
        return Ok(true);
    }
    match Page::find(page.id).await? {
        Some(current) => publish_allowed(&current).await,
        None => Ok(false),
    }
}

/// The pages as outsiders may see them. In a space that requires approval that is the last approved
/// version, and pages without one are left out. So are blog posts nobody has published.
pub async fn public_pages(mut pages: Vec<Page>) -> laravel::Result<Vec<PublicPage>> {
    pages.retain(|page| !page.is_draft_post());
    let mut by_space: HashMap<u64, bool> = HashMap::new();
    let mut gated: HashSet<u64> = HashSet::new();
    for page in &pages {
        let required = match page.space_id.and_then(|id| by_space.get(&id)) {
            Some(required) => *required,
            None => requires_approval(page).await?,
        };
        if let Some(space_id) = page.space_id {
            by_space.insert(space_id, required);
        }
        if required {
            gated.insert(page.id);
        }
    }

    let gated_pages: Vec<&Page> = pages.iter().filter(|page| gated.contains(&page.id)).collect();
    let versions = approved_versions(&gated_pages).await?;
    Ok(pages
        .into_iter()
        .filter_map(|page| {
            if !gated.contains(&page.id) {
                return Some(PublicPage {
                    page,
                    is_approved_copy: false,
                });
            }
            let version = versions.get(&page.id)?;
            Some(PublicPage {
                page: approved_copy(page, version),
                is_approved_copy: true,
            })
        })
        .collect())
}

fn approved_copy(mut page: Page, version: &PageVersion) -> Page {
    // A public link has never shown the notes, rows or address of these pages, and an approval is
    // not a decision to start.
    let doc = if keeps_content_elsewhere(page.content_type) {
        tiptap::empty_doc()
    } else {
        tiptap::approved_document(&version.content_json)
    };
    page.title = version.title.clone();
    page.slug = docs::slugify(&version.title);
    page.content_html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
    page.content_stripped = Some(tiptap::extract_text(&doc));
    page.content_json = doc;
    page.view_props = json!({});
    // Versions keep neither of these, so no reviewer has approved them.
    page.icon_emoji = None;
    page.cover_color = None;
    page.updated_at = version.created_at;
    page
}

fn public_asset_ids(public_doc: &Value, token: &str) -> HashSet<u64> {
    fn collect(value: &Value, prefix: &str, ids: &mut HashSet<u64>) {
        match value {
            Value::String(text) => ids.extend(
                text.strip_prefix(prefix)
                    .and_then(|rest| rest.split(['?', '#', '/']).next())
                    .and_then(|id| id.parse::<u64>().ok()),
            ),
            Value::Array(items) => items.iter().for_each(|item| collect(item, prefix, ids)),
            Value::Object(map) => map.values().for_each(|item| collect(item, prefix, ids)),
            _ => {}
        }
    }
    let mut ids = HashSet::new();
    collect(public_doc, &format!("/public/docs/{token}/assets/"), &mut ids);
    ids
}
