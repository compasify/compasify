use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::actions::issues::create::refresh_restored_subtask_hierarchy;
use crate::actions::sprints::restore_issue::{lock_issue_for_restore, return_incomplete_issue_to_backlog};
use crate::models::{
    Attachment, Issue, Page, PageAccess, PageAsset, PagePolicy, Project, ProjectPage, ProjectPermission, ProjectPolicy,
    User, UserSummary,
};
use crate::services::docs_approvals;
use crate::services::file_storage;
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::{PermissionContext, PermissionService};

#[laravel::query]
pub struct TrashIndexQuery {
    pub tab: Option<String>,
    pub q: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct TrashItemInput {
    #[validate(required, max_length(24))]
    pub kind: String,
    pub id: u64,
}

#[laravel::query]
pub struct PurgeTrashQuery {
    pub kind: Option<String>,
    pub id: Option<u64>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<TrashIndexQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;

    let active_tab = match query.tab.as_deref() {
        Some("issues") => "issues",
        Some("docs") => "docs",
        Some("attachments") => "attachments",
        _ => "all",
    };
    let search_raw = query.q.unwrap_or_default();
    let search_lower = search_raw.trim().to_ascii_lowercase();

    let can_purge = can_purge_in_project(&user, &project).await?;

    let raw_trashed_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::deleted_at.is_not_null())
        .with((Issue::issue_type, Issue::status, Issue::priority))
        .order_by(Issue::deleted_at.desc())
        .order_by(Issue::id.desc())
        .get()
        .await?;
    let visible_trashed_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_trashed_issues).await?;

    let project_page_ids: Vec<u64> = ProjectPage::query()
        .filter(ProjectPage::project_id.eq(project.id))
        .pluck(ProjectPage::page_id)
        .await?;
    let raw_trashed_docs = if project_page_ids.is_empty() {
        Vec::new()
    } else {
        Page::query()
            .filter(Page::id.is_in(&project_page_ids) & Page::deleted_at.is_not_null())
            .order_by(Page::deleted_at.desc())
            .order_by(Page::id.desc())
            .get()
            .await?
    };
    let mut visible_trashed_docs = Vec::new();
    for doc in raw_trashed_docs {
        if can_see_trashed_doc(&user, &project, &doc).await? {
            visible_trashed_docs.push(doc);
        }
    }

    let all_project_issues = Issue::query().filter(Issue::project_id.eq(project.id)).get().await?;
    let visible_project_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, all_project_issues).await?;
    let issue_map: HashMap<u64, Issue> = visible_project_issues.into_iter().map(|i| (i.id, i)).collect();
    let visible_issue_ids: Vec<u64> = issue_map.keys().copied().collect();

    let raw_trashed_attachments = if visible_issue_ids.is_empty() {
        Vec::new()
    } else {
        Attachment::query()
            .filter(Attachment::issue_id.is_in(&visible_issue_ids) & Attachment::deleted_at.is_not_null())
            .order_by(Attachment::deleted_at.desc())
            .order_by(Attachment::id.desc())
            .get()
            .await?
    };

    let mut actor_ids: HashSet<u64> = HashSet::new();
    for i in &visible_trashed_issues {
        if let Some(uid) = i.deleted_by {
            actor_ids.insert(uid);
        }
    }
    for d in &visible_trashed_docs {
        if let Some(uid) = d.deleted_by {
            actor_ids.insert(uid);
        }
    }
    for a in &raw_trashed_attachments {
        if let Some(uid) = a.deleted_by {
            actor_ids.insert(uid);
        }
    }
    let actor_map: HashMap<u64, UserSummary> = if actor_ids.is_empty() {
        HashMap::new()
    } else {
        let actor_id_vec: Vec<u64> = actor_ids.into_iter().collect();
        User::find_many(actor_id_vec)
            .await?
            .into_iter()
            .map(|u| (u.id, u.to_summary()))
            .collect()
    };

    let mut issue_rows = Vec::new();
    for issue in visible_trashed_issues {
        if !search_lower.is_empty()
            && !issue.key.to_ascii_lowercase().contains(&search_lower)
            && !issue.summary.to_ascii_lowercase().contains(&search_lower)
        {
            continue;
        }
        let can_restore = can_restore_issue(&user, &project, &issue).await?;
        issue_rows.push(json!({
            "id": issue.id,
            "key": issue.key,
            "summary": issue.summary,
            "issue_type": *issue.issue_type,
            "status": *issue.status,
            "priority": *issue.priority,
            "deleted_at": issue.deleted_at,
            "deleted_by": issue.deleted_by,
            "deleted_by_user": issue.deleted_by.and_then(|uid| actor_map.get(&uid).cloned()),
            "can_restore": can_restore,
            "can_purge": can_purge,
        }));
    }

    let mut doc_rows = Vec::new();
    for doc in visible_trashed_docs {
        if !search_lower.is_empty() && !doc.title.to_ascii_lowercase().contains(&search_lower) {
            continue;
        }
        let can_restore = can_restore_doc(&user, &project, &doc, can_purge).await?;
        let can_purge_this_doc = can_purge_doc(&user, &doc).await?;
        doc_rows.push(json!({
            "id": doc.id,
            "title": doc.title,
            "icon_emoji": doc.icon_emoji,
            "deleted_at": doc.deleted_at,
            "deleted_by": doc.deleted_by,
            "deleted_by_user": doc.deleted_by.and_then(|uid| actor_map.get(&uid).cloned()),
            "can_restore": can_restore,
            "can_purge": can_purge_this_doc,
        }));
    }

    let mut attachment_rows = Vec::new();
    for att in raw_trashed_attachments {
        let Some(parent_issue) = issue_map.get(&att.issue_id) else {
            continue;
        };
        if !search_lower.is_empty()
            && !att.filename.to_ascii_lowercase().contains(&search_lower)
            && !parent_issue.key.to_ascii_lowercase().contains(&search_lower)
        {
            continue;
        }
        let can_restore = can_restore_issue(&user, &project, parent_issue).await?;
        attachment_rows.push(json!({
            "id": att.id,
            "issue_id": att.issue_id,
            "issue_key": parent_issue.key,
            "filename": att.filename,
            "mime_type": att.mime_type,
            "size_bytes": att.size_bytes,
            "deleted_at": att.deleted_at,
            "deleted_by": att.deleted_by,
            "deleted_by_user": att.deleted_by.and_then(|uid| actor_map.get(&uid).cloned()),
            "can_restore": can_restore,
            "can_purge": can_purge,
        }));
    }

    let counts = json!({
        "all": issue_rows.len() + doc_rows.len() + attachment_rows.len(),
        "issues": issue_rows.len(),
        "docs": doc_rows.len(),
        "attachments": attachment_rows.len(),
    });

    if active_tab == "issues" {
        doc_rows.clear();
        attachment_rows.clear();
    } else if active_tab == "docs" {
        issue_rows.clear();
        attachment_rows.clear();
    } else if active_tab == "attachments" {
        issue_rows.clear();
        doc_rows.clear();
    }

    if wants_json(&request) {
        return Ok(Json(json!({
            "project": project,
            "activeTab": active_tab,
            "searchQuery": search_raw,
            "canPurge": can_purge,
            "counts": counts,
            "issues": issue_rows,
            "docs": doc_rows,
            "attachments": attachment_rows,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Projects/Trash",
        props! {
            "project" => project,
            "activeTab" => active_tab,
            "searchQuery" => search_raw,
            "canPurge" => can_purge,
            "counts" => counts,
            "issues" => issue_rows,
            "docs" => doc_rows,
            "attachments" => attachment_rows,
        },
    )
    .into_response())
}

pub async fn restore(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<TrashItemInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let (form, request) = input.into_parts();
    let kind = normalize_kind(&form.kind)?;

    match kind {
        "issue" => {
            let (issue, changed_fields) = db::transaction(async |_| {
                let mut issue = lock_issue_for_restore(project.id, form.id).await?;
                if !issue.is_deleted() || !IssueSecurityService::can_view(&user, &issue).await? {
                    return Err(laravel::abort(404));
                }
                let current_project = Project::find_or_fail(project.id).await?;
                user.authorize(ProjectPolicy::browse, &current_project).await?;
                laravel::abort_unless(can_restore_issue(&user, &current_project, &issue).await?, 403)?;
                let mut changed_fields = vec!["deleted_at".into()];
                if refresh_restored_subtask_hierarchy(&mut issue, &current_project, &user).await? {
                    changed_fields.push("hierarchy".into());
                }
                if issue.archived_at.is_none() && return_incomplete_issue_to_backlog(&mut issue, user.id).await? {
                    changed_fields.push("sprint_id".into());
                }
                update!(issue {
                    deleted_at: None,
                    deleted_by: None,
                })
                .await?;
                Ok((issue, changed_fields))
            })
            .await?;
            super::issue_archives::broadcast_issue_change(&issue, user.id, changed_fields).await;
            crate::actions::goals::rollup::recalculate_for_issue(&issue).await?;
        }
        "doc" => {
            let page = Page::find(form.id).await?.or_abort(404)?;
            let in_project = ProjectPage::query()
                .filter(ProjectPage::project_id.eq(project.id) & ProjectPage::page_id.eq(page.id))
                .exists()
                .await?;
            if !in_project || !page.is_deleted() {
                return Err(laravel::abort(404));
            }
            let can_purge = can_purge_in_project(&user, &project).await?;
            if !can_see_trashed_doc(&user, &project, &page).await? {
                return Err(laravel::abort(404));
            }
            laravel::abort_unless(can_restore_doc(&user, &project, &page, can_purge).await?, 403)?;
            if let Some(pid) = page.parent_id
                && let Some(parent) = Page::find(pid).await?
                && parent.is_deleted()
                && (parent.access == PageAccess::Private
                    || crate::services::docs_permissions::has_private_ancestor(parent.id).await?)
            {
                invalid!(id => "Restore the restricted parent page first.");
            }
            crate::services::docs::restore_from_trash(&page).await?;
        }
        "attachment" => {
            let mut att = Attachment::find(form.id).await?.or_abort(404)?;
            if !att.is_deleted() {
                return Err(laravel::abort(404));
            }
            let issue = Issue::find(att.issue_id).await?.or_abort(404)?;
            if issue.project_id != project.id {
                return Err(laravel::abort(404));
            }
            if !IssueSecurityService::can_view(&user, &issue).await? {
                return Err(laravel::abort(404));
            }
            laravel::abort_unless(can_restore_issue(&user, &project, &issue).await?, 403)?;

            update!(att {
                deleted_at: None,
                deleted_by: None,
            })
            .await?;
        }
        _ => unreachable!(),
    }

    if wants_json(&request) {
        return Ok(Json(json!({
            "restored": true,
            "kind": kind,
            "id": form.id,
        }))
        .into_response());
    }

    inertia::flash("toast", "Item restored from trash.")?;
    Ok(Redirect::back().into_response())
}

pub async fn purge(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<PurgeTrashQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    laravel::abort_unless(can_purge_in_project(&user, &project).await?, 403)?;

    let body_input = if request.content().is_some_and(|b| !b.is_empty()) {
        request.parse::<TrashItemInput>().ok()
    } else {
        None
    };

    let raw_kind = body_input
        .as_ref()
        .map(|b| b.kind.clone())
        .or(query.kind)
        .unwrap_or_default();
    let Some(item_id) = body_input.as_ref().map(|b| b.id).or(query.id) else {
        invalid!(id => "Item id is required to permanently delete from trash.");
    };
    let kind = normalize_kind(&raw_kind)?;

    match kind {
        "issue" => {
            let issue = Issue::find(item_id).await?.or_abort(404)?;
            if issue.project_id != project.id || !issue.is_deleted() {
                return Err(laravel::abort(404));
            }
            if !IssueSecurityService::can_view(&user, &issue).await? {
                return Err(laravel::abort(404));
            }
            let files: Vec<(String, String)> = Attachment::query()
                .filter(Attachment::issue_id.eq(issue.id))
                .get()
                .await?
                .into_iter()
                .map(|a| (a.storage_disk, a.storage_path))
                .collect();

            let issue_id = issue.id;
            let epic_id = issue.epic_id;
            let parent_id = issue.parent_id;
            let project_id = issue.project_id;

            let affected_goal_ids = db::transaction(async |_| {
                let goal_ids = crate::actions::goals::rollup::cleanup_links_for_issues(&[issue_id]).await?;
                issue.delete().await?;
                Ok(goal_ids)
            })
            .await?;

            for (disk_name, path) in files {
                let _ = file_storage::delete_stored(&disk_name, &path).await;
            }

            let mut parent_targets = Vec::new();
            if let Some(pid) = parent_id {
                parent_targets.push(pid);
            }
            if let Some(eid) = epic_id
                && !parent_targets.contains(&eid)
            {
                parent_targets.push(eid);
            }
            crate::actions::goals::rollup::recalculate_goal_ids(&affected_goal_ids).await?;
            crate::actions::goals::rollup::recalculate_for_issue_ids_and_projects(&parent_targets, &[project_id])
                .await?;
        }
        "doc" => {
            let page = Page::find(item_id).await?.or_abort(404)?;
            let in_project = ProjectPage::query()
                .filter(ProjectPage::project_id.eq(project.id) & ProjectPage::page_id.eq(page.id))
                .exists()
                .await?;
            if !in_project || !page.is_deleted() {
                return Err(laravel::abort(404));
            }
            if !can_see_trashed_doc(&user, &project, &page).await? {
                return Err(laravel::abort(404));
            }
            user.authorize(PagePolicy::purge_trashed, &page).await?;
            let assets: Vec<(String, String)> = PageAsset::query()
                .filter(PageAsset::page_id.eq(page.id))
                .get()
                .await?
                .into_iter()
                .map(|a| (a.storage_disk, a.storage_path))
                .collect();
            db::transaction(async |_| {
                let page_id = page.id;
                page.delete().await?;
                compasify_approvals::engine::delete_for_subjects(docs_approvals::ENTITY_TYPE, &[page_id]).await
            })
            .await?;
            for (disk_name, path) in assets {
                let _ = file_storage::delete_stored(&disk_name, &path).await;
            }
        }
        "attachment" => {
            let att = Attachment::find(item_id).await?.or_abort(404)?;
            if !att.is_deleted() {
                return Err(laravel::abort(404));
            }
            let issue = Issue::find(att.issue_id).await?.or_abort(404)?;
            if issue.project_id != project.id {
                return Err(laravel::abort(404));
            }
            if !IssueSecurityService::can_view(&user, &issue).await? {
                return Err(laravel::abort(404));
            }
            let disk_name = att.storage_disk.clone();
            let path = att.storage_path.clone();
            att.delete().await?;
            let _ = file_storage::delete_stored(&disk_name, &path).await;
        }
        _ => unreachable!(),
    }

    if wants_json(&request) {
        return Ok(Json(json!({
            "purged": true,
            "kind": kind,
            "id": item_id,
        }))
        .into_response());
    }

    inertia::flash("toast", "Item permanently deleted.")?;
    Ok(Redirect::back().into_response())
}

fn normalize_kind(raw: &str) -> laravel::Result<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "issue" => Ok("issue"),
        "doc" | "page" => Ok("doc"),
        "attachment" => Ok("attachment"),
        _ => invalid!(kind => "Kind must be one of: issue, doc, attachment."),
    }
}

async fn can_purge_in_project(user: &User, project: &Project) -> laravel::Result<bool> {
    if user.can(ProjectPolicy::administer, project).await? {
        return Ok(true);
    }
    PagePolicy::is_org_admin(user, project.organization_id).await
}

async fn can_restore_issue(user: &User, project: &Project, issue: &Issue) -> laravel::Result<bool> {
    if can_purge_in_project(user, project).await? {
        return Ok(true);
    }
    let ctx = PermissionContext {
        reporter_id: Some(issue.reporter_id),
        assignee_id: issue.assignee_id,
    };
    for perm in [ProjectPermission::DeleteIssues, ProjectPermission::EditIssues] {
        if PermissionService::authorize_project_with_context(user, project, perm, ctx).await?
            == laravel::auth::Access::allow()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn can_see_trashed_doc(user: &User, _project: &Project, page: &Page) -> laravel::Result<bool> {
    Ok(PagePolicy::view_trashed(user, page).await? == laravel::auth::Access::allow())
}

async fn can_purge_doc(user: &User, page: &Page) -> laravel::Result<bool> {
    user.can(PagePolicy::purge_trashed, page).await
}

async fn can_restore_doc(user: &User, _project: &Project, page: &Page, _can_purge: bool) -> laravel::Result<bool> {
    Ok(PagePolicy::restore_trashed(user, page).await? == laravel::auth::Access::allow())
}

fn wants_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}
