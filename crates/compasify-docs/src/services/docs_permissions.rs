use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::time::Timestamp;
use serde::Serialize;

pub use crate::models::{DocsPermission, PageSpacePolicy};
use crate::models::{
    Group, GroupMember, OrganizationMember, Page, PageAccess, PageContentType, PagePolicy, PageScope, PageShare,
    PageShareRole, PageShareSubjectType, PageSpace, PageSpaceKind, Project, ProjectPermission, SpaceGuestMembership,
    SpaceGuestRole, User,
};
use crate::services::permissions::PermissionService;

const MAX_ANCESTOR_DEPTH: i32 = 64;

#[derive(Clone, Debug, Serialize)]
pub struct RestrictedAncestorInfo {
    pub id: u64,
    pub title: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct EffectivePageAccess {
    pub viewable: bool,
    pub editable: bool,
    pub deletable: bool,
    pub restrictable: bool,
    pub exportable: bool,
    pub commentable: bool,
    pub can_admin_space: bool,
    pub ancestor_restricted: bool,
    pub ancestor_cap: Option<PageShareRole>,
    pub restricted_ancestor: Option<RestrictedAncestorInfo>,
}

impl EffectivePageAccess {
    fn denied() -> Self {
        Self {
            viewable: false,
            editable: false,
            deletable: false,
            restrictable: false,
            exportable: false,
            commentable: false,
            can_admin_space: false,
            ancestor_restricted: false,
            ancestor_cap: None,
            restricted_ancestor: None,
        }
    }
}

#[derive(db::FromRow)]
struct ChainNodeRow {
    id: i64,
    parent_id: Option<i64>,
    organization_id: i64,
    space_id: Option<i64>,
    owned_by_id: i64,
    title: String,
    access: String,
    scope: String,
    deleted_at: Option<Timestamp>,
    depth: i32,
}

#[derive(db::FromRow)]
struct VisibleTreeRow {
    id: i64,
    has_restricted_ancestor: bool,
}

pub async fn has_space_permission(user: &User, space: &PageSpace, permission: DocsPermission) -> laravel::Result<bool> {
    PageSpacePolicy::has_permission(user, space, permission).await
}

pub async fn effective_access_summary(user: &User, page: &Page) -> laravel::Result<EffectivePageAccess> {
    evaluate_page_access(user, page).await
}

pub async fn can_view_page(user: &User, page: &Page) -> laravel::Result<bool> {
    Ok(evaluate_page_access(user, page).await?.viewable)
}

pub async fn can_create_in_space(user: &User, space: &PageSpace, parent_id: Option<u64>) -> laravel::Result<bool> {
    let Some(member) = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(space.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    else {
        return Ok(false);
    };

    if member.role.is_guest() {
        if !space.allow_guest_access() {
            return Ok(false);
        }
        let now: Timestamp = laravel::now().into();
        let memberships = SpaceGuestMembership::query()
            .filter(
                SpaceGuestMembership::space_id.eq(space.id)
                    & SpaceGuestMembership::user_id.eq(user.id)
                    & (SpaceGuestMembership::expires_at.is_null() | SpaceGuestMembership::expires_at.gt(now)),
            )
            .get()
            .await?;

        if memberships.is_empty() {
            return Ok(false);
        }

        let Some(pid) = parent_id else {
            return Ok(memberships
                .iter()
                .any(|gm| gm.page_id.is_none() && gm.role.grants(DocsPermission::CreateEditPages)));
        };

        let Some(parent) = Page::find(pid).await? else {
            return Ok(false);
        };
        if parent.organization_id != space.organization_id || parent.is_deleted() {
            return Ok(false);
        }
        let parent_space = parent.resolve_space().await?;
        if parent_space.as_ref().map(|s| s.id) != Some(space.id) {
            return Ok(false);
        }
        let parent_access = evaluate_page_access(user, &parent).await?;
        if !parent_access.viewable || parent_access.ancestor_cap == Some(PageShareRole::Viewer) {
            return Ok(false);
        }

        let chain = load_ancestor_chain(parent.id).await?;
        let chain_ids: HashSet<u64> = chain.iter().map(|n| n.id as u64).collect();
        return Ok(memberships.iter().any(|gm| {
            gm.role.grants(DocsPermission::CreateEditPages)
                && gm.page_id.is_none_or(|grant_pid| chain_ids.contains(&grant_pid))
        }));
    }

    if !has_space_permission(user, space, DocsPermission::ViewSpace).await? {
        return Ok(false);
    }

    Ok(
        has_space_permission(user, space, DocsPermission::CreateEditPages).await?
            || has_space_permission(user, space, DocsPermission::AdminSpace).await?,
    )
}

pub async fn evaluate_page_access(user: &User, page: &Page) -> laravel::Result<EffectivePageAccess> {
    if page.is_deleted() {
        return Ok(EffectivePageAccess::denied());
    }

    let Some(member) = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(page.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    else {
        return Ok(EffectivePageAccess::denied());
    };

    let chain = load_ancestor_chain(page.id).await?;
    if chain.is_empty() {
        return Ok(EffectivePageAccess::denied());
    }

    // Fail closed if depth limit exceeded or a cycle prevented reaching a root.
    if let Some(top) = chain.first()
        && (top.depth >= MAX_ANCESTOR_DEPTH || top.parent_id.is_some())
    {
        return Ok(EffectivePageAccess::denied());
    }

    // Soft-deleted ancestor fail-closed rule & cross-org isolation.
    for node in &chain {
        if node.deleted_at.is_some() || node.organization_id as u64 != page.organization_id {
            return Ok(EffectivePageAccess::denied());
        }
    }

    let chain_ids: Vec<u64> = chain.iter().map(|n| n.id as u64).collect();
    let chain_id_set: HashSet<u64> = chain_ids.iter().copied().collect();
    let target_space = page.resolve_space().await?;

    // Space-level ViewSpace check.
    let guest_role_for_page: Option<SpaceGuestRole> = if member.role.is_guest() {
        let Some(ref space) = target_space else {
            return Ok(EffectivePageAccess::denied());
        };
        if !space.allow_guest_access() {
            return Ok(EffectivePageAccess::denied());
        }
        let now: Timestamp = laravel::now().into();
        let memberships = SpaceGuestMembership::query()
            .filter(
                SpaceGuestMembership::space_id.eq(space.id)
                    & SpaceGuestMembership::user_id.eq(user.id)
                    & (SpaceGuestMembership::expires_at.is_null() | SpaceGuestMembership::expires_at.gt(now)),
            )
            .get()
            .await?;
        let matched = memberships
            .into_iter()
            .filter(|gm| gm.page_id.is_none_or(|pid| chain_id_set.contains(&pid)))
            .map(|gm| gm.role)
            .max();
        let Some(role) = matched else {
            return Ok(EffectivePageAccess::denied());
        };
        Some(role)
    } else {
        let mut checked_spaces: HashSet<u64> = HashSet::new();
        for node in &chain {
            if let Some(sid) = node.space_id.map(|id| id as u64) {
                if checked_spaces.insert(sid) {
                    let Some(space) = PageSpace::find(sid).await? else {
                        return Ok(EffectivePageAccess::denied());
                    };
                    if !has_space_permission(user, &space, DocsPermission::ViewSpace).await? {
                        return Ok(EffectivePageAccess::denied());
                    }
                }
            } else if node.id as u64 == page.id {
                if let Some(ref space) = target_space {
                    if checked_spaces.insert(space.id)
                        && !has_space_permission(user, space, DocsPermission::ViewSpace).await?
                    {
                        return Ok(EffectivePageAccess::denied());
                    }
                } else if !legacy_can_view_space_without_row(user, page).await? {
                    return Ok(EffectivePageAccess::denied());
                }
            } else if node.scope == "project" {
                let Some(proj_id) =
                    crate::models::ProjectPage::first_where(crate::models::ProjectPage::page_id.eq(node.id as u64))
                        .await?
                        .map(|pp| pp.project_id)
                else {
                    return Ok(EffectivePageAccess::denied());
                };
                let Some(project) = Project::find(proj_id).await? else {
                    return Ok(EffectivePageAccess::denied());
                };
                if !PermissionService::can_project(user, &project, ProjectPermission::BrowseProjects).await? {
                    return Ok(EffectivePageAccess::denied());
                }
            }
        }
        None
    };

    // Preload shares and user's groups/project roles only if any node in chain is Private.
    let has_private_node = chain.iter().any(|n| n.access == PageAccess::Private.as_str());
    let mut shares_by_page: HashMap<u64, Vec<PageShare>> = HashMap::new();
    let mut user_group_ids: HashSet<u64> = HashSet::new();
    let mut page_projects: HashMap<u64, u64> = HashMap::new();
    let mut roles_by_project: HashMap<u64, HashSet<u64>> = HashMap::new();

    if has_private_node {
        let shares = PageShare::query()
            .filter(PageShare::page_id.is_in(&chain_ids))
            .get()
            .await?;
        for share in shares {
            shares_by_page.entry(share.page_id).or_default().push(share);
        }

        if shares_by_page
            .values()
            .flatten()
            .any(|s| s.subject_type == PageShareSubjectType::Group)
        {
            user_group_ids = GroupMember::query()
                .filter(GroupMember::user_id.eq(user.id))
                .pluck(GroupMember::group_id)
                .await?
                .into_iter()
                .collect();
        }

        let role_share_pages: Vec<u64> = shares_by_page
            .iter()
            .filter_map(|(pid, list)| {
                list.iter()
                    .any(|s| s.subject_type == PageShareSubjectType::ProjectRole)
                    .then_some(*pid)
            })
            .collect();
        if !role_share_pages.is_empty() {
            page_projects = crate::services::page_search::project_ids_for_pages(&role_share_pages).await?;
            for &pid in page_projects.values() {
                if !roles_by_project.contains_key(&pid)
                    && let Some(project) = Project::find(pid).await?
                {
                    roles_by_project.insert(pid, PagePolicy::project_role_ids(user, &project).await?);
                }
            }
        }
    }

    let mut ancestor_restricted = false;
    let mut ancestor_cap: Option<PageShareRole> = None;
    let mut restricted_ancestor: Option<RestrictedAncestorInfo> = None;
    let mut self_private_role: Option<PageShareRole> = None;

    for node in &chain {
        let node_id = node.id as u64;
        if node.access != PageAccess::Private.as_str() {
            continue;
        }

        let node_role = if node.owned_by_id as u64 == user.id {
            Some(PageShareRole::Editor)
        } else {
            let list = shares_by_page.get(&node_id).map(Vec::as_slice).unwrap_or(&[]);
            let project_roles = page_projects
                .get(&node_id)
                .and_then(|proj_id| roles_by_project.get(proj_id));
            best_share_role(user.id, list, &user_group_ids, project_roles)
        };

        let Some(role) = node_role else {
            return Ok(EffectivePageAccess::denied());
        };

        if node_id == page.id {
            self_private_role = Some(role);
        } else {
            ancestor_restricted = true;
            ancestor_cap = Some(match ancestor_cap {
                None => role,
                Some(prev) => prev.min(role),
            });
            restricted_ancestor = Some(RestrictedAncestorInfo {
                id: node_id,
                title: node.title.clone(),
                url: Some(if node.scope == "project" {
                    if let Some(proj_id) = page_projects.get(&node_id).copied() {
                        format!("/projects/{proj_id}/docs/{node_id}")
                    } else if let Some(pid) = target_space.as_ref().and_then(|s| s.project_id) {
                        format!("/projects/{pid}/docs/{node_id}")
                    } else {
                        format!("/docs/{node_id}")
                    }
                } else {
                    format!("/docs/{node_id}")
                }),
            });
        }
    }

    let cap_is_viewer = ancestor_cap == Some(PageShareRole::Viewer);

    let (
        can_create_edit_space,
        can_delete_space,
        can_restrict_space,
        can_export_space,
        can_comment_space,
        can_admin_space,
    ) = if let Some(guest_role) = guest_role_for_page {
        (
            guest_role.grants(DocsPermission::CreateEditPages),
            false,
            false,
            false,
            guest_role.grants(DocsPermission::CommentPages),
            false,
        )
    } else if let Some(ref space) = target_space {
        (
            has_space_permission(user, space, DocsPermission::CreateEditPages).await?,
            has_space_permission(user, space, DocsPermission::DeletePages).await?,
            has_space_permission(user, space, DocsPermission::RestrictPages).await?,
            has_space_permission(user, space, DocsPermission::ExportPages).await?,
            has_space_permission(user, space, DocsPermission::CommentPages).await?,
            has_space_permission(user, space, DocsPermission::AdminSpace).await?,
        )
    } else {
        legacy_space_permissions(user, page).await?
    };

    let is_owner = page.owned_by_id == user.id;
    let is_guest = guest_role_for_page.is_some();
    let editable = !cap_is_viewer
        && if let Some(guest_role) = guest_role_for_page {
            guest_role.grants(DocsPermission::CreateEditPages)
                && (page.access == PageAccess::Public || is_owner || self_private_role == Some(PageShareRole::Editor))
        } else {
            is_owner
                || self_private_role == Some(PageShareRole::Editor)
                || (page.access == PageAccess::Public && (can_create_edit_space || can_admin_space))
        };
    if page.is_draft_post() && !editable {
        return Ok(EffectivePageAccess::denied());
    }

    let restrictable = !is_guest
        && !cap_is_viewer
        && (is_owner || (page.access == PageAccess::Public && (can_restrict_space || can_admin_space)));

    let deletable = !is_guest
        && !cap_is_viewer
        && (is_owner || (page.access == PageAccess::Public && (can_delete_space || can_admin_space)));

    let exportable = !is_guest && (can_export_space || can_admin_space);
    let commentable = can_comment_space || can_admin_space;

    Ok(EffectivePageAccess {
        viewable: true,
        editable,
        deletable,
        restrictable,
        exportable,
        commentable,
        can_admin_space,
        ancestor_restricted,
        ancestor_cap,
        restricted_ancestor,
    })
}

/// Evaluates viewer access to a soft-deleted page, walking active and soft-deleted ancestors
/// (depth <= 64, cycle-guarded) and enforcing ViewSpace + Private/Share without Org Admin bypass.
pub async fn evaluate_trashed_page_access(user: &User, page: &Page) -> laravel::Result<EffectivePageAccess> {
    if !page.is_deleted() {
        return Ok(EffectivePageAccess::denied());
    }

    let Some(member) = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(page.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    else {
        return Ok(EffectivePageAccess::denied());
    };
    if member.role.is_guest() {
        return Ok(EffectivePageAccess::denied());
    }

    let chain = load_ancestor_chain(page.id).await?;
    if chain.is_empty() {
        return Ok(EffectivePageAccess::denied());
    }

    if let Some(top) = chain.first()
        && (top.depth >= MAX_ANCESTOR_DEPTH || top.parent_id.is_some())
    {
        return Ok(EffectivePageAccess::denied());
    }

    for node in &chain {
        if node.organization_id as u64 != page.organization_id {
            return Ok(EffectivePageAccess::denied());
        }
    }

    let chain_ids: Vec<u64> = chain.iter().map(|n| n.id as u64).collect();
    let target_space = page.resolve_space().await?;
    let mut checked_spaces: HashSet<u64> = HashSet::new();

    for node in &chain {
        if let Some(sid) = node.space_id.map(|id| id as u64) {
            if checked_spaces.insert(sid) {
                let Some(space) = PageSpace::find(sid).await? else {
                    return Ok(EffectivePageAccess::denied());
                };
                if !has_space_permission(user, &space, DocsPermission::ViewSpace).await? {
                    return Ok(EffectivePageAccess::denied());
                }
            }
        } else if node.id as u64 == page.id {
            if let Some(ref space) = target_space {
                if checked_spaces.insert(space.id)
                    && !has_space_permission(user, space, DocsPermission::ViewSpace).await?
                {
                    return Ok(EffectivePageAccess::denied());
                }
            } else if !legacy_can_view_space_without_row(user, page).await? {
                return Ok(EffectivePageAccess::denied());
            }
        } else if node.scope == "project" {
            let Some(proj_id) =
                crate::models::ProjectPage::first_where(crate::models::ProjectPage::page_id.eq(node.id as u64))
                    .await?
                    .map(|pp| pp.project_id)
            else {
                return Ok(EffectivePageAccess::denied());
            };
            let Some(project) = Project::find(proj_id).await? else {
                return Ok(EffectivePageAccess::denied());
            };
            if !PermissionService::can_project(user, &project, ProjectPermission::BrowseProjects).await? {
                return Ok(EffectivePageAccess::denied());
            }
        }
    }

    let has_private_node = chain.iter().any(|n| n.access == PageAccess::Private.as_str());
    let mut shares_by_page: HashMap<u64, Vec<PageShare>> = HashMap::new();
    let mut user_group_ids: HashSet<u64> = HashSet::new();
    let mut page_projects: HashMap<u64, u64> = HashMap::new();
    let mut roles_by_project: HashMap<u64, HashSet<u64>> = HashMap::new();

    if has_private_node {
        let shares = PageShare::query()
            .filter(PageShare::page_id.is_in(&chain_ids))
            .get()
            .await?;
        for share in shares {
            shares_by_page.entry(share.page_id).or_default().push(share);
        }

        if shares_by_page
            .values()
            .flatten()
            .any(|s| s.subject_type == PageShareSubjectType::Group)
        {
            user_group_ids = GroupMember::query()
                .filter(GroupMember::user_id.eq(user.id))
                .pluck(GroupMember::group_id)
                .await?
                .into_iter()
                .collect();
        }

        let role_share_pages: Vec<u64> = shares_by_page
            .iter()
            .filter_map(|(pid, list)| {
                list.iter()
                    .any(|s| s.subject_type == PageShareSubjectType::ProjectRole)
                    .then_some(*pid)
            })
            .collect();
        if !role_share_pages.is_empty() {
            page_projects = crate::services::page_search::project_ids_for_pages(&role_share_pages).await?;
            for &pid in page_projects.values() {
                if !roles_by_project.contains_key(&pid)
                    && let Some(project) = Project::find(pid).await?
                {
                    roles_by_project.insert(pid, PagePolicy::project_role_ids(user, &project).await?);
                }
            }
        }
    }

    let mut ancestor_restricted = false;
    let mut ancestor_cap: Option<PageShareRole> = None;
    let mut self_private_role: Option<PageShareRole> = None;

    for node in &chain {
        let node_id = node.id as u64;
        if node.access != PageAccess::Private.as_str() {
            continue;
        }

        let node_role = if node.owned_by_id as u64 == user.id {
            Some(PageShareRole::Editor)
        } else {
            let list = shares_by_page.get(&node_id).map(Vec::as_slice).unwrap_or(&[]);
            let project_roles = page_projects
                .get(&node_id)
                .and_then(|proj_id| roles_by_project.get(proj_id));
            best_share_role(user.id, list, &user_group_ids, project_roles)
        };

        let Some(role) = node_role else {
            return Ok(EffectivePageAccess::denied());
        };

        if node_id == page.id {
            self_private_role = Some(role);
        } else {
            ancestor_restricted = true;
            ancestor_cap = Some(match ancestor_cap {
                None => role,
                Some(prev) => prev.min(role),
            });
        }
    }

    if page.is_draft_post() {
        let could_edit = page.owned_by_id == user.id
            || self_private_role == Some(PageShareRole::Editor)
            || (page.access == PageAccess::Public
                && match &target_space {
                    Some(space) => {
                        has_space_permission(user, space, DocsPermission::CreateEditPages).await?
                            || has_space_permission(user, space, DocsPermission::AdminSpace).await?
                    }
                    None => legacy_space_permissions(user, page).await?.0,
                });
        if !could_edit || ancestor_cap == Some(PageShareRole::Viewer) {
            return Ok(EffectivePageAccess::denied());
        }
    }

    Ok(EffectivePageAccess {
        viewable: true,
        editable: false,
        deletable: false,
        restrictable: false,
        exportable: false,
        commentable: false,
        can_admin_space: false,
        ancestor_restricted,
        ancestor_cap,
        restricted_ancestor: None,
    })
}

/// The organization's blog drafts that are hidden from this person, for queries that find pages
/// without judging each one. The answer comes from [`evaluate_page_access`].
pub async fn hidden_draft_ids(user: &User, organization_id: u64) -> laravel::Result<HashSet<u64>> {
    let drafts = Page::query()
        .filter(
            Page::organization_id.eq(organization_id)
                & Page::content_type.eq(PageContentType::BlogPost)
                & Page::published_at.is_null()
                & Page::deleted_at.is_null()
                & Page::owned_by_id.ne(user.id),
        )
        .get()
        .await?;
    if drafts.is_empty() {
        return Ok(HashSet::new());
    }
    let is_guest = PagePolicy::membership(user, organization_id)
        .await?
        .is_some_and(|member| member.role.is_guest());

    // For a member, every open top-level post of a space has the same answer.
    let mut by_space: HashMap<u64, bool> = HashMap::new();
    let mut hidden = HashSet::new();
    for draft in drafts {
        let shared_answer = draft
            .space_id
            .filter(|_| !is_guest && draft.access == PageAccess::Public && draft.parent_id.is_none());
        let viewable = match shared_answer.and_then(|space_id| by_space.get(&space_id)) {
            Some(viewable) => *viewable,
            None => {
                let viewable = evaluate_page_access(user, &draft).await?.viewable;
                if let Some(space_id) = shared_answer {
                    by_space.insert(space_id, viewable);
                }
                viewable
            }
        };
        if !viewable {
            hidden.insert(draft.id);
        }
    }
    Ok(hidden)
}

/// Returns true if `page_id` or any of its ancestors (up to depth 64) is Private or cyclic.
pub async fn has_private_ancestor(page_id: u64) -> laravel::Result<bool> {
    let chain = load_ancestor_chain(page_id).await?;
    if chain.is_empty() {
        return Ok(false);
    }
    if let Some(top) = chain.first()
        && (top.depth >= MAX_ANCESTOR_DEPTH || top.parent_id.is_some())
    {
        return Ok(true);
    }
    Ok(chain.iter().any(|n| n.access == PageAccess::Private.as_str()))
}

fn best_share_role(
    user_id: u64,
    shares: &[PageShare],
    user_group_ids: &HashSet<u64>,
    project_roles: Option<&HashSet<u64>>,
) -> Option<PageShareRole> {
    let mut best: Option<PageShareRole> = None;
    for share in shares {
        let matched = match share.subject_type {
            PageShareSubjectType::User => share.subject_id == user_id,
            PageShareSubjectType::Group => user_group_ids.contains(&share.subject_id),
            PageShareSubjectType::ProjectRole => project_roles.is_some_and(|roles| roles.contains(&share.subject_id)),
        };
        if matched {
            best = Some(match best {
                None => share.role,
                Some(prev) => prev.max(share.role),
            });
        }
    }
    best
}

async fn load_ancestor_chain(page_id: u64) -> laravel::Result<Vec<ChainNodeRow>> {
    let pid = page_id as i64;
    db::query!(
        "WITH RECURSIVE chain AS (
             SELECT id, parent_id, organization_id, space_id, owned_by_id, title, access, scope,
                    deleted_at, 0 AS depth, ARRAY[id] AS path
             FROM pages
             WHERE id = {pid}
             UNION ALL
             SELECT p.id, p.parent_id, p.organization_id, p.space_id, p.owned_by_id, p.title, p.access, p.scope,
                    p.deleted_at, c.depth + 1, c.path || p.id
             FROM pages p
             INNER JOIN chain c ON p.id = c.parent_id
             WHERE c.depth < 64
               AND NOT (p.id = ANY(c.path))
         )
         SELECT id, parent_id, organization_id, space_id, owned_by_id, title, access, scope, deleted_at, depth
         FROM chain
         ORDER BY depth DESC"
    )
    .select_as::<ChainNodeRow>()
    .await
}

async fn legacy_can_view_space_without_row(user: &User, page: &Page) -> laravel::Result<bool> {
    if page.scope == PageScope::Workspace {
        return Ok(true);
    }
    let Some(project) = page.project().await? else {
        return Ok(false);
    };
    PermissionService::can_project(user, &project, ProjectPermission::BrowseProjects).await
}

async fn legacy_space_permissions(user: &User, page: &Page) -> laravel::Result<(bool, bool, bool, bool, bool, bool)> {
    if page.scope == PageScope::Workspace {
        let is_admin = PagePolicy::is_org_admin(user, page.organization_id).await?;
        return Ok((true, is_admin, is_admin, true, true, is_admin));
    }
    let Some(project) = page.project().await? else {
        return Ok((false, false, false, false, false, false));
    };
    let can_edit = PermissionService::can_project(user, &project, ProjectPermission::EditIssues).await?
        || PermissionService::can_project(user, &project, ProjectPermission::CreateIssues).await?;
    let is_admin = PermissionService::can_project(user, &project, ProjectPermission::AdministerProjects).await?;
    Ok((can_edit || is_admin, is_admin, is_admin, true, true, is_admin))
}

/// Returns `(page_id, has_restricted_ancestor)` for all visible non-blog pages in `space`,
/// enforcing space permissions, soft-deleted ancestor fail-closed, inherited Private/Share rules,
/// and page-scoped Guest restrictions.
pub async fn visible_tree_page_ids_in_space(
    user: &User,
    space: &PageSpace,
    include_archived: bool,
) -> laravel::Result<HashMap<u64, bool>> {
    let Some(member) = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(space.organization_id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    else {
        return Ok(HashMap::new());
    };

    if !has_space_permission(user, space, DocsPermission::ViewSpace).await? {
        return Ok(HashMap::new());
    }

    let mut guest_allow_whole_space = true;
    let mut guest_scoped_page_ids: Vec<i64> = Vec::new();
    if member.role.is_guest() {
        let now: Timestamp = laravel::now().into();
        let memberships = SpaceGuestMembership::query()
            .filter(
                SpaceGuestMembership::space_id.eq(space.id)
                    & SpaceGuestMembership::user_id.eq(user.id)
                    & (SpaceGuestMembership::expires_at.is_null() | SpaceGuestMembership::expires_at.gt(now)),
            )
            .get()
            .await?;
        if memberships.is_empty() {
            return Ok(HashMap::new());
        }
        guest_allow_whole_space = memberships.iter().any(|gm| gm.page_id.is_none());
        guest_scoped_page_ids = memberships
            .iter()
            .filter_map(|gm| gm.page_id.map(|id| id as i64))
            .collect();
    }

    let oid = space.organization_id as i64;
    let sid = space.id as i64;
    let uid = user.id as i64;
    let is_default_workspace = space.is_default && space.kind == PageSpaceKind::Workspace;
    let is_project_space = space.project_id.is_some();
    let project_id_i64 = space.project_id.unwrap_or(0) as i64;

    let mut group_ids: Vec<i64> = GroupMember::query()
        .filter(GroupMember::user_id.eq(user.id))
        .pluck(GroupMember::group_id)
        .await?
        .into_iter()
        .map(|id| id as i64)
        .collect();
    if group_ids.is_empty() {
        group_ids.push(-1);
    }

    let mut project_role_ids: Vec<i64> = if let Some(pid) = space.project_id {
        if let Some(project) = Project::find(pid).await? {
            PagePolicy::project_role_ids(user, &project)
                .await?
                .into_iter()
                .map(|id| id as i64)
                .collect()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    if project_role_ids.is_empty() {
        project_role_ids.push(-1);
    }

    if guest_scoped_page_ids.is_empty() {
        guest_scoped_page_ids.push(-1);
    }

    let rows = db::query!(
        "WITH RECURSIVE tree AS (
             SELECT p.id,
                    p.access,
                    FALSE AS has_restricted_ancestor,
                    0 AS depth,
                    ARRAY[p.id] AS path
             FROM pages p
             WHERE p.organization_id = {oid}
               AND p.parent_id IS NULL
               AND p.deleted_at IS NULL
               AND p.moved_to_page_id IS NULL
               AND p.content_type <> 'blog_post'
               AND ({include_archived}::boolean OR p.archived_at IS NULL)
               AND (
                   p.space_id = {sid}
                   OR ({is_default_workspace}::boolean AND p.space_id IS NULL AND p.scope = 'workspace')
                   OR ({is_project_space}::boolean AND p.space_id IS NULL AND p.scope = 'project' AND EXISTS (
                       SELECT 1 FROM project_pages pp WHERE pp.page_id = p.id AND pp.project_id = {project_id_i64}
                   ))
               )
               AND (
                   p.access = 'public'
                   OR p.owned_by_id = {uid}
                   OR EXISTS (
                       SELECT 1 FROM page_shares ps
                       WHERE ps.page_id = p.id
                         AND (
                             (ps.subject_type = 'user' AND ps.subject_id = {uid})
                             OR (ps.subject_type = 'group' AND ps.subject_id IN ({...group_ids}))
                             OR (ps.subject_type = 'project_role' AND ps.subject_id IN ({...project_role_ids}))
                         )
                   )
               )
             UNION ALL
             SELECT c.id,
                    c.access,
                    (t.has_restricted_ancestor OR t.access = 'private') AS has_restricted_ancestor,
                    t.depth + 1 AS depth,
                    t.path || c.id AS path
             FROM pages c
             INNER JOIN tree t ON c.parent_id = t.id
             WHERE c.organization_id = {oid}
               AND c.deleted_at IS NULL
               AND c.moved_to_page_id IS NULL
               AND c.content_type <> 'blog_post'
               AND ({include_archived}::boolean OR c.archived_at IS NULL)
               AND t.depth < 64
               AND NOT (c.id = ANY(t.path))
               AND (
                   c.space_id = {sid}
                   OR ({is_default_workspace}::boolean AND c.space_id IS NULL AND c.scope = 'workspace')
                   OR ({is_project_space}::boolean AND c.space_id IS NULL AND c.scope = 'project' AND EXISTS (
                       SELECT 1 FROM project_pages pp WHERE pp.page_id = c.id AND pp.project_id = {project_id_i64}
                   ))
               )
               AND (
                   c.access = 'public'
                   OR c.owned_by_id = {uid}
                   OR EXISTS (
                       SELECT 1 FROM page_shares ps
                       WHERE ps.page_id = c.id
                         AND (
                             (ps.subject_type = 'user' AND ps.subject_id = {uid})
                             OR (ps.subject_type = 'group' AND ps.subject_id IN ({...group_ids}))
                             OR (ps.subject_type = 'project_role' AND ps.subject_id IN ({...project_role_ids}))
                         )
                   )
               )
         )
         SELECT id, has_restricted_ancestor
         FROM tree
         WHERE {guest_allow_whole_space}::boolean
            OR EXISTS (SELECT 1 FROM unnest(path) AS pid WHERE pid IN ({...guest_scoped_page_ids}))"
    )
    .select_as::<VisibleTreeRow>()
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| (r.id as u64, r.has_restricted_ancestor))
        .collect())
}

pub async fn is_site_admin(user_id: u64, organization_id: u64) -> laravel::Result<bool> {
    let Some(admins) =
        Group::first_where(Group::organization_id.eq(organization_id) & Group::slug.eq("site-admins")).await?
    else {
        return Ok(false);
    };
    GroupMember::query()
        .filter(GroupMember::group_id.eq(admins.id) & GroupMember::user_id.eq(user_id))
        .exists()
        .await
}
