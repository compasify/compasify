use std::collections::{HashMap, HashSet};

use compasify_approvals::engine;
use laravel::auth::Access;
use laravel::db;
use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::http::handlers::pages::wants_json;
use crate::models::{
    DocsPermission, Page, PageAccess, PageAsset, PagePolicy, PageScope, PageSpacePolicy, User, UserSummary,
};
use crate::services::{docs_approvals, docs_permissions, docs_spaces, file_storage};
use compasify_core::services::org_context::ensure_user_has_organization;

#[laravel::query]
pub struct WorkspaceTrashIndexQuery {
    pub q: Option<String>,
    pub space: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct WorkspaceTrashRestoreInput {
    pub id: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct WorkspaceTrashPurgeInput {
    pub id: u64,
}

#[laravel::query]
pub struct WorkspaceTrashPurgeQuery {
    pub id: Option<u64>,
}

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<WorkspaceTrashIndexQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = if let Some(ref key_or_id) = query.space {
        docs_spaces::resolve_space(org.id, key_or_id).await?.or_abort(404)?
    } else {
        docs_spaces::ensure_default_workspace_space(org.id, user.id).await?
    };
    user.authorize(PageSpacePolicy::view, &space).await?;

    let search_raw = query.q.unwrap_or_default();
    let search_lower = search_raw.trim().to_ascii_lowercase();
    let can_purge_org = PageSpacePolicy::has_permission(&user, &space, DocsPermission::AdminSpace).await?;

    let raw_docs = Page::query()
        .filter(
            Page::organization_id.eq(org.id) & Page::scope.eq(PageScope::Workspace) & Page::deleted_at.is_not_null(),
        )
        .order_by(Page::deleted_at.desc())
        .order_by(Page::id.desc())
        .get()
        .await?;

    let mut visible_docs = Vec::new();
    for doc in raw_docs {
        let in_space = doc.space_id == Some(space.id) || (doc.space_id.is_none() && space.is_default);
        if in_space && PagePolicy::view_trashed(&user, &doc).await? == Access::allow() {
            visible_docs.push(doc);
        }
    }

    let mut actor_ids = HashSet::new();
    let mut parent_ids = HashSet::new();
    for doc in &visible_docs {
        if let Some(uid) = doc.deleted_by {
            actor_ids.insert(uid);
        }
        if let Some(pid) = doc.parent_id {
            parent_ids.insert(pid);
        }
    }

    let actor_map: HashMap<u64, UserSummary> = if actor_ids.is_empty() {
        HashMap::new()
    } else {
        let ids: Vec<u64> = actor_ids.into_iter().collect();
        User::find_many(ids)
            .await?
            .into_iter()
            .map(|u| (u.id, u.to_summary()))
            .collect()
    };

    let mut parent_titles: HashMap<u64, String> = HashMap::new();
    if !parent_ids.is_empty() {
        let ids: Vec<u64> = parent_ids.into_iter().collect();
        let parents = Page::query()
            .filter(Page::id.is_in(&ids) & Page::organization_id.eq(org.id))
            .get()
            .await?;
        for parent in parents {
            let visible = if parent.is_deleted() {
                PagePolicy::view_trashed(&user, &parent).await? == Access::allow()
            } else {
                PagePolicy::view(&user, &parent).await? == Access::allow()
            };
            if visible {
                parent_titles.insert(parent.id, parent.title);
            }
        }
    }

    let mut rows = Vec::new();
    for doc in visible_docs {
        if !search_lower.is_empty() && !doc.title.to_ascii_lowercase().contains(&search_lower) {
            continue;
        }
        let can_restore = user.can(PagePolicy::restore_trashed, &doc).await?;
        let can_purge = user.can(PagePolicy::purge_trashed, &doc).await?;
        rows.push(json!({
            "id": doc.id,
            "title": doc.title,
            "icon_emoji": doc.icon_emoji,
            "access": doc.access,
            "parent_id": doc.parent_id,
            "parent_title": doc.parent_id.and_then(|pid| parent_titles.get(&pid).cloned()),
            "deleted_at": doc.deleted_at,
            "deleted_by": doc.deleted_by,
            "deleted_by_user": doc.deleted_by.and_then(|uid| actor_map.get(&uid).cloned()),
            "can_restore": can_restore,
            "can_purge": can_purge,
        }));
    }

    if wants_json(&request) {
        return Ok(Json(json!({
            "docs": rows,
            "canPurge": can_purge_org,
            "searchQuery": search_raw,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Docs/Trash",
        props! {
            "docs" => rows,
            "canPurge" => can_purge_org,
            "searchQuery" => search_raw,
        },
    )
    .into_response())
}

pub async fn restore(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<WorkspaceTrashRestoreInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();

    let page = Page::find(form.id).await?.or_abort(404)?;
    if page.organization_id != org.id || page.scope != PageScope::Workspace || !page.is_deleted() {
        return Err(laravel::abort(404));
    }
    if let Some(space) = page.resolve_space().await? {
        user.authorize(PageSpacePolicy::view, &space).await?;
    }
    if PagePolicy::view_trashed(&user, &page).await? != Access::allow() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::restore_trashed, &page).await?;

    let page_id = page.id;
    db::transaction(async |_| {
        let current = Page::find(page_id).await?.or_abort(404)?;
        if current.organization_id != org.id || current.scope != PageScope::Workspace || !current.is_deleted() {
            return Err(laravel::abort(404));
        }

        let clear_parent = match current.parent_id {
            Some(pid) => match Page::find(pid).await? {
                Some(parent) => {
                    if parent.is_deleted()
                        && (parent.access == PageAccess::Private
                            || docs_permissions::has_private_ancestor(parent.id).await?)
                    {
                        invalid!(id => "Restore the restricted parent page first.");
                    }
                    parent.is_deleted()
                        || parent.organization_id != current.organization_id
                        || parent.scope != PageScope::Workspace
                        || parent.space_id != current.space_id
                }
                None => true,
            },
            None => false,
        };

        let pid = current.id as i64;
        let now: Timestamp = laravel::now().into();
        let deleted_at = current.deleted_at;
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

        if clear_parent {
            db::query!("UPDATE pages SET parent_id = NULL, updated_at = {now} WHERE id = {pid}")
                .update()
                .await?;
        }
        Ok(())
    })
    .await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "restored": true,
            "id": page_id,
        }))
        .into_response());
    }

    inertia::flash("toast", "Page restored from trash.")?;
    Ok(Redirect::back().into_response())
}

pub async fn purge(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<WorkspaceTrashPurgeQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;

    let is_json = wants_json(&request);
    let body_input = if request.content().is_some_and(|b| !b.trim_ascii().is_empty()) {
        request.parse::<WorkspaceTrashPurgeInput>().ok()
    } else {
        None
    };

    let Some(page_id) = body_input.as_ref().map(|b| b.id).or(query.id) else {
        invalid!(id => "Page id is required to permanently delete from trash.");
    };

    let page = Page::find(page_id).await?.or_abort(404)?;
    if page.organization_id != org.id || page.scope != PageScope::Workspace || !page.is_deleted() {
        return Err(laravel::abort(404));
    }
    if let Some(space) = page.resolve_space().await? {
        user.authorize(PageSpacePolicy::view, &space).await?;
    }
    if PagePolicy::view_trashed(&user, &page).await? != Access::allow() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::purge_trashed, &page).await?;

    let assets_to_delete = db::transaction(async |_| {
        let pid = page_id as i64;
        let rows = db::query!(
            "WITH RECURSIVE tree AS (
                 SELECT id FROM pages WHERE id = {pid} AND deleted_at IS NOT NULL
                 UNION
                 SELECT p.id FROM pages p
                 INNER JOIN tree t ON p.parent_id = t.id
                 WHERE p.deleted_at IS NOT NULL
             )
             SELECT id FROM tree"
        )
        .select_as::<IdRow>()
        .await?;

        let subtree_i64: Vec<i64> = rows.iter().map(|r| r.id).collect();
        if subtree_i64.is_empty() {
            return Err(laravel::abort(404));
        }
        let subtree_u64: Vec<u64> = subtree_i64.iter().map(|&id| id as u64).collect();

        let nodes = Page::find_many(subtree_u64.clone()).await?;
        for node in &nodes {
            if node.organization_id != org.id || node.scope != PageScope::Workspace || !node.is_deleted() {
                return Err(laravel::abort(404));
            }
            if node.id != page.id && node.access == PageAccess::Private && node.owned_by_id != user.id {
                return Err(laravel::abort_with(
                    403,
                    "Only the owner of a private page can permanently delete it.",
                ));
            }
            user.authorize(PagePolicy::purge_trashed, node).await?;
        }

        let assets: Vec<(String, String)> = PageAsset::query()
            .filter(PageAsset::page_id.is_in(&subtree_u64))
            .get()
            .await?
            .into_iter()
            .map(|a| (a.storage_disk, a.storage_path))
            .collect();

        db::query!("DELETE FROM pages WHERE id IN ({...subtree_i64})")
            .delete()
            .await?;
        engine::delete_for_subjects(docs_approvals::ENTITY_TYPE, &subtree_u64).await?;

        Ok(assets)
    })
    .await?;

    for (disk_name, path) in assets_to_delete {
        let _ = file_storage::delete_stored(&disk_name, &path).await;
    }

    if is_json {
        return Ok(Json(json!({
            "purged": true,
            "id": page_id,
        }))
        .into_response());
    }

    inertia::flash("toast", "Page permanently deleted.")?;
    Ok(Redirect::back().into_response())
}
