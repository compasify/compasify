use std::collections::{HashMap, HashSet};

use laravel::auth::Access;
use laravel::broadcast;
use laravel::db;
use laravel::model::{create, update};
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::events::{PageContentSynced, UserNotificationCreated};
use crate::models::{
    ConfluenceImportBatch, ImportedDocDraft, Issue, IssueKeyRedirect, IssuePolicy, Notification, Page, PageAccess,
    PageAsset, PageAssetKind, PageFavorite, PageLabel, PageLabelAssignment, PageLog, PageLogEntityType, PagePolicy,
    PageScope, PageTemplate, PageVersion, PageVersionReason, Project, ProjectPage, ProjectPolicy, User,
};
use crate::services::file_storage::{self, UploadPolicy, UploadRejection};
use crate::services::page_search::{DocsVisibility, project_ids_for_pages};
use crate::services::tiptap;
use crate::support::lexorank;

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

#[derive(Debug, Serialize)]
pub struct ContentConflict {
    pub conflict: bool,
    pub current_version: i32,
    pub current_title: String,
    pub current_content_json: Value,
    pub updated_by: Option<String>,
    pub updated_at: Timestamp,
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

#[derive(db::FromRow)]
struct VersionRow {
    content_version: i32,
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
    let scope = if params.project.is_some() {
        PageScope::Project
    } else {
        PageScope::Workspace
    };
    let project_id = params.project.map(|p| p.id);
    if let Some(parent_id) = params.parent_id {
        ensure_valid_parent(params.organization_id, parent_id, scope, project_id, None).await?;
    }

    let doc = tiptap::sanitize_doc_for_page(&params.content_json.unwrap_or_else(tiptap::empty_doc));
    let content_html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
    let content_stripped = tiptap::extract_text(&doc);
    let title = normalize_title(&params.title);
    let slug = slugify(&title);
    let sort_order = next_sibling_rank(params.organization_id, scope, project_id, params.parent_id).await?;
    let (external_source, external_id) = match params.external {
        Some((source, id)) => (Some(source.to_owned()), Some(id)),
        None => (None, None),
    };
    let organization_id = params.organization_id;

    let page = db::transaction(async |_| {
        let page = create!(Page {
            organization_id,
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
            content_json: doc.clone(),
            content_html: &content_html,
            content_stripped: Some(content_stripped.as_str()),
            external_source: external_source.as_deref(),
            external_id: external_id.as_deref(),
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

    Ok(page)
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

    create!(PageVersion {
        organization_id: page.organization_id,
        page_id: page.id,
        version_number: next_number,
        title: &page.title,
        content_json: page.content_json.clone(),
        content_html: &page.content_html,
        content_stripped: page.content_stripped.as_deref(),
        snapshot_reason: reason,
        created_by_id: actor_id,
        created_at: laravel::now(),
    })
    .await
}

pub async fn save_content(
    page: &Page,
    actor: &User,
    title: Option<String>,
    content_json: &Value,
    expected_version: i32,
) -> laravel::Result<Result<Page, ContentConflict>> {
    let doc = tiptap::sanitize_doc_for_page(content_json);
    let content_html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
    let content_stripped = tiptap::extract_text(&doc);
    let page_id = page.id;
    let pid = page.id as i64;
    let actor_id = actor.id;
    let now: Timestamp = laravel::now().into();

    let outcome = db::transaction(async |_| {
        db::query!("SELECT id FROM pages WHERE id = {pid} FOR UPDATE")
            .select_as::<IdRow>()
            .await?;
        let current = Page::find_or_fail(page_id).await?;
        if current.content_version != expected_version {
            return Ok(None);
        }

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
        let updated = db::query!(
            "UPDATE pages
             SET title = {next_title},
                 slug = {next_slug},
                 content_json = {doc},
                 content_html = {content_html},
                 content_stripped = {stripped},
                 content_version = content_version + 1,
                 updated_by_id = {actor_id_i64},
                 updated_at = {now}
             WHERE id = {pid} AND content_version = {expected_version}
             RETURNING content_version"
        )
        .update_returning_as::<VersionRow>()
        .await?;
        let Some(row) = updated else {
            return Ok(None);
        };

        let refreshed = Page::find_or_fail(page_id).await?;
        sync_page_logs(&refreshed, &doc, actor_id).await?;
        Ok(Some((refreshed, row.content_version)))
    })
    .await?;

    let Some((refreshed, _)) = outcome else {
        let latest = Page::find_or_fail(page_id).await?;
        let updated_by = match latest.updated_by_id {
            Some(uid) => User::find(uid).await?.map(|u| u.name),
            None => None,
        };
        return Ok(Err(ContentConflict {
            conflict: true,
            current_version: latest.content_version,
            current_title: latest.title,
            current_content_json: latest.content_json,
            updated_by,
            updated_at: latest.updated_at,
        }));
    };

    broadcast_content(&refreshed, actor).await;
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
pub async fn restore_version(page: &Page, version: &PageVersion, actor: &User) -> laravel::Result<Page> {
    let page_id = page.id;
    let pid = page.id as i64;
    let actor_id = actor.id as i64;
    let now: Timestamp = laravel::now().into();
    let doc = tiptap::sanitize_doc_for_page(&version.content_json);
    let content_html = tiptap::to_clean_html("", &doc, true, &HashMap::new());
    let stripped = Some(tiptap::extract_text(&doc));
    let title = version.title.clone();
    let slug = slugify(&title);

    let restored = db::transaction(async |_| {
        let current = Page::find_or_fail(page_id).await?;
        snapshot(&current, actor.id, PageVersionReason::PreRestore).await?;
        db::query!(
            "UPDATE pages
             SET title = {title}, slug = {slug}, content_json = {doc}, content_html = {content_html},
                 content_stripped = {stripped}, content_version = content_version + 1,
                 updated_by_id = {actor_id}, updated_at = {now}
             WHERE id = {pid}"
        )
        .update()
        .await?;
        let refreshed = Page::find_or_fail(page_id).await?;
        sync_page_logs(&refreshed, &doc, actor.id).await?;
        Ok(refreshed)
    })
    .await?;

    broadcast_content(&restored, actor).await;
    Ok(restored)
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
    let visibility = DocsVisibility::for_user(user, organization_id).await?;
    let projects = project_ids_for_pages(ids).await?;
    let pages = Page::query()
        .filter(Page::id.is_in(ids) & Page::deleted_at.is_null())
        .order_by(Page::updated_at.desc())
        .get()
        .await?;

    let mut out = Vec::new();
    for page in pages {
        let project_id = projects.get(&page.id).copied();
        if !visibility.can_view(&page, project_id) || PagePolicy::view(user, &page).await? != Access::allow() {
            continue;
        }
        out.push(json!({
            "id": page.id,
            "title": page.title,
            "icon_emoji": page.icon_emoji,
            "scope": page.scope,
            "access": page.access,
            "project_id": project_id,
            "project_key": project_id.and_then(|pid| visibility.browsable_projects.get(&pid)).map(|p| p.key.clone()),
            "url": page.url_for(project_id),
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
    let is_favorite = PageFavorite::query()
        .filter(PageFavorite::page_id.eq(page.id) & PageFavorite::user_id.eq(user.id))
        .exists()
        .await?;
    let owner = User::find(page.owned_by_id).await?.map(|u| u.to_summary());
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

    Ok(json!({
        "id": page.id,
        "organization_id": page.organization_id,
        "parent_id": page.parent_id,
        "title": page.title,
        "slug": page.slug,
        "icon_emoji": page.icon_emoji,
        "logo_props": page.logo_props,
        "cover_color": page.cover_color,
        "access": page.access,
        "is_locked": page.is_locked,
        "is_global": page.is_global,
        "scope": page.scope,
        "view_props": page.view_props,
        "content_json": page.content_json,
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
        "url": page.url_for(project_id),
    }))
}

/// Lists the viewer's visible pages for one docs space as a flat, rank-ordered list for the sidebar tree.
pub async fn tree_items(
    user: &User,
    organization_id: u64,
    project: Option<&Project>,
    include_archived: bool,
) -> laravel::Result<Vec<Value>> {
    let visibility = match project {
        Some(project) => DocsVisibility::for_project(user, project).await?,
        None => DocsVisibility::for_user(user, organization_id).await?,
    };
    let scope = if project.is_some() {
        PageScope::Project
    } else {
        PageScope::Workspace
    };

    let mut query = Page::query().filter(
        Page::organization_id.eq(organization_id)
            & Page::scope.eq(scope)
            & Page::deleted_at.is_null()
            & Page::moved_to_page_id.is_null(),
    );
    if !include_archived {
        query = query.filter(Page::archived_at.is_null());
    }
    let mut pages = query.get().await?;

    let ids: Vec<u64> = pages.iter().map(|p| p.id).collect();
    let page_projects = project_ids_for_pages(&ids).await?;
    if let Some(project) = project {
        pages.retain(|p| page_projects.get(&p.id) == Some(&project.id));
    }
    pages.retain(|p| visibility.can_view(p, page_projects.get(&p.id).copied()));
    let can_administer_space = match project {
        Some(project) => ProjectPolicy::administer(user, project).await? == Access::allow(),
        None => PagePolicy::is_org_admin(user, organization_id).await?,
    };
    pages.sort_by(|a, b| {
        a.sort_order
            .as_bytes()
            .cmp(b.sort_order.as_bytes())
            .then(a.id.cmp(&b.id))
    });

    let favorites: HashSet<u64> = PageFavorite::query()
        .filter(PageFavorite::user_id.eq(user.id) & PageFavorite::organization_id.eq(organization_id))
        .pluck(PageFavorite::page_id)
        .await?
        .into_iter()
        .collect();

    Ok(pages
        .iter()
        .map(|page| {
            let project_id = page_projects.get(&page.id).copied();
            json!({
                "id": page.id,
                "parent_id": page.parent_id,
                "title": page.title,
                "icon_emoji": page.icon_emoji,
                "access": page.access,
                "is_locked": page.is_locked,
                "archived_at": page.archived_at,
                "sort_order": page.sort_order,
                "owned_by_id": page.owned_by_id,
                "can_move": page.owned_by_id == user.id || (page.access == PageAccess::Public && can_administer_space),
                "is_favorite": favorites.contains(&page.id),
                "updated_at": page.updated_at,
                "url": page.url_for(project_id),
            })
        })
        .collect())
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
    .await
}

pub async fn restore_from_trash(page: &Page) -> laravel::Result<()> {
    let pid = page.id as i64;
    let now: Timestamp = laravel::now().into();
    let deleted_at = page.deleted_at;
    db::query!(
        "WITH RECURSIVE tree AS (
             SELECT id FROM pages WHERE id = {pid}
             UNION
             SELECT p.id FROM pages p
             INNER JOIN tree t ON p.parent_id = t.id
             WHERE p.deleted_at IS NOT DISTINCT FROM {deleted_at}
         )
         UPDATE pages
         SET deleted_at = NULL, deleted_by = NULL, updated_at = {now}
         WHERE id IN (SELECT id FROM tree)"
    )
    .update()
    .await?;
    Ok(())
}

pub struct MoveTarget {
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
    if let Some(parent_id) = target.parent_id {
        ensure_valid_parent(
            page.organization_id,
            parent_id,
            target.scope,
            target.project_id,
            Some(page),
        )
        .await?;
    }
    let siblings = sibling_ranks(
        page.organization_id,
        target.scope,
        target.project_id,
        target.parent_id,
        Some(page.id),
    )
    .await?;
    let rank = rank_between_siblings(&siblings, target.before_page_id, target.after_page_id).await?;

    let current_project_id = page.project_id().await?;
    let changes_space = page.scope != target.scope || current_project_id != target.project_id;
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

    db::transaction(async |_| {
        db::query!(
            "UPDATE pages SET parent_id = {parent}::bigint, sort_order = {rank}, updated_at = {now} WHERE id = {pid}"
        )
        .update()
        .await?;
        if changes_space {
            let scope_str = target.scope.as_str();
            let is_global = target.scope == PageScope::Workspace;
            db::query!("UPDATE pages SET scope = {scope_str}, is_global = {is_global} WHERE id IN ({...ids})")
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
    let project_id = page.project_id().await?;
    let url = page.url_for(project_id);
    let title = format!("{} mentioned you in \"{}\"", actor.name, page.title);

    for &uid in user_ids {
        if uid == actor.id {
            continue;
        }
        let Some(recipient) = User::find(uid).await? else {
            continue;
        };
        if PagePolicy::view(&recipient, page).await? != Access::allow() {
            continue;
        }

        let notification = create!(Notification {
            organization_id: page.organization_id,
            user_id: uid,
            issue_id: None::<u64>,
            actor_id: Some(actor.id),
            event_type: "page_mentioned",
            title: &title,
            body: excerpt,
            url: &url,
            created_at: laravel::now(),
        })
        .await?;
        let unread_count = Notification::query()
            .filter(Notification::user_id.eq(uid) & Notification::read_at.is_null())
            .count()
            .await?;
        let _ = broadcast::event(UserNotificationCreated {
            user_id: uid,
            notification_id: notification.id,
            issue_id: None,
            event_type: "page_mentioned".to_owned(),
            title: title.clone(),
            body: excerpt.to_owned(),
            url: url.clone(),
            unread_count: unread_count as i64,
        })
        .await;
    }
    Ok(())
}

pub async fn try_store_asset_bytes(
    page: &Page,
    uploader_id: u64,
    filename: &str,
    bytes: &[u8],
) -> laravel::Result<Result<PageAsset, UploadRejection>> {
    let dir = format!("pages/{}", page.id);
    db::transaction(async |_| {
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
    .await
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
