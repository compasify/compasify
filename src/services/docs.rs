use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::issues::create::resolve_mentioned_targets;
use crate::events::{
    PageContentSynced, PageCrdtDeltaBroadcast, PageCreated, PageMetadataUpdated, PagePublished, PageUpdated,
};
use crate::models::{
    ConfluenceImportBatch, DocsPermission, ImportedDocDraft, Issue, IssueKeyRedirect, IssuePolicy, Organization,
    OrganizationMember, Page, PageAccess, PageApprovalStatus, PageAsset, PageAssetKind, PageContentType, PageFavorite,
    PageLabel, PageLabelAssignment, PageLog, PageLogEntityType, PagePolicy, PageScope, PageSpace, PageSpacePolicy,
    PageTemplate, PageVersion, PageVersionReason, Project, ProjectPage, User,
};
use crate::services::file_storage::{self, UploadPolicy, UploadRejection};
use crate::services::page_search::project_ids_for_pages;
use crate::services::{docs_notifications, docs_permissions, docs_spaces, tiptap};
use crate::support::{lexorank, provenance};

const AUTO_SNAPSHOT_INTERVAL_SECS: i64 = 300;
const MAJOR_EDIT_CHAR_DELTA: usize = 200;
const BROADCAST_CONTENT_LIMIT: usize = 8 * 1024;
pub const MAX_REDIRECT_HOPS: usize = 16;

pub struct NewPage<'a> {
    pub organization_id: u64,
    pub project: Option<&'a Project>,
    pub parent_id: Option<u64>,
    pub title: String,
    pub icon_emoji: Option<String>,
    pub cover_color: Option<String>,
    pub access: PageAccess,
    pub content_json: Option<Value>,
    pub external: Option<(&'a str, String)>,
}

pub struct NewSpacePage<'a> {
    pub organization_id: u64,
    pub space: &'a PageSpace,
    pub project: Option<&'a Project>,
    pub parent_id: Option<u64>,
    pub title: String,
    pub icon_emoji: Option<String>,
    pub cover_color: Option<String>,
    pub access: PageAccess,
    pub content_type: PageContentType,
    pub content_json: Option<Value>,
    pub external: Option<(&'a str, String)>,
}

#[derive(Debug, Serialize)]
pub struct ContentConflict {
    pub conflict: bool,
    pub current_version: i32,
    pub current_title: String,
    pub current_content_json: Value,
    pub updated_by: Option<String>,
    pub updated_at: Timestamp,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum ContentSaveError {
    Conflict(ContentConflict),
    ChangeRequestRequired {
        change_request_required: bool,
        message: String,
    },
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

pub fn slugify(title: &str) -> String {
    let slug: String = tiptap::heading_slug(title).chars().take(150).collect();
    if slug == "section" { "untitled".to_owned() } else { slug }
}

pub fn normalize_title(title: &str) -> String {
    let trimmed: String = title.trim().chars().take(500).collect();
    if trimmed.is_empty() {
        "Untitled".to_owned()
    } else {
        trimmed
    }
}

pub async fn create_page(actor: &User, params: NewPage<'_>) -> laravel::Result<Page> {
    let space = match params.project {
        Some(project) => docs_spaces::ensure_project_space(project, actor.id).await?,
        None => docs_spaces::ensure_default_workspace_space(params.organization_id, actor.id).await?,
    };
    create_page_in_space(
        actor,
        NewSpacePage {
            organization_id: params.organization_id,
            space: &space,
            project: params.project,
            parent_id: params.parent_id,
            title: params.title,
            icon_emoji: params.icon_emoji,
            cover_color: params.cover_color,
            access: params.access,
            content_type: PageContentType::Page,
            content_json: params.content_json,
            external: params.external,
        },
    )
    .await
}

pub async fn create_page_in_space(actor: &User, params: NewSpacePage<'_>) -> laravel::Result<Page> {
    if params.space.organization_id != params.organization_id {
        return Err(laravel::abort(404));
    }
    let project_id = params.project.map(|p| p.id).or(params.space.project_id);
    let scope = if project_id.is_some() {
        PageScope::Project
    } else {
        PageScope::Workspace
    };

    let published_at = match params.content_type {
        PageContentType::BlogPost => {
            if params.parent_id.is_some() {
                invalid!(parent_id => "Blog posts cannot be nested under a parent page.");
            }
            Some(laravel::now())
        }
        PageContentType::Page => {
            if let Some(parent_id) = params.parent_id {
                ensure_valid_parent_in_space(params.organization_id, parent_id, params.space.id, None).await?;
            }
            None
        }
    };

    let doc = tiptap::sanitize_doc_for_page(&params.content_json.unwrap_or_else(tiptap::empty_doc));
    let content_html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
    let content_stripped = tiptap::extract_text(&doc);
    let title = normalize_title(&params.title);
    let slug = slugify(&title);
    let sort_order = next_sibling_rank_in_space(params.organization_id, params.space.id, params.parent_id).await?;
    let (external_source, external_id) = match params.external {
        Some((source, id)) => (Some(source.to_owned()), Some(id)),
        None => (None, None),
    };
    let organization_id = params.organization_id;
    let space_id = params.space.id;
    let prov = provenance::current();
    let last_actor_type = prov.actor_type;
    let last_correlation_id = prov.correlation_id.clone();

    let page = db::transaction(async |_| {
        let page = create!(Page {
            organization_id,
            space_id: Some(space_id),
            owned_by_id: actor.id,
            parent_id: params.parent_id,
            sort_order: &sort_order,
            title: &title,
            slug: &slug,
            icon_emoji: params.icon_emoji.as_deref(),
            cover_color: params.cover_color.as_deref(),
            access: params.access,
            is_global: scope == PageScope::Workspace,
            scope,
            content_type: params.content_type,
            published_at,
            content_json: doc.clone(),
            content_html: &content_html,
            content_stripped: Some(content_stripped.as_str()),
            external_source: external_source.as_deref(),
            external_id: external_id.as_deref(),
            last_actor_type,
            last_correlation_id: Some(last_correlation_id.as_str()),
            created_by_id: actor.id,
            updated_by_id: Some(actor.id),
        })
        .await?;

        if let Some(pid) = project_id {
            create!(ProjectPage {
                organization_id,
                project_id: pid,
                page_id: page.id,
            })
            .await?;
        }

        snapshot(&page, actor.id, PageVersionReason::Auto).await?;
        sync_page_logs(&page, &doc, actor.id).await?;
        Ok(page)
    })
    .await?;

    let depth = current_automation_depth(&prov);
    if let Err(err) = (PageCreated {
        page_id: page.id,
        organization_id: page.organization_id,
        space_id: page.space_id.unwrap_or(space_id),
        project_id,
        title: page.title.clone(),
        slug: page.slug.clone(),
        actor_id: actor.id,
        actor_type: prov.actor_type,
        correlation_id: Some(prov.correlation_id.clone()),
        origin_rule_id: prov.origin_rule_id,
        automation_depth: depth,
    })
    .dispatch()
    .await
    {
        tracing::warn!(page_id = page.id, error = %err, "Failed to dispatch PageCreated event");
    }
    if page.published_at.is_some() {
        dispatch_page_published_event(&page, actor.id, 1).await;
    }
    if let Err(err) = (crate::jobs::IndexPageEmbeddingsJob { page_id: page.id })
        .dispatch()
        .await
    {
        tracing::warn!(page_id = page.id, error = %err, "Failed to dispatch IndexPageEmbeddingsJob after create_page_in_space");
    }

    Ok(page)
}

pub async fn ensure_valid_parent_in_space(
    organization_id: u64,
    parent_id: u64,
    target_space_id: u64,
    moving_page: Option<&Page>,
) -> laravel::Result<Page> {
    let Some(parent) = Page::find(parent_id).await? else {
        invalid!(parent_id => "The selected parent page does not exist.");
    };
    if parent.organization_id != organization_id || parent.is_deleted() {
        invalid!(parent_id => "The selected parent page does not exist.");
    }
    if parent.content_type != PageContentType::Page {
        invalid!(parent_id => "Blog posts cannot have child pages.");
    }
    if let Some(page) = moving_page
        && (parent.id == page.id || descendant_ids(page.id).await?.contains(&parent.id))
    {
        invalid!(parent_id => "A page cannot be moved inside itself or one of its sub-pages.");
    }
    let parent_space_id = match parent.space_id {
        Some(sid) => Some(sid),
        None => parent.resolve_space().await?.map(|s| s.id),
    };
    if parent_space_id != Some(target_space_id) {
        invalid!(parent_id => "The parent page must live in the same space.");
    }
    Ok(parent)
}

pub async fn ensure_valid_parent(
    organization_id: u64,
    parent_id: u64,
    scope: PageScope,
    project_id: Option<u64>,
    moving_page: Option<&Page>,
) -> laravel::Result<Page> {
    let Some(parent) = Page::find(parent_id).await? else {
        invalid!(parent_id => "The selected parent page does not exist.");
    };
    if parent.organization_id != organization_id || parent.is_deleted() {
        invalid!(parent_id => "The selected parent page does not exist.");
    }
    if parent.content_type != PageContentType::Page {
        invalid!(parent_id => "Blog posts cannot have child pages.");
    }
    if let Some(page) = moving_page
        && (parent.id == page.id || descendant_ids(page.id).await?.contains(&parent.id))
    {
        invalid!(parent_id => "A page cannot be moved inside itself or one of its sub-pages.");
    }
    if parent.scope != scope || parent.project_id().await? != project_id {
        invalid!(parent_id => "The parent page must live in the same project or workspace.");
    }
    Ok(parent)
}

pub(crate) async fn next_sibling_rank_in_space(
    organization_id: u64,
    space_id: u64,
    parent_id: Option<u64>,
) -> laravel::Result<String> {
    let siblings = sibling_ranks_in_space(organization_id, space_id, parent_id, None).await?;
    Ok(match siblings.last() {
        Some((_, rank)) => lexorank::after(rank),
        None => lexorank::INITIAL_RANK.to_owned(),
    })
}

pub(crate) async fn sibling_ranks_in_space(
    organization_id: u64,
    space_id: u64,
    parent_id: Option<u64>,
    exclude_id: Option<u64>,
) -> laravel::Result<Vec<(u64, String)>> {
    let oid = organization_id as i64;
    let sid = space_id as i64;
    let parent = parent_id.map(|id| id as i64);
    let exclude = exclude_id.map_or(-1, |id| id as i64);

    #[derive(db::FromRow)]
    struct SiblingRow {
        id: i64,
        sort_order: String,
    }

    let rows = db::query!(
        "SELECT p.id, p.sort_order
         FROM pages p
         WHERE p.organization_id = {oid}
           AND p.space_id = {sid}
           AND p.content_type = 'page'
           AND p.deleted_at IS NULL
           AND p.moved_to_page_id IS NULL
           AND p.id <> {exclude}
           AND p.parent_id IS NOT DISTINCT FROM {parent}::bigint
         ORDER BY p.sort_order COLLATE \"C\" ASC, p.id ASC"
    )
    .select_as::<SiblingRow>()
    .await?;

    Ok(rows.into_iter().map(|r| (r.id as u64, r.sort_order)).collect())
}

pub(crate) async fn next_sibling_rank(
    organization_id: u64,
    scope: PageScope,
    project_id: Option<u64>,
    parent_id: Option<u64>,
) -> laravel::Result<String> {
    let siblings = sibling_ranks(organization_id, scope, project_id, parent_id, None).await?;
    Ok(match siblings.last() {
        Some((_, rank)) => lexorank::after(rank),
        None => lexorank::INITIAL_RANK.to_owned(),
    })
}

pub(crate) async fn sibling_ranks(
    organization_id: u64,
    scope: PageScope,
    project_id: Option<u64>,
    parent_id: Option<u64>,
    exclude_id: Option<u64>,
) -> laravel::Result<Vec<(u64, String)>> {
    let oid = organization_id as i64;
    let scope_str = scope.as_str();
    let parent = parent_id.map(|id| id as i64);
    let project = project_id.map(|id| id as i64);
    let exclude = exclude_id.map_or(-1, |id| id as i64);

    #[derive(db::FromRow)]
    struct SiblingRow {
        id: i64,
        sort_order: String,
    }

    let rows = db::query!(
        "SELECT p.id, p.sort_order
         FROM pages p
         LEFT JOIN project_pages pp ON pp.page_id = p.id
         WHERE p.organization_id = {oid}
           AND p.scope = {scope_str}
           AND p.content_type = 'page'
           AND p.deleted_at IS NULL
           AND p.moved_to_page_id IS NULL
           AND p.id <> {exclude}
           AND p.parent_id IS NOT DISTINCT FROM {parent}::bigint
           AND pp.project_id IS NOT DISTINCT FROM {project}::bigint
         ORDER BY p.sort_order COLLATE \"C\" ASC, p.id ASC"
    )
    .select_as::<SiblingRow>()
    .await?;

    Ok(rows.into_iter().map(|r| (r.id as u64, r.sort_order)).collect())
}

pub async fn descendant_ids(page_id: u64) -> laravel::Result<Vec<u64>> {
    let pid = page_id as i64;
    let rows = db::query!(
        "WITH RECURSIVE tree AS (
             SELECT id FROM pages WHERE parent_id = {pid} AND deleted_at IS NULL
             UNION
             SELECT p.id FROM pages p INNER JOIN tree t ON p.parent_id = t.id WHERE p.deleted_at IS NULL
         )
         SELECT id FROM tree"
    )
    .select_as::<IdRow>()
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| r.id as u64)
        .filter(|id| *id != page_id)
        .collect())
}

pub async fn subtree_ids(page_id: u64) -> laravel::Result<Vec<i64>> {
    let mut ids = vec![page_id as i64];
    ids.extend(descendant_ids(page_id).await?.into_iter().map(|id| id as i64));
    Ok(ids)
}

/// Locks the page row and records a snapshot of its current content with an atomically allocated version number.
pub async fn snapshot(page: &Page, actor_id: u64, reason: PageVersionReason) -> laravel::Result<PageVersion> {
    let pid = page.id as i64;
    db::query!("SELECT id FROM pages WHERE id = {pid} FOR UPDATE")
        .select_as::<IdRow>()
        .await?;
    let next_number =
        db::query!("SELECT COALESCE(MAX(version_number), 0) + 1 FROM page_versions WHERE page_id = {pid}")
            .scalar::<i32>()
            .await?
            .unwrap_or(1);

    let prov = provenance::current();
    create!(PageVersion {
        organization_id: page.organization_id,
        page_id: page.id,
        version_number: next_number,
        title: &page.title,
        content_json: page.content_json.clone(),
        content_html: &page.content_html,
        content_stripped: page.content_stripped.as_deref(),
        snapshot_reason: reason,
        actor_type: prov.actor_type,
        correlation_id: Some(prov.correlation_id.as_str()),
        created_by_id: actor_id,
        created_at: laravel::now(),
    })
    .await
}

enum SaveTxOutcome {
    Conflict,
    ChangeRequestRequired,
    Saved {
        refreshed: Page,
        prev_title: String,
        prev_stripped: Option<String>,
        prev_doc: Value,
        propagations: Vec<crate::http::handlers::page_synced_blocks::SyncedBlockPropagation>,
        crdt_bytes: Vec<u8>,
    },
}

pub async fn save_content(
    page: &Page,
    actor: &User,
    title: Option<String>,
    content_json: &Value,
    expected_version: i32,
) -> laravel::Result<Result<Page, ContentSaveError>> {
    let sanitized_input = tiptap::sanitize_doc_for_page(content_json);
    let page_id = page.id;
    let pid = page.id as i64;
    let actor_id = actor.id;
    let now: Timestamp = laravel::now().into();

    let outcome = db::transaction(async |_| {
        db::query!("SELECT id FROM pages WHERE id = {pid} FOR UPDATE")
            .select_as::<IdRow>()
            .await?;
        let current = Page::find_or_fail(page_id).await?;
        if current
            .resolve_space()
            .await?
            .is_some_and(|space| crate::models::space_requires_change_requests(&space))
        {
            return Ok(SaveTxOutcome::ChangeRequestRequired);
        }
        if current.content_version != expected_version {
            return Ok(SaveTxOutcome::Conflict);
        }

        let prev_title = current.title.clone();
        let prev_stripped = current.content_stripped.clone();
        let prev_doc = current.content_json.clone();

        let mut doc = sanitized_input.clone();
        let propagations =
            crate::http::handlers::page_synced_blocks::sanitize_and_propagate_on_page_save(actor, &current, &mut doc)
                .await?;
        let content_html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
        let content_stripped = tiptap::extract_text(&doc);

        let next_title = title
            .as_deref()
            .map(normalize_title)
            .unwrap_or_else(|| current.title.clone());
        if let Some(reason) = snapshot_reason_for(&current, &content_stripped, now).await? {
            snapshot(&current, actor_id, reason).await?;
        }

        let next_slug = slugify(&next_title);
        let stripped = Some(content_stripped.clone());
        let actor_id_i64 = actor_id as i64;
        let prov = provenance::current();
        let last_actor_type = prov.actor_type.as_str();
        let last_correlation_id = prov.correlation_id;
        let updated = db::query!(
            "UPDATE pages
             SET title = {next_title},
                 slug = {next_slug},
                 content_json = {doc},
                 content_html = {content_html},
                 content_stripped = {stripped},
                 content_version = content_version + 1,
                 last_actor_type = {last_actor_type},
                 last_correlation_id = {last_correlation_id},
                 updated_by_id = {actor_id_i64},
                 updated_at = {now}
             WHERE id = {pid} AND content_version = {expected_version}
             RETURNING id"
        )
        .update_returning_as::<IdRow>()
        .await?;
        let Some(_row) = updated else {
            return Ok(SaveTxOutcome::Conflict);
        };

        let crdt_bytes = crate::services::docs_collab::sync_crdt_from_doc(page_id, &doc).await?;

        let refreshed = Page::find_or_fail(page_id).await?;
        sync_page_logs(&refreshed, &doc, actor_id).await?;
        Ok(SaveTxOutcome::Saved {
            refreshed,
            prev_title,
            prev_stripped,
            prev_doc,
            propagations,
            crdt_bytes,
        })
    })
    .await?;

    let (mut refreshed, prev_title, prev_stripped, prev_doc, propagations, crdt_bytes) = match outcome {
        SaveTxOutcome::ChangeRequestRequired => {
            return Ok(Err(ContentSaveError::ChangeRequestRequired {
                change_request_required: true,
                message: "Direct edits are disabled; use a Change Request.".to_owned(),
            }));
        }
        SaveTxOutcome::Conflict => {
            let latest = Page::find_or_fail(page_id).await?;
            let updated_by = match latest.updated_by_id {
                Some(uid) => User::find(uid).await?.map(|u| u.name),
                None => None,
            };
            return Ok(Err(ContentSaveError::Conflict(ContentConflict {
                conflict: true,
                current_version: latest.content_version,
                current_title: latest.title,
                current_content_json: latest.content_json,
                updated_by,
                updated_at: latest.updated_at,
            })));
        }
        SaveTxOutcome::Saved {
            refreshed,
            prev_title,
            prev_stripped,
            prev_doc,
            propagations,
            crdt_bytes,
        } => (refreshed, prev_title, prev_stripped, prev_doc, propagations, crdt_bytes),
    };

    crate::http::handlers::page_synced_blocks::emit_synced_block_propagations(&propagations).await;

    if refreshed.title != prev_title || refreshed.content_json != prev_doc {
        on_page_content_or_title_changed(&mut refreshed, actor.id).await?;
    }

    broadcast_content(&refreshed, actor).await;
    let _ = broadcast::event(PageCrdtDeltaBroadcast {
        page_id: refreshed.id,
        actor_id: actor.id,
        actor_name: actor.name.clone(),
        update_b64: BASE64.encode(&crdt_bytes),
        content_version: refreshed.content_version,
        updated_at: refreshed.updated_at,
        reset: true,
    })
    .to_others()
    .await;

    if let Some(space_id) = refreshed.space_id
        && let Err(err) = crate::services::docs_git_sync::dispatch_auto_push_if_enabled(space_id).await
    {
        tracing::warn!(space_id, error = %err, "Failed to dispatch git auto_push after save_content");
    }

    let prev_mentions = tiptap::extract_mentions(&prev_doc);
    let new_mentions = tiptap::extract_mentions(&refreshed.content_json);
    let (prev_user_ids, _) = resolve_mentioned_targets(refreshed.organization_id, &prev_mentions).await?;
    let (new_user_ids, _) = resolve_mentioned_targets(refreshed.organization_id, &new_mentions).await?;
    let prev_set: HashSet<u64> = prev_user_ids.into_iter().collect();
    let delta_user_ids: Vec<u64> = new_user_ids.into_iter().filter(|uid| !prev_set.contains(uid)).collect();

    if !delta_user_ids.is_empty() {
        let excerpt: String = refreshed
            .content_stripped
            .as_deref()
            .unwrap_or_default()
            .chars()
            .take(180)
            .collect();
        docs_notifications::dispatch_page_mentions(&refreshed, actor, &delta_user_ids, &excerpt).await?;
    }

    let prev_text = prev_stripped.as_deref().unwrap_or("");
    let next_text = refreshed.content_stripped.as_deref().unwrap_or("");
    if refreshed.title != prev_title || next_text != prev_text {
        docs_notifications::dispatch_page_updated(&refreshed, actor, &delta_user_ids).await?;
    }

    let mut updated_fields = Vec::new();
    if refreshed.title != prev_title {
        updated_fields.push("title".to_owned());
    }
    if refreshed.content_json != prev_doc {
        updated_fields.push("content".to_owned());
    }
    if !updated_fields.is_empty() {
        dispatch_page_updated_event(&refreshed, actor.id, updated_fields).await;
    }

    Ok(Ok(refreshed))
}

async fn snapshot_reason_for(
    current: &Page,
    next_stripped: &str,
    now: Timestamp,
) -> laravel::Result<Option<PageVersionReason>> {
    let latest = PageVersion::query()
        .filter(PageVersion::page_id.eq(current.id))
        .order_by(PageVersion::version_number.desc())
        .first()
        .await?;
    let Some(latest) = latest else {
        return Ok(Some(PageVersionReason::Auto));
    };
    if now.as_second() - latest.created_at.as_second() >= AUTO_SNAPSHOT_INTERVAL_SECS {
        return Ok(Some(PageVersionReason::Auto));
    }
    let previous = current.content_stripped.as_deref().unwrap_or_default().chars().count();
    let next = next_stripped.chars().count();
    if previous.abs_diff(next) >= MAJOR_EDIT_CHAR_DELTA {
        return Ok(Some(PageVersionReason::PreMajorEdit));
    }
    Ok(None)
}

pub async fn broadcast_content(page: &Page, actor: &User) {
    let serialized_len = serde_json::to_string(&page.content_json).map_or(usize::MAX, |s| s.len());
    let requires_refresh = serialized_len > BROADCAST_CONTENT_LIMIT;
    let _ = broadcast::event(PageContentSynced {
        page_id: page.id,
        actor_id: actor.id,
        actor_name: actor.name.clone(),
        title: page.title.clone(),
        content_version: page.content_version,
        updated_at: page.updated_at,
        content_json: (!requires_refresh).then(|| page.content_json.clone()),
        requires_refresh,
    })
    .to_others()
    .await;
}

/// Restores a snapshot after first preserving the current content as a `pre_restore` version.
pub async fn restore_version(
    page: &Page,
    version: &PageVersion,
    actor: &User,
) -> laravel::Result<Result<Page, ContentSaveError>> {
    let page_id = page.id;
    let pid = page.id as i64;
    let actor_id = actor.id as i64;
    let now: Timestamp = laravel::now().into();
    let sanitized_doc = tiptap::sanitize_doc_for_page(&version.content_json);
    let title = version.title.clone();
    let slug = slugify(&title);

    let outcome = db::transaction(async |_| {
        db::query!("SELECT id FROM pages WHERE id = {pid} FOR UPDATE")
            .select_as::<IdRow>()
            .await?;
        let current = Page::find_or_fail(page_id).await?;
        if current
            .resolve_space()
            .await?
            .is_some_and(|space| crate::models::space_requires_change_requests(&space))
        {
            return Ok(None);
        }

        let mut doc = sanitized_doc.clone();
        let propagations =
            crate::http::handlers::page_synced_blocks::sanitize_and_propagate_on_page_save(actor, &current, &mut doc)
                .await?;
        let content_html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
        let stripped = Some(tiptap::extract_text(&doc));

        snapshot(&current, actor.id, PageVersionReason::PreRestore).await?;
        let prov = provenance::current();
        let last_actor_type = prov.actor_type.as_str();
        let last_correlation_id = prov.correlation_id;
        db::query!(
            "UPDATE pages
             SET title = {title}, slug = {slug}, content_json = {doc}, content_html = {content_html},
                 content_stripped = {stripped}, content_version = content_version + 1,
                 last_actor_type = {last_actor_type}, last_correlation_id = {last_correlation_id},
                 updated_by_id = {actor_id}, updated_at = {now}
             WHERE id = {pid}"
        )
        .update()
        .await?;
        let crdt_bytes = crate::services::docs_collab::sync_crdt_from_doc(page_id, &doc).await?;
        let refreshed = Page::find_or_fail(page_id).await?;
        sync_page_logs(&refreshed, &doc, actor.id).await?;
        Ok(Some((refreshed, propagations, crdt_bytes)))
    })
    .await?;

    let Some((mut restored, propagations, crdt_bytes)) = outcome else {
        return Ok(Err(ContentSaveError::ChangeRequestRequired {
            change_request_required: true,
            message: "Direct edits are disabled; use a Change Request.".to_owned(),
        }));
    };

    crate::http::handlers::page_synced_blocks::emit_synced_block_propagations(&propagations).await;
    on_page_content_or_title_changed(&mut restored, actor.id).await?;
    dispatch_page_updated_event(&restored, actor.id, vec!["title".to_owned(), "content".to_owned()]).await;
    broadcast_content(&restored, actor).await;
    let _ = broadcast::event(PageCrdtDeltaBroadcast {
        page_id: restored.id,
        actor_id: actor.id,
        actor_name: actor.name.clone(),
        update_b64: BASE64.encode(&crdt_bytes),
        content_version: restored.content_version,
        updated_at: restored.updated_at,
        reset: true,
    })
    .to_others()
    .await;
    if let Some(space_id) = restored.space_id
        && let Err(err) = crate::services::docs_git_sync::dispatch_auto_push_if_enabled(space_id).await
    {
        tracing::warn!(space_id, error = %err, "Failed to dispatch git auto_push after restore_version");
    }
    Ok(Ok(restored))
}

fn current_automation_depth(prov: &provenance::Provenance) -> u8 {
    laravel::context::get::<u8>("automation.depth").unwrap_or(if prov.actor_type == provenance::ActorType::Automation {
        1
    } else {
        0
    })
}

pub async fn dispatch_page_updated_event(page: &Page, actor_id: u64, updated_fields: Vec<String>) {
    let prov = provenance::current();
    let project_id = match project_ids_for_pages(&[page.id]).await {
        Ok(map) => map.get(&page.id).copied(),
        Err(_) => None,
    };
    if let Err(err) = (PageUpdated {
        page_id: page.id,
        organization_id: page.organization_id,
        space_id: page.space_id.unwrap_or(0),
        project_id,
        title: page.title.clone(),
        slug: page.slug.clone(),
        updated_fields,
        actor_id,
        actor_type: prov.actor_type,
        correlation_id: Some(prov.correlation_id.clone()),
        origin_rule_id: prov.origin_rule_id,
        automation_depth: current_automation_depth(&prov),
    })
    .dispatch()
    .await
    {
        tracing::warn!(page_id = page.id, error = %err, "Failed to dispatch PageUpdated event");
    }
}

pub async fn dispatch_page_published_event(page: &Page, actor_id: u64, version_number: i32) {
    let prov = provenance::current();
    let project_id = match project_ids_for_pages(&[page.id]).await {
        Ok(map) => map.get(&page.id).copied(),
        Err(_) => None,
    };
    if let Err(err) = (PagePublished {
        page_id: page.id,
        organization_id: page.organization_id,
        space_id: page.space_id.unwrap_or(0),
        project_id,
        title: page.title.clone(),
        slug: page.slug.clone(),
        version_number,
        actor_id,
        actor_type: prov.actor_type,
        correlation_id: Some(prov.correlation_id.clone()),
        origin_rule_id: prov.origin_rule_id,
        automation_depth: current_automation_depth(&prov),
    })
    .dispatch()
    .await
    {
        tracing::warn!(page_id = page.id, error = %err, "Failed to dispatch PagePublished event");
    }
}

pub async fn on_page_content_or_title_changed(page: &mut Page, _actor_id: u64) -> laravel::Result<()> {
    if let Err(err) = (crate::jobs::IndexPageEmbeddingsJob { page_id: page.id })
        .dispatch()
        .await
    {
        tracing::warn!(page_id = page.id, error = %err, "Failed to dispatch IndexPageEmbeddingsJob after page update");
    }
    if page.approval_status != PageApprovalStatus::Approved {
        return Ok(());
    }

    let space = page.resolve_space().await?;
    let behavior = space.as_ref().map_or("mark_edited", PageSpace::approval_edit_behavior);
    let pid = page.id as i64;
    let now: Timestamp = laravel::now().into();

    if behavior == "reset_status" {
        db::transaction(async |_| {
            db::query!(
                "UPDATE pages
                 SET approval_status = 'draft', edited_after_approval = FALSE, updated_at = {now}
                 WHERE id = {pid}"
            )
            .update()
            .await?;
            db::query!(
                "UPDATE page_approvals
                 SET status = 'draft', edited_after_approval = FALSE, updated_at = {now}
                 WHERE id = (
                     SELECT id FROM page_approvals
                     WHERE page_id = {pid} AND status = 'approved'
                     ORDER BY decided_at DESC NULLS LAST, id DESC
                     LIMIT 1
                 )"
            )
            .update()
            .await?;
            Ok(())
        })
        .await?;
        page.approval_status = PageApprovalStatus::Draft;
        page.edited_after_approval = false;
    } else {
        db::transaction(async |_| {
            db::query!(
                "UPDATE pages
                 SET edited_after_approval = TRUE, updated_at = {now}
                 WHERE id = {pid}"
            )
            .update()
            .await?;
            db::query!(
                "UPDATE page_approvals
                 SET edited_after_approval = TRUE, updated_at = {now}
                 WHERE id = (
                     SELECT id FROM page_approvals
                     WHERE page_id = {pid} AND status = 'approved'
                     ORDER BY decided_at DESC NULLS LAST, id DESC
                     LIMIT 1
                 )"
            )
            .update()
            .await?;
            Ok(())
        })
        .await?;
        page.edited_after_approval = true;
    }

    Ok(())
}

pub async fn resolve_issue_keys(organization_id: u64, keys: &[String]) -> laravel::Result<HashMap<String, Issue>> {
    let mut resolved = HashMap::new();
    if keys.is_empty() {
        return Ok(resolved);
    }

    for issue in Issue::query()
        .filter(Issue::organization_id.eq(organization_id) & Issue::key.is_in(keys))
        .get()
        .await?
    {
        resolved.insert(issue.key.clone(), issue);
    }

    let missing: Vec<String> = keys.iter().filter(|k| !resolved.contains_key(*k)).cloned().collect();
    if !missing.is_empty() {
        let redirects = IssueKeyRedirect::query()
            .filter(IssueKeyRedirect::organization_id.eq(organization_id) & IssueKeyRedirect::old_key.is_in(&missing))
            .get()
            .await?;
        for redirect in redirects {
            if let Some(issue) = Issue::find(redirect.issue_id).await? {
                resolved.insert(redirect.old_key.clone(), issue);
            }
        }
    }
    Ok(resolved)
}

pub async fn sync_page_logs(page: &Page, doc: &Value, actor_id: u64) -> laravel::Result<()> {
    let pid = page.id as i64;
    db::query!("DELETE FROM page_logs WHERE page_id = {pid} AND entity_type IN ('issue', 'page')")
        .delete()
        .await?;

    let keys = tiptap::extract_issue_keys(doc);
    let issues = resolve_issue_keys(page.organization_id, &keys).await?;
    let mut seen_issues = HashSet::new();
    for key in &keys {
        let Some(issue) = issues.get(key) else {
            continue;
        };
        if !seen_issues.insert(issue.id) {
            continue;
        }
        create!(PageLog {
            organization_id: page.organization_id,
            page_id: page.id,
            entity_type: PageLogEntityType::Issue,
            entity_identifier: Some(issue.key.as_str()),
            entity_id: Some(issue.id),
            target_issue_id: Some(issue.id),
            created_by_id: Some(actor_id),
            created_at: laravel::now(),
        })
        .await?;
    }

    let link_ids: Vec<u64> = tiptap::extract_page_links(doc)
        .into_iter()
        .filter(|id| *id != page.id)
        .collect();
    if !link_ids.is_empty() {
        let targets = Page::query()
            .filter(
                Page::id.is_in(&link_ids) & Page::organization_id.eq(page.organization_id) & Page::deleted_at.is_null(),
            )
            .pluck(Page::id)
            .await?;
        for target in targets {
            create!(PageLog {
                organization_id: page.organization_id,
                page_id: page.id,
                entity_type: PageLogEntityType::Page,
                entity_identifier: Some(target.to_string()),
                entity_id: Some(target),
                target_page_id: Some(target),
                created_by_id: Some(actor_id),
                created_at: laravel::now(),
            })
            .await?;
        }
    }

    sync_inline_tasks(page, doc).await?;
    crate::http::handlers::page_synced_blocks::sync_synced_block_refs(page, doc).await?;
    Ok(())
}

async fn sync_inline_tasks(page: &Page, doc: &Value) -> laravel::Result<()> {
    let pid = page.id as i64;
    let tasks = tiptap::extract_inline_tasks(doc);
    if tasks.is_empty() {
        db::query!("DELETE FROM page_inline_tasks WHERE page_id = {pid}")
            .delete()
            .await?;
        return Ok(());
    }

    let candidate_assignees: Vec<u64> = tasks
        .iter()
        .filter_map(|t| t.assignee_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let valid_assignees: HashSet<u64> = if candidate_assignees.is_empty() {
        HashSet::new()
    } else {
        OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(page.organization_id)
                    & OrganizationMember::user_id.is_in(&candidate_assignees),
            )
            .pluck(OrganizationMember::user_id)
            .await?
            .into_iter()
            .collect()
    };

    let task_keys: Vec<String> = tasks.iter().map(|t| t.task_key.clone()).collect();
    db::query!("DELETE FROM page_inline_tasks WHERE page_id = {pid} AND task_key NOT IN ({...task_keys})")
        .delete()
        .await?;

    let oid = page.organization_id as i64;
    let now: Timestamp = laravel::now().into();
    for task in tasks {
        let assignee_id = task
            .assignee_id
            .filter(|aid| valid_assignees.contains(aid))
            .map(|aid| aid as i64);
        let body_text = if task.body_text.is_empty() {
            "Untitled task".to_owned()
        } else {
            task.body_text
        };
        let task_key = task.task_key;
        let checked = task.checked;
        let due_date = task.due_date;
        let position = task.position;
        db::query!(
            "INSERT INTO page_inline_tasks
             (organization_id, page_id, task_key, body_text, checked, assignee_id, due_date, position, created_at, updated_at)
             VALUES ({oid}, {pid}, {task_key}, {body_text}, {checked}, {assignee_id}::bigint, {due_date}::varchar, {position}, {now}, {now})
             ON CONFLICT (page_id, task_key) DO UPDATE SET
                 body_text = EXCLUDED.body_text,
                 checked = EXCLUDED.checked,
                 assignee_id = EXCLUDED.assignee_id,
                 due_date = EXCLUDED.due_date,
                 position = EXCLUDED.position,
                 updated_at = EXCLUDED.updated_at"
        )
        .insert()
        .await?;
    }
    Ok(())
}

pub async fn issue_preview(user: &User, mut issue: Issue) -> laravel::Result<Option<Value>> {
    if IssuePolicy::view(user, &issue).await? != Access::allow() {
        return Ok(None);
    }
    issue
        .load((Issue::status, Issue::priority, Issue::issue_type, Issue::assignee))
        .await?;
    Ok(Some(json!({
        "id": issue.id,
        "key": issue.key,
        "summary": issue.summary,
        "status": *issue.status,
        "priority": *issue.priority,
        "issue_type": *issue.issue_type,
        "assignee": issue.assignee.as_ref().map(User::to_summary),
        "url": format!("/browse/{}", issue.key),
        "restricted": false,
    })))
}

/// Builds the viewer-specific issue card map so restricted issues never leak through a shared page.
pub async fn issue_previews(user: &User, page: &Page) -> laravel::Result<HashMap<String, Value>> {
    let keys = tiptap::extract_issue_keys(&page.content_json);
    let issues = resolve_issue_keys(page.organization_id, &keys).await?;
    let mut previews = HashMap::new();
    for key in keys {
        let preview = match issues.get(&key) {
            Some(issue) => issue_preview(user, issue.clone()).await?,
            None => None,
        };
        previews.insert(
            key.clone(),
            preview.unwrap_or_else(|| json!({ "key": key, "restricted": true })),
        );
    }
    Ok(previews)
}

pub async fn issue_summaries_for_export(user: &User, page: &Page) -> laravel::Result<HashMap<String, String>> {
    let keys = tiptap::extract_issue_keys(&page.content_json);
    let issues = resolve_issue_keys(page.organization_id, &keys).await?;
    let mut summaries = HashMap::new();
    for key in keys {
        let summary = match issues.get(&key) {
            Some(issue) if IssuePolicy::view(user, issue).await? == Access::allow() => issue.summary.clone(),
            _ => "(Restricted)".to_owned(),
        };
        summaries.insert(key, summary);
    }
    Ok(summaries)
}

pub async fn visible_pages(user: &User, organization_id: u64, ids: &[u64]) -> laravel::Result<Vec<Value>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let projects = project_ids_for_pages(ids).await?;
    let project_map: HashMap<u64, Project> = if projects.is_empty() {
        HashMap::new()
    } else {
        let pids: Vec<u64> = projects.values().copied().collect::<HashSet<_>>().into_iter().collect();
        Project::find_many(pids).await?.into_iter().map(|p| (p.id, p)).collect()
    };
    let pages = Page::query()
        .filter(Page::id.is_in(ids) & Page::organization_id.eq(organization_id) & Page::deleted_at.is_null())
        .order_by(Page::updated_at.desc())
        .get()
        .await?;

    let is_guest = PagePolicy::membership(user, organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    let mut out = Vec::new();
    for page in pages {
        if PagePolicy::view(user, &page).await? != Access::allow() {
            continue;
        }
        let project_id = projects.get(&page.id).copied();
        let url = if is_guest {
            format!("/docs/{}", page.id)
        } else {
            page.url_for(project_id)
        };
        out.push(json!({
            "id": page.id,
            "title": page.title,
            "icon_emoji": page.icon_emoji,
            "scope": page.scope,
            "space_id": page.space_id,
            "content_type": page.content_type,
            "access": page.access,
            "project_id": project_id,
            "project_key": project_id.and_then(|pid| project_map.get(&pid)).map(|p| p.key.clone()),
            "url": url,
            "updated_at": page.updated_at,
        }));
    }
    Ok(out)
}

pub async fn linked_docs_for_issue(user: &User, issue: &Issue) -> laravel::Result<Vec<Value>> {
    let page_ids: Vec<u64> = PageLog::query()
        .filter(PageLog::target_issue_id.eq(issue.id) & PageLog::entity_type.eq(PageLogEntityType::Issue))
        .pluck(PageLog::page_id)
        .await?
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    visible_pages(user, issue.organization_id, &page_ids).await
}

pub async fn page_links(user: &User, page: &Page) -> laravel::Result<Value> {
    let backlink_ids: Vec<u64> = PageLog::query()
        .filter(PageLog::target_page_id.eq(page.id) & PageLog::entity_type.eq(PageLogEntityType::Page))
        .pluck(PageLog::page_id)
        .await?;
    let forward_ids: Vec<u64> = PageLog::query()
        .filter(PageLog::page_id.eq(page.id) & PageLog::entity_type.eq(PageLogEntityType::Page))
        .get()
        .await?
        .into_iter()
        .filter_map(|log| log.target_page_id)
        .collect();
    let issue_ids: Vec<u64> = PageLog::query()
        .filter(PageLog::page_id.eq(page.id) & PageLog::entity_type.eq(PageLogEntityType::Issue))
        .get()
        .await?
        .into_iter()
        .filter_map(|log| log.target_issue_id)
        .collect();

    let mut issues = Vec::new();
    if !issue_ids.is_empty() {
        for issue in Issue::query().filter(Issue::id.is_in(&issue_ids)).get().await? {
            if let Some(preview) = issue_preview(user, issue).await? {
                issues.push(preview);
            }
        }
    }

    Ok(json!({
        "issues": issues,
        "backlinks": visible_pages(user, page.organization_id, &backlink_ids).await?,
        "forward_links": visible_pages(user, page.organization_id, &forward_ids).await?,
    }))
}

pub async fn contributors(page: &Page) -> laravel::Result<Vec<Value>> {
    let mut ids = vec![page.owned_by_id];
    ids.extend(page.updated_by_id);
    ids.extend(
        PageVersion::query()
            .filter(PageVersion::page_id.eq(page.id))
            .pluck(PageVersion::created_by_id)
            .await?,
    );
    let mut seen = HashSet::new();
    ids.retain(|id| seen.insert(*id));

    let users: HashMap<u64, User> = User::query()
        .filter(User::id.is_in(&ids))
        .get()
        .await?
        .into_iter()
        .map(|u| (u.id, u))
        .collect();
    Ok(ids
        .iter()
        .filter_map(|id| users.get(id))
        .map(|u| json!(u.to_summary()))
        .collect())
}

pub async fn page_dto(page: &Page, user: &User, project: Option<&Project>) -> laravel::Result<Value> {
    let is_guest = PagePolicy::membership(user, page.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    let is_favorite = PageFavorite::query()
        .filter(PageFavorite::page_id.eq(page.id) & PageFavorite::user_id.eq(user.id))
        .exists()
        .await?;
    let owner = User::find(page.owned_by_id).await?.map(|u| {
        let mut val = json!(u.to_summary());
        if is_guest && let Some(obj) = val.as_object_mut() {
            obj.insert("email".to_owned(), Value::Null);
        }
        val
    });
    let label_ids: Vec<u64> = PageLabelAssignment::query()
        .filter(PageLabelAssignment::page_id.eq(page.id))
        .pluck(PageLabelAssignment::page_label_id)
        .await?;
    let labels = if label_ids.is_empty() {
        Vec::new()
    } else {
        PageLabel::query().filter(PageLabel::id.is_in(&label_ids)).get().await?
    };
    let project_id = project.map(|p| p.id);

    let verified_by = match page.verified_by_id {
        Some(uid) => User::find(uid).await?.map(|u| {
            let mut val = json!(u.to_summary());
            if is_guest && let Some(obj) = val.as_object_mut() {
                obj.insert("email".to_owned(), Value::Null);
            }
            val
        }),
        None => None,
    };
    let url = if is_guest {
        format!("/docs/{}", page.id)
    } else {
        page.url_for(project_id)
    };
    let content_json =
        crate::http::handlers::page_synced_blocks::hydrate_synced_blocks_for_viewer(user, &page.content_json).await?;

    Ok(json!({
        "id": page.id,
        "organization_id": page.organization_id,
        "space_id": page.space_id,
        "parent_id": page.parent_id,
        "title": page.title,
        "slug": page.slug,
        "icon_emoji": page.icon_emoji,
        "logo_props": page.logo_props,
        "cover_color": page.cover_color,
        "access": page.access,
        "content_type": page.content_type,
        "published_at": page.published_at,
        "approval_status": page.approval_status,
        "edited_after_approval": page.edited_after_approval,
        "verified_at": page.verified_at,
        "verified_by_id": page.verified_by_id,
        "verified_by": verified_by,
        "verified_until": page.verified_until,
        "verification_status": page.verification_status,
        "is_locked": page.is_locked,
        "is_global": page.is_global,
        "scope": page.scope,
        "view_props": page.view_props,
        "properties": page.properties,
        "content_json": content_json,
        "content_version": page.content_version,
        "owned_by_id": page.owned_by_id,
        "owner": owner,
        "project_id": project_id,
        "project": project.map(|p| json!({ "id": p.id, "key": p.key, "name": p.name, "avatar_color": p.avatar_color, "avatar_url": p.avatar_url() })),
        "archived_at": page.archived_at,
        "created_at": page.created_at,
        "updated_at": page.updated_at,
        "is_favorite": is_favorite,
        "labels": labels,
        "url": url,
    }))
}

/// Lists the viewer's visible pages for one docs space as a flat, rank-ordered list for the sidebar tree.
pub async fn tree_items(
    user: &User,
    organization_id: u64,
    project: Option<&Project>,
    include_archived: bool,
) -> laravel::Result<Vec<Value>> {
    let space = match project {
        Some(project) => docs_spaces::ensure_project_space(project, user.id).await?,
        None => docs_spaces::ensure_default_workspace_space(organization_id, user.id).await?,
    };
    tree_items_in_space(user, &space, include_archived).await
}

pub async fn tree_items_in_space(
    user: &User,
    space: &PageSpace,
    include_archived: bool,
) -> laravel::Result<Vec<Value>> {
    let visible_map = docs_permissions::visible_tree_page_ids_in_space(user, space, include_archived).await?;
    if visible_map.is_empty() {
        return Ok(Vec::new());
    }

    let visible_ids: Vec<u64> = visible_map.keys().copied().collect();
    let mut pages = Page::query().filter(Page::id.is_in(&visible_ids)).get().await?;
    let page_projects = project_ids_for_pages(&visible_ids).await?;

    let can_administer_space = PageSpacePolicy::has_permission(user, space, DocsPermission::AdminSpace).await?;
    let can_restrict_space = PageSpacePolicy::has_permission(user, space, DocsPermission::RestrictPages).await?;

    pages.sort_by(|a, b| {
        a.sort_order
            .as_bytes()
            .cmp(b.sort_order.as_bytes())
            .then(a.id.cmp(&b.id))
    });

    let favorites: HashSet<u64> = PageFavorite::query()
        .filter(PageFavorite::user_id.eq(user.id) & PageFavorite::organization_id.eq(space.organization_id))
        .pluck(PageFavorite::page_id)
        .await?
        .into_iter()
        .collect();

    let is_guest = PagePolicy::membership(user, space.organization_id)
        .await?
        .is_some_and(|m| m.role.is_guest());
    let mut items = Vec::with_capacity(pages.len());
    for page in &pages {
        let project_id = page_projects.get(&page.id).copied().or(space.project_id);
        let has_restricted_ancestor = visible_map.get(&page.id).copied().unwrap_or(false);
        let can_move = if is_guest {
            false
        } else if has_restricted_ancestor {
            docs_permissions::evaluate_page_access(user, page).await?.restrictable
        } else {
            page.owned_by_id == user.id
                || (page.access == PageAccess::Public && (can_administer_space || can_restrict_space))
        };
        let url = if is_guest {
            format!("/docs/{}", page.id)
        } else {
            page.url_for(project_id)
        };
        items.push(json!({
            "id": page.id,
            "parent_id": page.parent_id,
            "space_id": page.space_id.unwrap_or(space.id),
            "title": page.title,
            "icon_emoji": page.icon_emoji,
            "access": page.access,
            "content_type": page.content_type,
            "published_at": page.published_at,
            "has_restricted_ancestor": has_restricted_ancestor,
            "approval_status": page.approval_status,
            "verification_status": page.verification_status,
            "is_locked": page.is_locked,
            "archived_at": page.archived_at,
            "sort_order": page.sort_order,
            "owned_by_id": page.owned_by_id,
            "can_move": can_move,
            "is_favorite": favorites.contains(&page.id),
            "updated_at": page.updated_at,
            "url": url,
        }));
    }
    Ok(items)
}

pub async fn set_archived(page: &Page, archived: bool) -> laravel::Result<()> {
    let ids = subtree_ids(page.id).await?;
    let now: Timestamp = laravel::now().into();
    let archived_at = archived.then_some(now);
    db::query!("UPDATE pages SET archived_at = {archived_at}, updated_at = {now} WHERE id IN ({...ids})")
        .update()
        .await?;
    Ok(())
}

pub async fn soft_delete(page: &Page) -> laravel::Result<()> {
    soft_delete_by(page, None).await
}

pub async fn soft_delete_by(page: &Page, deleted_by: Option<u64>) -> laravel::Result<()> {
    let ids = subtree_ids(page.id).await?;
    let now: Timestamp = laravel::now().into();
    let actor = deleted_by.map(|id| id as i64);
    db::transaction(async |_| {
        db::query!(
            "UPDATE pages
             SET deleted_at = {now}, deleted_by = {actor}::bigint, updated_at = {now}
             WHERE id IN ({...ids})"
        )
        .update()
        .await?;
        db::query!("DELETE FROM page_favorites WHERE page_id IN ({...ids})")
            .delete()
            .await?;
        Ok(())
    })
    .await?;
    crate::services::page_ai::purge_pages_embeddings(&ids).await?;
    Ok(())
}

pub async fn restore_from_trash(page: &Page) -> laravel::Result<()> {
    let pid = page.id as i64;
    let now: Timestamp = laravel::now().into();
    let deleted_at = page.deleted_at;
    let org_id = page.organization_id;
    let clear_parent = match page.parent_id {
        Some(parent_id) => match Page::find(parent_id).await? {
            Some(parent) => {
                parent.organization_id != org_id
                    || parent.is_deleted()
                    || parent.space_id != page.space_id
                    || parent.content_type != PageContentType::Page
            }
            None => true,
        },
        None => false,
    };
    db::transaction(async |_| {
        db::query!(
            "WITH RECURSIVE tree AS (
                 SELECT id FROM pages WHERE id = {pid}
                 UNION
                 SELECT p.id FROM pages p
                 INNER JOIN tree t ON p.parent_id = t.id
                 WHERE p.deleted_at IS NOT DISTINCT FROM {deleted_at}
             )
             UPDATE pages
             SET deleted_at = NULL,
                 deleted_by = NULL,
                 parent_id = CASE WHEN id = {pid} AND {clear_parent} THEN NULL ELSE parent_id END,
                 updated_at = {now}
             WHERE id IN (SELECT id FROM tree)"
        )
        .update()
        .await?;
        Ok(())
    })
    .await?;
    Ok(())
}

pub struct DuplicatePageOptions {
    pub include_subpages: bool,
    pub parent_id: Option<u64>,
    pub title: Option<String>,
}

pub async fn duplicate_page(actor: &User, source: &Page, opts: DuplicatePageOptions) -> laravel::Result<Page> {
    if source.is_deleted() {
        return Err(laravel::abort(404));
    }
    actor.authorize(PagePolicy::view, source).await?;

    let source_project = source.project().await?;
    let project_id = source_project.as_ref().map(|p| p.id);
    let source_space = source.resolve_space().await?;
    let space_id = match source_space.as_ref() {
        Some(sp) => {
            actor.authorize(PagePolicy::create_in_space, sp).await?;
            Some(sp.id)
        }
        None => {
            match source_project.as_ref() {
                Some(project) => actor.authorize(PagePolicy::create_in_project, project).await?,
                None => {
                    let org = Organization::find_or_fail(source.organization_id).await?;
                    actor.authorize(PagePolicy::create_in_org, &org).await?;
                }
            }
            None
        }
    };

    if source.content_type == PageContentType::BlogPost && opts.parent_id.is_some() {
        invalid!(parent_id => "Blog posts cannot be nested under a parent page.");
    }

    let root_parent_id = match opts.parent_id {
        Some(pid) => {
            let parent = match space_id {
                Some(sid) => ensure_valid_parent_in_space(source.organization_id, pid, sid, None).await?,
                None => ensure_valid_parent(source.organization_id, pid, source.scope, project_id, None).await?,
            };
            if PagePolicy::view(actor, &parent).await? != Access::allow() {
                invalid!(parent_id => "The selected parent page does not exist.");
            }
            Some(pid)
        }
        None => match source.parent_id {
            Some(spid) => match Page::find(spid).await? {
                Some(parent)
                    if parent.organization_id == source.organization_id
                        && !parent.is_deleted()
                        && parent.content_type == PageContentType::Page
                        && parent.space_id == source.space_id
                        && parent.scope == source.scope
                        && parent.project_id().await? == project_id
                        && PagePolicy::view(actor, &parent).await? == Access::allow() =>
                {
                    Some(spid)
                }
                _ => None,
            },
            None => None,
        },
    };

    let mut pages_to_clone = vec![source.clone()];
    if opts.include_subpages {
        let mut queue = VecDeque::new();
        let mut seen = HashSet::from([source.id]);
        queue.push_back(source.id);
        while let Some(curr_id) = queue.pop_front() {
            let children = Page::query()
                .filter(
                    Page::parent_id.eq(curr_id)
                        & Page::organization_id.eq(source.organization_id)
                        & Page::deleted_at.is_null()
                        & Page::moved_to_page_id.is_null(),
                )
                .order_by(Page::sort_order.asc())
                .order_by(Page::id.asc())
                .get()
                .await?;
            for child in children {
                if !seen.insert(child.id) {
                    continue;
                }
                if PagePolicy::view(actor, &child).await? != Access::allow() {
                    continue;
                }
                queue.push_back(child.id);
                pages_to_clone.push(child);
            }
        }
    }

    let root_title = opts
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_title)
        .unwrap_or_else(|| normalize_title(&format!("Copy of {}", source.title)));

    let newly_stored_objects: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let stored_tracker = Arc::clone(&newly_stored_objects);
    let created_asset_ids: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
    let asset_id_tracker = Arc::clone(&created_asset_ids);
    let org_id = source.organization_id;

    let tx_res: laravel::Result<Page> = db::transaction(async |_| {
        let mut id_map: HashMap<u64, Page> = HashMap::new();
        let mut created_pairs: Vec<(Page, Page)> = Vec::with_capacity(pages_to_clone.len());
        let mut last_rank_by_parent: HashMap<Option<u64>, String> = HashMap::new();

        for (idx, old_page) in pages_to_clone.iter().enumerate() {
            let new_parent_id = if idx == 0 {
                root_parent_id
            } else {
                old_page.parent_id.and_then(|pid| id_map.get(&pid).map(|p| p.id))
            };
            let title = if idx == 0 {
                root_title.clone()
            } else {
                old_page.title.clone()
            };
            let slug = slugify(&title);
            let sort_order = if let Some(prev_rank) = last_rank_by_parent.get(&new_parent_id) {
                lexorank::after(prev_rank)
            } else if let Some(sid) = space_id {
                next_sibling_rank_in_space(org_id, sid, new_parent_id).await?
            } else {
                next_sibling_rank(org_id, old_page.scope, project_id, new_parent_id).await?
            };
            last_rank_by_parent.insert(new_parent_id, sort_order.clone());

            let placeholder_doc = tiptap::empty_doc();
            let placeholder_html = tiptap::to_clean_html("", &placeholder_doc, true, &HashMap::new());
            let cloned_published_at: Option<Timestamp> =
                (old_page.content_type == PageContentType::BlogPost).then(|| laravel::now().into());

            let new_page = create!(Page {
                organization_id: org_id,
                space_id,
                owned_by_id: actor.id,
                parent_id: new_parent_id,
                sort_order: &sort_order,
                title: &title,
                slug: &slug,
                icon_emoji: old_page.icon_emoji.as_deref(),
                logo_props: old_page.logo_props.clone(),
                cover_color: old_page.cover_color.as_deref(),
                access: old_page.access,
                is_global: old_page.is_global,
                scope: old_page.scope,
                content_type: old_page.content_type,
                published_at: cloned_published_at,
                view_props: old_page.view_props.clone(),
                properties: old_page.properties.clone(),
                content_json: placeholder_doc,
                content_html: &placeholder_html,
                content_stripped: Some(""),
                created_by_id: actor.id,
                updated_by_id: Some(actor.id),
            })
            .await?;

            if let Some(pid) = project_id {
                create!(ProjectPage {
                    organization_id: org_id,
                    project_id: pid,
                    page_id: new_page.id,
                })
                .await?;
            }

            let label_ids: Vec<u64> = PageLabelAssignment::query()
                .filter(PageLabelAssignment::page_id.eq(old_page.id))
                .pluck(PageLabelAssignment::page_label_id)
                .await?;
            for label_id in label_ids {
                create!(PageLabelAssignment {
                    organization_id: org_id,
                    page_id: new_page.id,
                    page_label_id: label_id,
                    created_at: laravel::now(),
                })
                .await?;
            }

            id_map.insert(old_page.id, new_page.clone());
            created_pairs.push((old_page.clone(), new_page));
        }

        let mut root_cloned: Option<Page> = None;
        for (idx, (old_page, mut new_page)) in created_pairs.into_iter().enumerate() {
            let assets = PageAsset::query()
                .filter(PageAsset::page_id.eq(old_page.id))
                .order_by(PageAsset::id.asc())
                .get()
                .await?;
            let mut asset_url_map: HashMap<String, String> = HashMap::new();
            let mut asset_id_map: HashMap<u64, (u64, String)> = HashMap::new();

            for asset in assets {
                let bytes = if asset.storage_disk == file_storage::imported::DISK {
                    file_storage::imported::page_bytes(&asset).await?
                } else {
                    let disk = file_storage::disk_for_stored(&asset.storage_disk).await?;
                    disk.get(&asset.storage_path).await?.to_vec()
                };
                match try_store_asset_bytes_inner(&new_page, actor.id, &asset.filename, &bytes, false).await? {
                    Ok(cloned_asset) => {
                        if let Ok(mut guard) = stored_tracker.lock() {
                            guard.push((cloned_asset.storage_disk.clone(), cloned_asset.storage_path.clone()));
                        }
                        if let Ok(mut guard) = asset_id_tracker.lock() {
                            guard.push(cloned_asset.id);
                        }
                        asset_url_map.insert(asset.url(), cloned_asset.url());
                        asset_id_map.insert(asset.id, (cloned_asset.id, cloned_asset.url()));
                    }
                    Err(rejection) => {
                        invalid!(file => rejection.message);
                    }
                }
            }

            let mut doc = old_page.content_json.clone();
            rewrite_duplicated_doc(&mut doc, &asset_url_map, &asset_id_map, &id_map, project_id);
            let clean_doc = tiptap::sanitize_doc_for_page(&doc);
            let content_html = tiptap::to_clean_html("", &clean_doc, true, &HashMap::new());
            let content_stripped = tiptap::extract_text(&clean_doc);

            update!(new_page {
                content_json: clean_doc.clone(),
                content_html: &content_html,
                content_stripped: Some(content_stripped.as_str()),
            })
            .await?;

            snapshot(&new_page, actor.id, PageVersionReason::Auto).await?;
            sync_page_logs(&new_page, &clean_doc, actor.id).await?;
            if idx == 0 {
                root_cloned = Some(new_page);
            }
        }

        root_cloned.or_abort(500)
    })
    .await;

    match tx_res {
        Ok(root) => {
            let ids = created_asset_ids.lock().map(|g| g.clone()).unwrap_or_default();
            for page_asset_id in ids {
                if let Err(err) = (crate::jobs::ExtractPageAssetTextJob { page_asset_id })
                    .dispatch()
                    .await
                {
                    tracing::warn!(page_asset_id, error = %err, "Failed to dispatch asset text extraction job");
                }
            }
            Ok(root)
        }
        Err(err) => {
            let to_delete = newly_stored_objects.lock().map(|g| g.clone()).unwrap_or_default();
            for (disk, path) in to_delete {
                let _ = file_storage::delete_stored(&disk, &path).await;
            }
            Err(err)
        }
    }
}

fn rewrite_duplicated_doc(
    node: &mut Value,
    asset_url_map: &HashMap<String, String>,
    asset_id_map: &HashMap<u64, (u64, String)>,
    page_id_map: &HashMap<u64, Page>,
    project_id: Option<u64>,
) {
    let Some(obj) = node.as_object_mut() else {
        return;
    };
    let node_type = obj.get("type").and_then(Value::as_str).unwrap_or("").to_owned();

    match node_type.as_str() {
        "image" => {
            if let Some(attrs) = obj.get_mut("attrs").and_then(Value::as_object_mut)
                && let Some(src) = attrs.get("src").and_then(Value::as_str)
                && let Some(new_url) = asset_url_map.get(src)
            {
                attrs.insert("src".to_owned(), Value::String(new_url.clone()));
            }
        }
        "mediaEmbed" => {
            if let Some(attrs) = obj.get_mut("attrs").and_then(Value::as_object_mut) {
                let by_id = attrs
                    .get("asset_id")
                    .and_then(Value::as_u64)
                    .and_then(|aid| asset_id_map.get(&aid))
                    .cloned();
                if let Some((new_aid, new_url)) = by_id {
                    attrs.insert("asset_id".to_owned(), json!(new_aid));
                    attrs.insert("src".to_owned(), Value::String(new_url));
                } else if let Some(src) = attrs.get("src").and_then(Value::as_str)
                    && let Some(new_url) = asset_url_map.get(src)
                {
                    attrs.insert("src".to_owned(), Value::String(new_url.clone()));
                }
            }
        }
        "pageEmbed" => {
            if let Some(attrs) = obj.get_mut("attrs").and_then(Value::as_object_mut)
                && let Some(old_pid) = attrs.get("page_id").and_then(Value::as_u64)
                && let Some(new_target) = page_id_map.get(&old_pid)
            {
                attrs.insert("page_id".to_owned(), json!(new_target.id));
                attrs.insert("title".to_owned(), Value::String(new_target.title.clone()));
            }
        }
        "excerptInclude" => {
            if let Some(attrs) = obj.get_mut("attrs").and_then(Value::as_object_mut)
                && let Some(old_pid) = attrs.get("page_id").and_then(Value::as_u64)
                && let Some(new_target) = page_id_map.get(&old_pid)
            {
                attrs.insert("page_id".to_owned(), json!(new_target.id));
            }
        }
        _ => {}
    }

    if let Some(marks) = obj.get_mut("marks").and_then(Value::as_array_mut) {
        for mark in marks {
            if mark.get("type").and_then(Value::as_str) == Some("link")
                && let Some(href) = mark.pointer("/attrs/href").and_then(Value::as_str).map(str::to_owned)
            {
                if let Some(new_url) = asset_url_map.get(&href) {
                    mark["attrs"]["href"] = Value::String(new_url.clone());
                } else if let Some(rewritten) = rewrite_internal_doc_href(&href, page_id_map, project_id) {
                    mark["attrs"]["href"] = Value::String(rewritten);
                }
            }
        }
    }

    if let Some(children) = obj.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            rewrite_duplicated_doc(child, asset_url_map, asset_id_map, page_id_map, project_id);
        }
    }
}

fn rewrite_internal_doc_href(href: &str, page_id_map: &HashMap<u64, Page>, project_id: Option<u64>) -> Option<String> {
    let trimmed = href.trim();
    let split_idx = trimmed.find(['?', '#']).unwrap_or(trimmed.len());
    let (path, suffix) = trimmed.split_at(split_idx);
    let segments: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let old_id = match segments.as_slice() {
        ["docs", id_str] => id_str.parse::<u64>().ok(),
        ["projects", _, "docs", id_str] => id_str.parse::<u64>().ok(),
        _ => None,
    }?;
    let new_target = page_id_map.get(&old_id)?;
    Some(format!("{}{}", new_target.url_for(project_id), suffix))
}

async fn load_and_dedup_bulk_pages(org_id: u64, page_ids: &[u64]) -> laravel::Result<Vec<Page>> {
    if page_ids.is_empty() || page_ids.len() > 200 {
        invalid!(page_ids => "Select between 1 and 200 pages.");
    }
    let mut seen = HashSet::new();
    let unique_ids: Vec<u64> = page_ids.iter().copied().filter(|id| seen.insert(*id)).collect();
    if unique_ids.is_empty() || unique_ids.len() > 200 {
        invalid!(page_ids => "Select between 1 and 200 pages.");
    }

    let found: HashMap<u64, Page> = Page::query()
        .filter(Page::id.is_in(&unique_ids) & Page::organization_id.eq(org_id) & Page::deleted_at.is_null())
        .get()
        .await?
        .into_iter()
        .map(|p| (p.id, p))
        .collect();
    if found.len() != unique_ids.len() {
        return Err(laravel::abort(404));
    }

    Ok(unique_ids
        .into_iter()
        .filter_map(|id| found.get(&id).cloned())
        .collect())
}

async fn maximal_root_pages(org_id: u64, pages: &[Page]) -> laravel::Result<Vec<Page>> {
    let selected: HashSet<u64> = pages.iter().map(|p| p.id).collect();
    #[derive(db::FromRow)]
    struct ParentRow {
        id: i64,
        parent_id: Option<i64>,
    }
    let oid = org_id as i64;
    let rows = db::query!("SELECT id, parent_id FROM pages WHERE organization_id = {oid} AND deleted_at IS NULL")
        .select_as::<ParentRow>()
        .await?;
    let parent_map: HashMap<u64, Option<u64>> = rows
        .into_iter()
        .map(|r| (r.id as u64, r.parent_id.map(|pid| pid as u64)))
        .collect();

    let mut roots = Vec::new();
    for page in pages {
        let mut has_selected_ancestor = false;
        let mut cursor = page.parent_id;
        let mut visited = HashSet::from([page.id]);
        for _ in 0..128 {
            let Some(pid) = cursor else {
                break;
            };
            if selected.contains(&pid) {
                has_selected_ancestor = true;
                break;
            }
            if !visited.insert(pid) {
                break;
            }
            cursor = parent_map.get(&pid).copied().flatten();
        }
        if !has_selected_ancestor {
            roots.push(page.clone());
        }
    }
    Ok(roots)
}

async fn broadcast_bulk_metadata(pages: &[Page], actor: &User, change: &str) {
    for page in pages {
        let _ = broadcast::event(PageMetadataUpdated {
            page_id: page.id,
            actor_id: actor.id,
            change: change.to_owned(),
            is_locked: page.is_locked,
            access: page.access.as_str().to_owned(),
            archived: page.is_archived(),
            view_props: page.view_props.clone(),
        })
        .to_others()
        .await;
    }
}

pub async fn bulk_archive(actor: &User, org_id: u64, page_ids: &[u64], archived: bool) -> laravel::Result<Vec<u64>> {
    let pages = load_and_dedup_bulk_pages(org_id, page_ids).await?;
    for page in &pages {
        actor.authorize(PagePolicy::archive, page).await?;
    }

    let roots = maximal_root_pages(org_id, &pages).await?;
    let mut all_ids_i64 = Vec::new();
    let mut seen = HashSet::new();
    for root in &roots {
        for id in subtree_ids(root.id).await? {
            if seen.insert(id) {
                all_ids_i64.push(id);
            }
        }
    }

    let now: Timestamp = laravel::now().into();
    let archived_at = archived.then_some(now);
    db::transaction(async |_| {
        db::query!("UPDATE pages SET archived_at = {archived_at}, updated_at = {now} WHERE id IN ({...all_ids_i64})")
            .update()
            .await?;
        Ok(())
    })
    .await?;

    let updated_roots = Page::query()
        .filter(Page::id.is_in(roots.iter().map(|r| r.id).collect::<Vec<_>>()))
        .get()
        .await?;
    broadcast_bulk_metadata(&updated_roots, actor, if archived { "archived" } else { "restored" }).await;

    Ok(all_ids_i64.into_iter().map(|id| id as u64).collect())
}

pub async fn bulk_delete(actor: &User, org_id: u64, page_ids: &[u64]) -> laravel::Result<Vec<u64>> {
    let pages = load_and_dedup_bulk_pages(org_id, page_ids).await?;
    for page in &pages {
        actor.authorize(PagePolicy::delete, page).await?;
    }

    let roots = maximal_root_pages(org_id, &pages).await?;
    let mut all_ids_i64 = Vec::new();
    let mut seen = HashSet::new();
    for root in &roots {
        for id in subtree_ids(root.id).await? {
            if seen.insert(id) {
                all_ids_i64.push(id);
            }
        }
    }

    let now: Timestamp = laravel::now().into();
    let actor_i64 = actor.id as i64;
    db::transaction(async |_| {
        db::query!(
            "UPDATE pages
             SET deleted_at = {now}, deleted_by = {actor_i64}::bigint, updated_at = {now}
             WHERE id IN ({...all_ids_i64})"
        )
        .update()
        .await?;
        db::query!("DELETE FROM page_favorites WHERE page_id IN ({...all_ids_i64})")
            .delete()
            .await?;
        Ok(())
    })
    .await?;

    let updated_roots = Page::query()
        .filter(Page::id.is_in(roots.iter().map(|r| r.id).collect::<Vec<_>>()))
        .get()
        .await?;
    broadcast_bulk_metadata(&updated_roots, actor, "deleted").await;

    Ok(all_ids_i64.into_iter().map(|id| id as u64).collect())
}

pub async fn bulk_move(
    actor: &User,
    org_id: u64,
    page_ids: &[u64],
    scope: Option<&str>,
    project_id: Option<u64>,
    parent_id: Option<u64>,
) -> laravel::Result<Vec<u64>> {
    bulk_move_to_space(actor, org_id, page_ids, None, scope, project_id, parent_id).await
}

pub async fn bulk_move_to_space(
    actor: &User,
    org_id: u64,
    page_ids: &[u64],
    target_space_id: Option<u64>,
    scope: Option<&str>,
    project_id: Option<u64>,
    parent_id: Option<u64>,
) -> laravel::Result<Vec<u64>> {
    let pages = load_and_dedup_bulk_pages(org_id, page_ids).await?;
    for page in &pages {
        actor.authorize(PagePolicy::move_page, page).await?;
        if page.content_type == PageContentType::BlogPost && parent_id.is_some() {
            invalid!(parent_id => "Blog posts cannot be nested under a parent page.");
        }
    }

    let explicit_target_space: Option<PageSpace> = if let Some(sid) = target_space_id {
        let space = PageSpace::find(sid).await?.or_abort(404)?;
        if space.organization_id != org_id || space.is_archived() {
            return Err(laravel::abort(404));
        }
        Some(space)
    } else {
        None
    };

    let (target_scope, target_project, target_space): (Option<PageScope>, Option<Project>, Option<PageSpace>) =
        if let Some(space) = explicit_target_space {
            match space.project_id {
                Some(pid) => {
                    let project = Project::find(pid).await?.or_abort(404)?;
                    (Some(PageScope::Project), Some(project), Some(space))
                }
                None => (Some(PageScope::Workspace), None, Some(space)),
            }
        } else {
            match (scope, project_id) {
                (Some("workspace"), _) => {
                    let space = docs_spaces::ensure_default_workspace_space(org_id, actor.id).await?;
                    (Some(PageScope::Workspace), None, Some(space))
                }
                (Some("project") | None, Some(pid)) => {
                    let project = Project::find(pid).await?.or_abort(404)?;
                    if project.organization_id != org_id {
                        return Err(laravel::abort(404));
                    }
                    let space = docs_spaces::ensure_project_space(&project, actor.id).await?;
                    (Some(PageScope::Project), Some(project), Some(space))
                }
                (Some("project"), None) => invalid!(project_id => "Choose a target project."),
                (Some(_), _) => invalid!(scope => "Scope must be project or workspace."),
                (None, None) => {
                    if let Some(tp_id) = parent_id {
                        let Some(parent) = Page::find(tp_id).await? else {
                            invalid!(parent_id => "The selected parent page does not exist.");
                        };
                        if parent.organization_id != org_id
                            || parent.is_deleted()
                            || parent.content_type != PageContentType::Page
                            || PagePolicy::view(actor, &parent).await? != Access::allow()
                        {
                            invalid!(parent_id => "The selected parent page does not exist.");
                        }
                        let parent_project = parent.project().await?;
                        let parent_space = parent.resolve_space().await?;
                        (Some(parent.scope), parent_project, parent_space)
                    } else {
                        (None, None, None)
                    }
                }
            }
        };

    let target_project_id = target_project.as_ref().map(|p| p.id);
    if let Some(ref space) = target_space {
        actor.authorize(PagePolicy::create_in_space, space).await?;
    } else if let Some(ref project) = target_project {
        actor.authorize(PagePolicy::create_in_project, project).await?;
    } else if target_scope == Some(PageScope::Workspace) {
        let org = Organization::find_or_fail(org_id).await?;
        actor.authorize(PagePolicy::create_in_org, &org).await?;
    }

    if let Some(tp_id) = parent_id {
        let Some(parent) = Page::find(tp_id).await? else {
            invalid!(parent_id => "The selected parent page does not exist.");
        };
        if parent.organization_id != org_id
            || parent.is_deleted()
            || parent.content_type != PageContentType::Page
            || PagePolicy::view(actor, &parent).await? != Access::allow()
        {
            invalid!(parent_id => "The selected parent page does not exist.");
        }
        if let Some(ref ts) = target_space
            && parent.resolve_space().await?.map(|s| s.id) != Some(ts.id)
        {
            invalid!(parent_id => "The parent page must live in the same space.");
        }
        if let Some(ts) = target_scope
            && (parent.scope != ts || parent.project_id().await? != target_project_id)
        {
            invalid!(parent_id => "The parent page must live in the same project or workspace.");
        }
        for page in &pages {
            if tp_id == page.id || descendant_ids(page.id).await?.contains(&tp_id) {
                invalid!(parent_id => "A page cannot be moved inside itself or one of its sub-pages.");
            }
        }
    }

    let roots = maximal_root_pages(org_id, &pages).await?;
    let mut root_plans: Vec<(Page, Option<u64>, Option<u64>, PageScope, Option<u64>, Vec<i64>)> =
        Vec::with_capacity(roots.len());
    for root in &roots {
        let current_pid = root.project_id().await?;
        let current_sid = match root.space_id {
            Some(sid) => Some(sid),
            None => root.resolve_space().await?.map(|s| s.id),
        };
        let dest_scope = target_scope.unwrap_or(root.scope);
        let dest_pid = if target_scope.is_some() {
            target_project_id
        } else {
            current_pid
        };
        let dest_sid = target_space.as_ref().map(|s| s.id).or(current_sid);
        let changes_space = root.scope != dest_scope || current_pid != dest_pid || current_sid != dest_sid;
        let ids = if changes_space {
            subtree_ids(root.id).await?
        } else {
            vec![root.id as i64]
        };
        root_plans.push((root.clone(), current_pid, dest_sid, dest_scope, dest_pid, ids));
    }

    let now: Timestamp = laravel::now().into();
    let parent_i64 = parent_id.map(|id| id as i64);
    let org_id_i64 = org_id as i64;
    let actor_i64 = actor.id as i64;

    db::transaction(async |_| {
        let mut last_rank_by_space: HashMap<(Option<u64>, PageScope, Option<u64>), String> = HashMap::new();
        for (root, src_pid, dest_sid, dest_scope, dest_pid, ids) in &root_plans {
            let key = (*dest_sid, *dest_scope, *dest_pid);
            let rank = if let Some(prev_rank) = last_rank_by_space.get(&key) {
                lexorank::after(prev_rank)
            } else if let Some(sid) = *dest_sid {
                next_sibling_rank_in_space(org_id, sid, parent_id).await?
            } else {
                next_sibling_rank(org_id, *dest_scope, *dest_pid, parent_id).await?
            };
            last_rank_by_space.insert(key, rank.clone());

            let root_id_i64 = root.id as i64;
            db::query!(
                "UPDATE pages SET parent_id = {parent_i64}::bigint, sort_order = {rank}, updated_at = {now} WHERE id = {root_id_i64}"
            )
            .update()
            .await?;

            if root.space_id != *dest_sid || root.scope != *dest_scope || *src_pid != *dest_pid {
                let scope_str = dest_scope.as_str();
                let is_global = *dest_scope == PageScope::Workspace;
                let dest_sid_i64 = dest_sid.map(|id| id as i64);
                db::query!(
                    "UPDATE pages
                     SET space_id = {dest_sid_i64}::bigint, scope = {scope_str}, is_global = {is_global}
                     WHERE id IN ({...ids})"
                )
                .update()
                .await?;
                db::query!("DELETE FROM project_pages WHERE page_id IN ({...ids})")
                    .delete()
                    .await?;
                if let Some(pid) = *dest_pid {
                    for id in ids {
                        create!(ProjectPage {
                            organization_id: org_id,
                            project_id: pid,
                            page_id: *id as u64,
                        })
                        .await?;
                    }
                }
                let src_proj_i64 = src_pid.map(|id| id as i64);
                let dst_proj_i64 = dest_pid.map(|id| id as i64);
                for id in ids {
                    let page_id_i64 = *id;
                    db::query!(
                        "INSERT INTO page_redirects
                         (organization_id, source_page_id, source_project_id, target_page_id, target_project_id, created_by_id, created_at)
                         VALUES ({org_id_i64}, {page_id_i64}, {src_proj_i64}::bigint, {page_id_i64}, {dst_proj_i64}::bigint, {actor_i64}::bigint, {now})"
                    )
                    .insert()
                    .await?;
                }
            }
        }
        Ok(())
    })
    .await?;

    let root_ids: Vec<u64> = roots.iter().map(|r| r.id).collect();
    let updated_roots = Page::query().filter(Page::id.is_in(&root_ids)).get().await?;
    broadcast_bulk_metadata(&updated_roots, actor, "moved").await;

    Ok(root_ids)
}

pub struct MoveTarget {
    pub scope: PageScope,
    pub project_id: Option<u64>,
    pub parent_id: Option<u64>,
    pub before_page_id: Option<u64>,
    pub after_page_id: Option<u64>,
}

pub struct MoveSpaceTarget {
    pub space_id: u64,
    pub scope: PageScope,
    pub project_id: Option<u64>,
    pub parent_id: Option<u64>,
    pub before_page_id: Option<u64>,
    pub after_page_id: Option<u64>,
}

/// Moves a page (and its whole subtree) under a new parent or into another project / the workspace, re-ranking among siblings.
pub async fn move_page(page: &Page, target: MoveTarget) -> laravel::Result<Page> {
    move_page_with_actor(page, target, None).await
}

pub async fn move_page_with_actor(page: &Page, target: MoveTarget, actor_id: Option<u64>) -> laravel::Result<Page> {
    let fallback_actor = actor_id.unwrap_or(page.owned_by_id);
    let space_id = if let Some(pid) = target.project_id {
        let project = Project::find_or_fail(pid).await?;
        docs_spaces::ensure_project_space(&project, fallback_actor).await?.id
    } else if let Some(parent_id) = target.parent_id
        && let Some(parent) = Page::find(parent_id).await?
        && let Some(sid) = parent.space_id
    {
        sid
    } else if page.scope == PageScope::Workspace
        && let Some(sid) = page.space_id
    {
        sid
    } else {
        docs_spaces::ensure_default_workspace_space(page.organization_id, fallback_actor)
            .await?
            .id
    };

    move_page_to_space(
        page,
        MoveSpaceTarget {
            space_id,
            scope: target.scope,
            project_id: target.project_id,
            parent_id: target.parent_id,
            before_page_id: target.before_page_id,
            after_page_id: target.after_page_id,
        },
        actor_id,
    )
    .await
}

pub async fn move_page_to_space(page: &Page, target: MoveSpaceTarget, actor_id: Option<u64>) -> laravel::Result<Page> {
    if page.content_type == PageContentType::BlogPost && target.parent_id.is_some() {
        invalid!(parent_id => "Blog posts cannot be nested under a parent page.");
    }
    if let Some(parent_id) = target.parent_id {
        ensure_valid_parent_in_space(page.organization_id, parent_id, target.space_id, Some(page)).await?;
    }
    let siblings =
        sibling_ranks_in_space(page.organization_id, target.space_id, target.parent_id, Some(page.id)).await?;
    let rank = rank_between_siblings(&siblings, target.before_page_id, target.after_page_id).await?;

    let current_project_id = page.project_id().await?;
    let changes_space =
        page.space_id != Some(target.space_id) || page.scope != target.scope || current_project_id != target.project_id;
    let ids = if changes_space {
        subtree_ids(page.id).await?
    } else {
        vec![page.id as i64]
    };
    let pid = page.id as i64;
    let parent = target.parent_id.map(|id| id as i64);
    let now: Timestamp = laravel::now().into();
    let organization_id = page.organization_id;
    let org_id_i64 = organization_id as i64;
    let src_proj_i64 = current_project_id.map(|id| id as i64);
    let dst_proj_i64 = target.project_id.map(|id| id as i64);
    let actor_i64 = actor_id.map(|id| id as i64);
    let target_space_i64 = target.space_id as i64;

    db::transaction(async |_| {
        db::query!(
            "UPDATE pages SET parent_id = {parent}::bigint, sort_order = {rank}, updated_at = {now} WHERE id = {pid}"
        )
        .update()
        .await?;
        if changes_space {
            let scope_str = target.scope.as_str();
            let is_global = target.scope == PageScope::Workspace;
            db::query!(
                "UPDATE pages
                 SET space_id = {target_space_i64}, scope = {scope_str}, is_global = {is_global}
                 WHERE id IN ({...ids})"
            )
            .update()
            .await?;
            db::query!("DELETE FROM project_pages WHERE page_id IN ({...ids})")
                .delete()
                .await?;
            if let Some(project_id) = target.project_id {
                for id in &ids {
                    create!(ProjectPage {
                        organization_id,
                        project_id,
                        page_id: *id as u64,
                    })
                    .await?;
                }
            }
            for id in &ids {
                let page_id_i64 = *id;
                db::query!(
                    "INSERT INTO page_redirects
                     (organization_id, source_page_id, source_project_id, target_page_id, target_project_id, created_by_id, created_at)
                     VALUES ({org_id_i64}, {page_id_i64}, {src_proj_i64}::bigint, {page_id_i64}, {dst_proj_i64}::bigint, {actor_i64}::bigint, {now})"
                )
                .insert()
                .await?;
            }
        }
        Ok(())
    })
    .await?;

    Page::find_or_fail(page.id).await
}

/// Replaces `source` with a redirect stub pointing to `target`, enforcing cycle protection up to `MAX_REDIRECT_HOPS`.
pub async fn redirect_page(source: &Page, target: &Page, actor_id: u64) -> laravel::Result<Page> {
    if source.organization_id != target.organization_id {
        return Err(laravel::abort(404));
    }
    if source.id == target.id {
        invalid!(target_page_id => "Redirect would create a cycle.");
    }

    const MAX_REDIRECT_CYCLE_SCAN_HOPS: usize = 1_024;
    let mut seen = HashSet::new();
    seen.insert(source.id);
    let mut cursor = Some(target.id);
    for _ in 0..MAX_REDIRECT_CYCLE_SCAN_HOPS {
        let Some(curr_id) = cursor else {
            break;
        };
        if !seen.insert(curr_id) {
            invalid!(target_page_id => "Redirect would create a cycle.");
        }
        let next_page = Page::find(curr_id).await?;
        cursor = match next_page.and_then(|p| p.moved_to_page_id) {
            Some(next_id) => Some(next_id),
            None => {
                let oid = source.organization_id as i64;
                let sid = curr_id as i64;
                #[derive(db::FromRow)]
                struct RedirectTargetRow {
                    target_page_id: i64,
                }
                db::query!(
                    "SELECT target_page_id
                     FROM page_redirects
                     WHERE organization_id = {oid} AND source_page_id = {sid} AND target_page_id <> {sid}
                     ORDER BY created_at DESC, id DESC
                     LIMIT 1"
                )
                .select_one_as::<RedirectTargetRow>()
                .await?
                .map(|r| r.target_page_id as u64)
            }
        };
    }
    if cursor.is_some() {
        invalid!(target_page_id => "Redirect chain is too deep or contains a cycle.");
    }

    let source_project_id = source.project_id().await?.map(|id| id as i64);
    let target_project_id = target.project_id().await?.map(|id| id as i64);
    let org_id_i64 = source.organization_id as i64;
    let source_id_i64 = source.id as i64;
    let target_id_i64 = target.id as i64;
    let actor_i64 = actor_id as i64;
    let now: Timestamp = laravel::now().into();

    db::transaction(async |_| {
        db::query!(
            "UPDATE pages
             SET moved_to_page_id = {target_id_i64}, moved_to_project_id = {target_project_id}::bigint, updated_at = {now}
             WHERE id = {source_id_i64}"
        )
        .update()
        .await?;
        db::query!(
            "INSERT INTO page_redirects
             (organization_id, source_page_id, source_project_id, target_page_id, target_project_id, created_by_id, created_at)
             VALUES ({org_id_i64}, {source_id_i64}, {source_project_id}::bigint, {target_id_i64}, {target_project_id}::bigint, {actor_i64}, {now})"
        )
        .insert()
        .await?;
        Ok(())
    })
    .await?;

    Page::find_or_fail(source.id).await
}

async fn rank_between_siblings(
    siblings: &[(u64, String)],
    before_page_id: Option<u64>,
    after_page_id: Option<u64>,
) -> laravel::Result<String> {
    let position = match (after_page_id, before_page_id) {
        (Some(after), _) => siblings.iter().position(|(id, _)| *id == after).map(|i| i + 1),
        (None, Some(before)) => siblings.iter().position(|(id, _)| *id == before),
        (None, None) => None,
    }
    .unwrap_or(siblings.len());

    let prev = position
        .checked_sub(1)
        .and_then(|i| siblings.get(i))
        .map(|(_, r)| r.as_str());
    let next = siblings.get(position).map(|(_, r)| r.as_str());
    if let Ok(rank) = lexorank::try_between(prev, next)
        && !lexorank::needs_rebalance(&rank)
    {
        return Ok(rank);
    }

    let ranks = lexorank::rebalance(siblings.len() + 1);
    for (i, (id, _)) in siblings.iter().enumerate() {
        let slot = if i < position { i } else { i + 1 };
        let sibling_id = *id as i64;
        let rank = &ranks[slot];
        db::query!("UPDATE pages SET sort_order = {rank} WHERE id = {sibling_id}")
            .update()
            .await?;
    }
    Ok(ranks[position].clone())
}

pub async fn notify_mentions(page: &Page, actor: &User, user_ids: &[u64], excerpt: &str) -> laravel::Result<()> {
    docs_notifications::dispatch_page_mentions(page, actor, user_ids, excerpt).await?;
    Ok(())
}

pub async fn try_store_asset_bytes(
    page: &Page,
    uploader_id: u64,
    filename: &str,
    bytes: &[u8],
) -> laravel::Result<Result<PageAsset, UploadRejection>> {
    try_store_asset_bytes_inner(page, uploader_id, filename, bytes, true).await
}

async fn try_store_asset_bytes_inner(
    page: &Page,
    uploader_id: u64,
    filename: &str,
    bytes: &[u8],
    dispatch_extraction: bool,
) -> laravel::Result<Result<PageAsset, UploadRejection>> {
    let dir = format!("pages/{}", page.id);
    let outcome = db::transaction(async |_| {
        crate::actions::sync::snapshot::fence::page_file(page).await?;
        let stored = match file_storage::store_validated_bytes(
            page.organization_id,
            &dir,
            None,
            filename,
            bytes,
            UploadPolicy::PageAsset,
        )
        .await?
        {
            Ok(stored) => stored,
            Err(rejection) => return Ok(Err(rejection)),
        };

        let asset = create!(PageAsset {
            organization_id: page.organization_id,
            page_id: page.id,
            uploader_id,
            filename,
            storage_disk: &stored.storage_disk,
            storage_path: &stored.storage_path,
            mime_type: &stored.mime_type,
            size_bytes: stored.size_bytes,
            kind: PageAssetKind::from_mime(&stored.mime_type),
            created_at: laravel::now(),
        })
        .await?;

        Ok(Ok(asset))
    })
    .await?;

    if dispatch_extraction
        && let Ok(ref asset) = outcome
        && let Err(err) = (crate::jobs::ExtractPageAssetTextJob {
            page_asset_id: asset.id,
        })
        .dispatch()
        .await
    {
        tracing::warn!(page_asset_id = asset.id, error = %err, "Failed to dispatch asset text extraction job");
    }

    Ok(outcome)
}

pub async fn store_asset_bytes(
    page: &Page,
    uploader_id: u64,
    filename: &str,
    _mime_type: &str,
    bytes: &[u8],
) -> laravel::Result<PageAsset> {
    match try_store_asset_bytes(page, uploader_id, filename, bytes).await? {
        Ok(asset) => Ok(asset),
        Err(rejection) => invalid!(file => rejection.message),
    }
}

/// Promotes a Confluence import draft into a project doc, copying its imported images into page assets.
pub async fn promote_confluence_draft(
    actor: &User,
    project: &Project,
    draft: &ImportedDocDraft,
    force_new: bool,
) -> laravel::Result<(Page, bool)> {
    if !force_new
        && let Some(existing) = Page::first_where(
            Page::organization_id.eq(project.organization_id)
                & Page::external_source.eq("confluence")
                & Page::external_id.eq(&draft.external_page_id)
                & Page::deleted_at.is_null(),
        )
        .await?
    {
        return Ok((existing, false));
    }

    let page = create_page(
        actor,
        NewPage {
            organization_id: project.organization_id,
            project: Some(project),
            parent_id: None,
            title: draft.title.clone(),
            icon_emoji: None,
            cover_color: None,
            access: PageAccess::Public,
            content_json: Some(draft.content_json.clone()),
            external: Some(("confluence", draft.external_page_id.clone())),
        },
    )
    .await?;

    let batch_disk = ConfluenceImportBatch::find(draft.batch_id)
        .await?
        .map(|b| b.storage_disk)
        .filter(|d| !d.trim().is_empty())
        .unwrap_or_else(|| "local".to_owned());

    let mut doc = page.content_json.clone();
    let prefix = format!("/projects/{}/confluence/imports/", draft.project_id);
    let mut rewrote = false;
    migrate_import_images(
        &mut doc,
        &prefix,
        draft.project_id,
        &batch_disk,
        &page,
        actor.id,
        &mut rewrote,
    )
    .await?;
    if !rewrote {
        return Ok((page, true));
    }

    let doc = tiptap::sanitize_doc_for_page(&doc);
    let html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
    let stripped = tiptap::extract_text(&doc);
    let pid = page.id as i64;
    let mut page = page;
    update!(page {
        content_json: doc.clone(),
        content_html: &html,
        content_stripped: Some(stripped.as_str()),
    })
    .await?;
    db::query!("UPDATE page_versions SET content_json = {doc}, content_html = {html} WHERE page_id = {pid}")
        .update()
        .await?;
    sync_page_logs(&page, &doc, actor.id).await?;
    Ok((page, true))
}

async fn migrate_import_images(
    node: &mut Value,
    prefix: &str,
    source_project_id: u64,
    batch_disk: &str,
    page: &Page,
    actor_id: u64,
    rewrote: &mut bool,
) -> laravel::Result<()> {
    if node.get("type").and_then(Value::as_str) == Some("image")
        && let Some(src) = node.pointer("/attrs/src").and_then(Value::as_str).map(str::to_owned)
        && let Some(rest) = src.strip_prefix(prefix)
    {
        let parts: Vec<&str> = rest.split('/').collect();
        if let [batch_id, "assets", filename] = parts.as_slice()
            && batch_id.chars().all(|c| c.is_ascii_digit())
            && !filename.contains("..")
        {
            let source = format!("confluence-imports/{source_project_id}/{batch_id}/{filename}");
            let disk = file_storage::disk_for_stored(batch_disk).await?;
            if disk.exists(&source).await? {
                let bytes = disk.get(&source).await?;
                match try_store_asset_bytes(page, actor_id, filename, &bytes).await? {
                    Ok(asset) => {
                        node["attrs"]["src"] = json!(asset.url());
                        *rewrote = true;
                    }
                    Err(rejection) => {
                        tracing::warn!(
                            page_id = page.id,
                            filename,
                            reason = %rejection.message,
                            "Skipped rejected Confluence import asset"
                        );
                        node["attrs"]["src"] = json!("");
                        *rewrote = true;
                    }
                }
            }
        }
    }

    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            Box::pin(migrate_import_images(
                child,
                prefix,
                source_project_id,
                batch_disk,
                page,
                actor_id,
                rewrote,
            ))
            .await?;
        }
    }
    Ok(())
}

pub async fn promote_confluence_batch(
    actor: &User,
    project: &Project,
    drafts: &[ImportedDocDraft],
) -> laravel::Result<Vec<Page>> {
    let mut by_external: HashMap<String, Page> = HashMap::new();
    for draft in drafts {
        let (page, _) = promote_confluence_draft(actor, project, draft, false).await?;
        by_external.insert(draft.external_page_id.clone(), page);
    }

    let parent_ids: Vec<String> = drafts
        .iter()
        .filter_map(|d| d.parent_external_id.clone())
        .filter(|id| !by_external.contains_key(id))
        .collect();
    if !parent_ids.is_empty() {
        for page in Page::query()
            .filter(
                Page::organization_id.eq(project.organization_id)
                    & Page::external_source.eq("confluence")
                    & Page::external_id.is_in(&parent_ids)
                    & Page::deleted_at.is_null(),
            )
            .get()
            .await?
        {
            if let Some(external_id) = page.external_id.clone() {
                by_external.entry(external_id).or_insert(page);
            }
        }
    }

    for draft in drafts {
        let Some(parent_external) = &draft.parent_external_id else {
            continue;
        };
        let (Some(child), Some(parent)) = (
            by_external.get(&draft.external_page_id),
            by_external.get(parent_external),
        ) else {
            continue;
        };
        if child.id == parent.id
            || child.parent_id == Some(parent.id)
            || parent.project_id().await? != Some(project.id)
            || descendant_ids(child.id).await?.contains(&parent.id)
        {
            continue;
        }
        let child_id = child.id as i64;
        let parent_id = parent.id as i64;
        db::query!("UPDATE pages SET parent_id = {parent_id} WHERE id = {child_id}")
            .update()
            .await?;
    }

    let mut pages_by_title: HashMap<String, String> = HashMap::new();
    for page in by_external.values() {
        pages_by_title
            .entry(page.title.trim().to_ascii_lowercase())
            .or_insert_with(|| page.url_for(Some(project.id)));
    }

    let ids: Vec<u64> = drafts
        .iter()
        .filter_map(|d| by_external.get(&d.external_page_id).map(|p| p.id))
        .collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut promoted = Page::query().filter(Page::id.is_in(&ids)).get().await?;
    for page in &mut promoted {
        let mut doc = page.content_json.clone();
        let mut rewrote = false;
        rewrite_confluence_page_links(&mut doc, &pages_by_title, &mut rewrote);
        if rewrote {
            let clean_doc = tiptap::sanitize_doc_for_page(&doc);
            let html = tiptap::to_clean_html("", &clean_doc, true, &HashMap::new());
            let stripped = tiptap::extract_text(&clean_doc);
            let pid = page.id as i64;
            update!(page {
                content_json: clean_doc.clone(),
                content_html: &html,
                content_stripped: Some(stripped.as_str()),
            })
            .await?;
            db::query!(
                "UPDATE page_versions SET content_json = {clean_doc}, content_html = {html} WHERE page_id = {pid}"
            )
            .update()
            .await?;
            sync_page_logs(page, &clean_doc, actor.id).await?;
        } else {
            sync_page_logs(page, &doc, actor.id).await?;
        }
    }

    Ok(promoted)
}

fn rewrite_confluence_page_links(node: &mut Value, by_title: &HashMap<String, String>, rewrote: &mut bool) {
    if let Some(marks) = node.get_mut("marks").and_then(Value::as_array_mut) {
        for mark in marks {
            if mark.get("type").and_then(Value::as_str) == Some("link")
                && let Some(href) = mark.pointer("/attrs/href").and_then(Value::as_str).map(str::to_owned)
                && let Some(title) = extract_confluence_display_title(&href)
                && let Some(target_url) = by_title.get(&title.to_ascii_lowercase())
            {
                mark["attrs"]["href"] = json!(target_url);
                *rewrote = true;
            }
        }
    }

    if let Some(children) = node.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            rewrite_confluence_page_links(child, by_title, rewrote);
        }
    }
}

fn extract_confluence_display_title(href: &str) -> Option<String> {
    let trimmed = href.trim();
    let path = if let Some(idx) = trimmed.find("://") {
        let rest = &trimmed[idx + 3..];
        &rest[rest.find('/')?..]
    } else {
        trimmed
    };
    let path_only = path.split(['?', '#']).next()?;
    let parts: Vec<&str> = path_only.trim_start_matches('/').split('/').collect();
    if let ["display", _space, raw_title] = parts.as_slice() {
        let decoded: String = url::form_urlencoded::parse(raw_title.as_bytes())
            .map(|(k, v)| {
                if v.is_empty() {
                    k.into_owned()
                } else {
                    format!("{k}={v}")
                }
            })
            .collect::<Vec<_>>()
            .join("&");
        let title = if decoded.is_empty() {
            raw_title.replace('+', " ")
        } else {
            decoded
        };
        let clean = title.trim().to_owned();
        if !clean.is_empty() {
            return Some(clean);
        }
    }
    None
}

pub async fn ensure_system_templates() -> laravel::Result<()> {
    for (slug, name, category, icon, description, content) in system_templates() {
        let exists = PageTemplate::query()
            .filter(PageTemplate::organization_id.is_null() & PageTemplate::slug.eq(slug))
            .exists()
            .await?;
        if exists {
            continue;
        }
        create!(PageTemplate {
            organization_id: None::<u64>,
            slug,
            name,
            description: Some(description),
            category,
            icon_emoji: Some(icon),
            content_json: content,
            is_system: true,
        })
        .await?;
    }
    Ok(())
}

fn heading(level: u8, text: &str) -> Value {
    json!({ "type": "heading", "attrs": { "level": level }, "content": [{ "type": "text", "text": text }] })
}

fn paragraph(text: &str) -> Value {
    if text.is_empty() {
        return json!({ "type": "paragraph" });
    }
    json!({ "type": "paragraph", "content": [{ "type": "text", "text": text }] })
}

fn bullets(items: &[&str]) -> Value {
    json!({
        "type": "bulletList",
        "content": items.iter().map(|item| json!({ "type": "listItem", "content": [paragraph(item)] })).collect::<Vec<_>>(),
    })
}

fn tasks(items: &[&str]) -> Value {
    json!({
        "type": "taskList",
        "content": items
            .iter()
            .map(|item| json!({ "type": "taskItem", "attrs": { "checked": false }, "content": [paragraph(item)] }))
            .collect::<Vec<_>>(),
    })
}

fn callout(tone: &str, icon: &str, text: &str) -> Value {
    json!({ "type": "callout", "attrs": { "tone": tone, "icon": icon }, "content": [paragraph(text)] })
}

fn doc(content: Vec<Value>) -> Value {
    json!({ "type": "doc", "content": content })
}

type SystemTemplate = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Value,
);

fn system_templates() -> Vec<SystemTemplate> {
    vec![
        (
            "prd",
            "Product Requirements Document",
            "product",
            "📋",
            "Problem statement, goals, user stories and acceptance criteria.",
            doc(vec![
                callout("info", "💡", "Summarize the opportunity in one or two sentences."),
                heading(2, "Problem Statement"),
                paragraph("What problem are we solving, and for whom?"),
                heading(2, "Goals"),
                bullets(&["Goal 1", "Goal 2"]),
                heading(2, "Non-Goals"),
                bullets(&["Out of scope item"]),
                heading(2, "User Stories"),
                bullets(&["As a user, I want … so that …"]),
                heading(2, "Acceptance Criteria"),
                tasks(&["Criterion 1", "Criterion 2"]),
                heading(2, "Linked Epics & Issues"),
                paragraph("Type # to embed a live issue card."),
            ]),
        ),
        (
            "technical-rfc",
            "Technical RFC",
            "engineering",
            "🧩",
            "Context, proposed architecture, alternatives and rollout plan.",
            doc(vec![
                heading(2, "Context"),
                paragraph("Describe the current state and why a change is needed."),
                heading(2, "Proposed Architecture"),
                paragraph("Explain the design, data flow and key components."),
                heading(2, "Alternatives Considered"),
                bullets(&["Alternative A", "Alternative B"]),
                heading(2, "Security & Scaling"),
                paragraph("Threats, permissions, performance and capacity considerations."),
                heading(2, "Rollout Plan"),
                tasks(&["Phase 1", "Phase 2"]),
            ]),
        ),
        (
            "adr",
            "Architecture Decision Record",
            "engineering",
            "🏛️",
            "Status, context, decision and consequences.",
            doc(vec![
                heading(2, "Status"),
                paragraph("Proposed"),
                heading(2, "Context"),
                paragraph("What forces are at play?"),
                heading(2, "Decision"),
                paragraph("What did we decide?"),
                heading(2, "Consequences"),
                bullets(&["Positive consequence", "Trade-off"]),
            ]),
        ),
        (
            "sprint-retrospective",
            "Sprint Retrospective",
            "agile",
            "🔁",
            "What went well, what needs improvement and action items.",
            doc(vec![
                heading(2, "What Went Well"),
                bullets(&[""]),
                heading(2, "What Needs Improvement"),
                bullets(&[""]),
                heading(2, "Action Items"),
                tasks(&["Action item"]),
            ]),
        ),
        (
            "release-notes",
            "Release Notes",
            "agile",
            "🚀",
            "Summary, new features, bug fixes and upgrade notes.",
            doc(vec![
                heading(2, "Summary"),
                paragraph("Highlights of this release."),
                heading(2, "New Features"),
                bullets(&["Feature"]),
                heading(2, "Bug Fixes"),
                bullets(&["Fix"]),
                heading(2, "Breaking Changes"),
                callout("warning", "⚠️", "List anything that requires action from users."),
                heading(2, "Upgrade Notes"),
                paragraph("Steps required to upgrade."),
            ]),
        ),
        (
            "meeting-notes",
            "Meeting Notes",
            "team",
            "🗓️",
            "Attendees, agenda, discussion notes and action items.",
            doc(vec![
                heading(2, "Attendees"),
                paragraph("Type @ to mention teammates."),
                heading(2, "Agenda"),
                bullets(&["Topic"]),
                heading(2, "Discussion Notes"),
                paragraph(""),
                heading(2, "Action Items"),
                tasks(&["Owner – task"]),
            ]),
        ),
        (
            "incident-postmortem",
            "Incident Postmortem",
            "operations",
            "🚨",
            "Incident summary, impact timeline, root cause and remediation.",
            doc(vec![
                callout("danger", "🚨", "Blameless postmortem – focus on systems, not people."),
                heading(2, "Incident Summary"),
                paragraph("What happened?"),
                heading(2, "Impact & Timeline"),
                bullets(&["HH:MM – Detected", "HH:MM – Mitigated", "HH:MM – Resolved"]),
                heading(2, "Root Cause (5 Whys)"),
                json!({
                    "type": "orderedList",
                    "content": vec![json!({ "type": "listItem", "content": [paragraph("Why?")] }); 5],
                }),
                heading(2, "Remediation Tasks"),
                tasks(&["Remediation task"]),
            ]),
        ),
    ]
}
