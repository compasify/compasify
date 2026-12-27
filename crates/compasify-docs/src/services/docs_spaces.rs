use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Validate, invalid};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::models::{
    DocsPermission, Group, OrgRole, OrganizationMember, Page, PageContentType, PageScope, PageSpace, PageSpaceKind,
    PageSpacePolicy, Project, ProjectRole, SpacePermission, SpacePermissionSubjectType, User,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::{docs_permissions, tiptap};

/// Docs and designs that belong to no project.
const GENERAL_KEY: &str = "GENERAL";
const GENERAL_NAME: &str = "General";

#[derive(db::FromRow)]
struct IdRow {
    id: i64,
}

#[derive(db::FromRow)]
struct KeyRow {
    lower_key: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct UpdateSpaceParams {
    pub description: Option<Option<String>>,
    pub icon_emoji: Option<Option<String>>,
    pub cover_color: Option<Option<String>>,
    pub home_page_id: Option<Option<u64>>,
    pub sidebar_links: Option<Value>,
    pub settings: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Validate)]
pub struct SpacePermissionGrantInput {
    pub subject_type: String,
    pub subject_id: u64,
    pub permission: String,
}

pub async fn ensure_default_workspace_space(organization_id: u64, actor_id: u64) -> laravel::Result<PageSpace> {
    if let Some(existing) = PageSpace::query()
        .filter(
            PageSpace::organization_id.eq(organization_id)
                & PageSpace::kind.eq(PageSpaceKind::Workspace)
                & PageSpace::is_default.eq(true),
        )
        .order_by(PageSpace::id.asc())
        .first()
        .await?
    {
        return Ok(existing);
    }

    let used = existing_lower_keys(organization_id).await?;
    let key = pick_unique_key(&used, GENERAL_KEY, &["GENERAL-DOCS"]);

    let space = db::transaction(async |_| {
        if let Some(existing) = PageSpace::query()
            .filter(
                PageSpace::organization_id.eq(organization_id)
                    & PageSpace::kind.eq(PageSpaceKind::Workspace)
                    & PageSpace::is_default.eq(true),
            )
            .order_by(PageSpace::id.asc())
            .first()
            .await?
        {
            return Ok(existing);
        }

        let space = create!(PageSpace {
            organization_id,
            key: &key,
            name: GENERAL_NAME,
            kind: PageSpaceKind::Workspace,
            is_default: true,
            sidebar_links: json!([]),
            settings: json!({}),
            created_by_id: actor_id,
        })
        .await?;

        seed_default_workspace_permissions(&space, Some(actor_id)).await?;
        Ok(space)
    })
    .await?;

    Ok(space)
}

pub async fn ensure_project_space(project: &Project, actor_id: u64) -> laravel::Result<PageSpace> {
    project_space(project, Some(actor_id)).await
}

async fn project_space(project: &Project, actor_id: Option<u64>) -> laravel::Result<PageSpace> {
    if let Some(existing) = PageSpace::first_where(PageSpace::project_id.eq(project.id)).await? {
        return Ok(existing);
    }

    let organization_id = project.organization_id;
    let used = existing_lower_keys(organization_id).await?;
    let base = normalize_space_key_candidate(&project.key);
    let proj_suffix = with_suffix(&base, "-PROJ", 32);
    let id_suffix = with_suffix(&base, &format!("-{}", project.id), 32);
    let key = pick_unique_key(&used, &base, &[&proj_suffix, &id_suffix]);
    let name = truncate_chars(&project.name, 160);
    let pid_i64 = project.id as i64;
    let oid_i64 = organization_id as i64;
    let actor_i64 = actor_id.map(|id| id as i64);

    let space = db::transaction(async |_| {
        if let Some(existing) = PageSpace::first_where(PageSpace::project_id.eq(project.id)).await? {
            return Ok(existing);
        }

        let inserted = db::query!(
            "INSERT INTO page_spaces
                (organization_id, key, name, kind, project_id, is_default, sidebar_links, settings, created_by_id, created_at, updated_at)
             VALUES ({oid_i64}, {key}, {name}, 'project', {pid_i64}, TRUE, '[]'::jsonb, '{{}}'::jsonb, {actor_i64}::bigint, NOW(), NOW())
             ON CONFLICT (project_id) WHERE project_id IS NOT NULL DO NOTHING
             RETURNING id"
        )
        .select_one_as::<IdRow>()
        .await?;

        let space = match inserted {
            Some(ref row) => PageSpace::find_or_fail(row.id as u64).await?,
            None => PageSpace::first_where(PageSpace::project_id.eq(project.id))
                .await?
                .or_abort(500)?,
        };

        if inserted.is_some() {
            seed_default_project_permissions(&space, actor_id).await?;
        }
        Ok(space)
    })
    .await?;

    Ok(space)
}

/// The key people know a place by: the project's current key, or `GENERAL`.
pub async fn shown_key(space: &PageSpace) -> laravel::Result<String> {
    let project = match space.project_id {
        Some(id) => Project::find(id).await?,
        None => None,
    };
    Ok(project.map_or_else(|| space.key.clone(), |project| project.key))
}

/// The place a project keeps its docs and designs in, by project key or ID, or the shared one by `GENERAL`.
pub async fn resolve_space(organization_id: u64, key_or_id: &str) -> laravel::Result<Option<PageSpace>> {
    let wanted = key_or_id.trim();
    if wanted.is_empty() {
        return Ok(None);
    }

    let project = match wanted.parse::<u64>() {
        Ok(id) => Project::first_where(Project::id.eq(id) & Project::organization_id.eq(organization_id)).await?,
        Err(_) => {
            Project::first_where(
                Project::key.eq(wanted.to_ascii_uppercase()) & Project::organization_id.eq(organization_id),
            )
            .await?
        }
    };
    if let Some(project) = project {
        return project_space(&project, project.lead_id).await.map(Some);
    }

    let oid = organization_id as i64;
    let lower = wanted.to_ascii_lowercase();
    let row = db::query!("SELECT id FROM page_spaces WHERE organization_id = {oid} AND lower(key) = {lower} LIMIT 1")
        .select_one_as::<IdRow>()
        .await?;
    match row {
        Some(row) => PageSpace::find(row.id as u64).await,
        None => Ok(None),
    }
}

pub async fn update_space(
    actor: &User,
    space: &mut PageSpace,
    params: UpdateSpaceParams,
    request: Option<&Request>,
) -> laravel::Result<PageSpace> {
    actor.authorize(PageSpacePolicy::update, space).await?;

    if let Some(desc) = params.description {
        let clean = desc.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty());
        update!(space {
            description: clean.as_deref(),
        })
        .await?;
    }

    if let Some(icon) = params.icon_emoji {
        let clean = icon
            .map(|s| s.trim().chars().take(64).collect::<String>())
            .filter(|s| !s.is_empty());
        update!(space {
            icon_emoji: clean.as_deref(),
        })
        .await?;
    }

    if let Some(color) = params.cover_color {
        let clean = color
            .map(|s| s.trim().chars().take(32).collect::<String>())
            .filter(|s| !s.is_empty());
        update!(space {
            cover_color: clean.as_deref(),
        })
        .await?;
    }

    if let Some(home_opt) = params.home_page_id {
        if let Some(home_id) = home_opt {
            let Some(page) = Page::find(home_id).await? else {
                invalid!(home_page_id => "Selected home page does not exist.");
            };
            if page.organization_id != space.organization_id
                || page.is_deleted()
                || page.content_type != PageContentType::Page
            {
                invalid!(home_page_id => "Selected home page does not belong to this project.");
            }
            let page_space = page.resolve_space().await?;
            if page_space.as_ref().map(|s| s.id) != Some(space.id) {
                invalid!(home_page_id => "Selected home page does not belong to this project.");
            }
        }
        update!(space { home_page_id: home_opt }).await?;
    }

    if let Some(raw_links) = params.sidebar_links {
        let links = sanitize_sidebar_links(&raw_links)?;
        update!(space { sidebar_links: links }).await?;
    }

    if let Some(raw_settings) = params.settings {
        let merged = sanitize_space_settings(&space.settings, &raw_settings)?;
        update!(space { settings: merged }).await?;
    }

    record_audit(
        request,
        space.organization_id,
        actor.id,
        "space.updated",
        Some("page_space"),
        Some(space.id),
        format!("Updated docs settings of {} ({})", space.name, space.key),
        json!({
            "key": space.key,
            "name": space.name,
            "home_page_id": space.home_page_id,
        }),
    )
    .await?;

    Ok(space.clone())
}

pub async fn list_visible_spaces(
    user: &User,
    organization_id: u64,
    include_archived: bool,
) -> laravel::Result<Vec<PageSpace>> {
    add_missing_project_spaces(organization_id).await?;
    let mut query = PageSpace::query().filter(PageSpace::organization_id.eq(organization_id));
    if !include_archived {
        query = query.filter(PageSpace::archived_at.is_null());
    }
    let mut visible = Vec::new();
    for space in query.order_by(PageSpace::name.asc()).get().await? {
        if PageSpacePolicy::has_permission(user, &space, DocsPermission::ViewSpace).await? {
            visible.push(space);
        }
    }
    visible.sort_by_key(|space| space.project_id.is_some());
    Ok(visible)
}

/// A project gets its place when someone first needs it, and lists have to show it before that.
async fn add_missing_project_spaces(organization_id: u64) -> laravel::Result<()> {
    let oid = organization_id as i64;
    let missing = db::query!(
        "SELECT p.id FROM projects p
         LEFT JOIN page_spaces s ON s.project_id = p.id
         WHERE p.organization_id = {oid} AND p.archived_at IS NULL AND s.id IS NULL
         ORDER BY p.id"
    )
    .select_as::<IdRow>()
    .await?;
    for row in missing {
        let project = Project::find_or_fail(row.id as u64).await?;
        project_space(&project, project.lead_id).await?;
    }
    Ok(())
}

pub async fn space_dtos(spaces: &[PageSpace]) -> laravel::Result<Vec<Value>> {
    let ids: Vec<u64> = spaces.iter().filter_map(|space| space.project_id).collect();
    let projects: HashMap<u64, Project> = if ids.is_empty() {
        HashMap::new()
    } else {
        Project::find_many(ids)
            .await?
            .into_iter()
            .map(|project| (project.id, project))
            .collect()
    };
    Ok(spaces
        .iter()
        .map(|space| space_dto(space, space.project_id.and_then(|id| projects.get(&id))))
        .collect())
}

/// The newest published posts, up to `limit`, after the drafts this person may see. Drafts
/// are listed nowhere else, so they have a limit of their own and never push published posts out.
pub async fn space_blog_posts(user: &User, space: &PageSpace, limit: usize) -> laravel::Result<Vec<Value>> {
    let limit = limit.clamp(1, 100);
    let live_posts = || {
        Page::query()
            .filter(
                Page::organization_id.eq(space.organization_id)
                    & Page::space_id.eq(space.id)
                    & Page::content_type.eq(PageContentType::BlogPost)
                    & Page::deleted_at.is_null()
                    & Page::archived_at.is_null()
                    & Page::moved_to_page_id.is_null(),
            )
            .order_by(Page::published_at.desc())
            .order_by(Page::created_at.desc())
            .order_by(Page::id.desc())
            .limit((limit * 2) as u64)
    };

    let mut author_ids = HashSet::new();
    let mut visible = Vec::new();
    for posts in [
        live_posts().filter(Page::published_at.is_null()),
        live_posts().filter(Page::published_at.is_not_null()),
    ] {
        let mut taken = 0;
        for post in posts.get().await? {
            if taken == limit {
                break;
            }
            if docs_permissions::can_view_page(user, &post).await? {
                author_ids.insert(post.owned_by_id);
                visible.push(post);
                taken += 1;
            }
        }
    }

    let authors: HashMap<u64, User> = if author_ids.is_empty() {
        HashMap::new()
    } else {
        User::find_many(author_ids.into_iter().collect::<Vec<_>>())
            .await?
            .into_iter()
            .map(|u| (u.id, u))
            .collect()
    };

    let member = crate::models::PagePolicy::membership(user, space.organization_id).await?;
    let is_guest = member.is_some_and(|m| m.role.is_guest());

    Ok(visible
        .into_iter()
        .map(|post| {
            let excerpt = post
                .content_stripped
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(240).collect::<String>());
            let author_json = authors.get(&post.owned_by_id).map(|u| {
                if is_guest {
                    json!({
                        "id": u.id,
                        "name": u.name,
                        "avatar_url": u.avatar_url(),
                    })
                } else {
                    json!(u.to_summary())
                }
            });
            json!({
                "id": post.id,
                "parent_id": post.parent_id,
                "space_id": post.space_id,
                "title": post.title,
                "icon_emoji": post.icon_emoji,
                "access": post.access,
                "content_type": post.content_type,
                "published_at": post.published_at,
                "approval_status": post.approval_status,
                "verification_status": post.verification_status,
                "is_locked": post.is_locked,
                "archived_at": post.archived_at,
                "sort_order": post.sort_order,
                "owned_by_id": post.owned_by_id,
                "author": author_json,
                "excerpt": excerpt,
                "is_favorite": false,
                "updated_at": post.updated_at,
                "url": post.url_for(space.project_id),
            })
        })
        .collect())
}

pub async fn list_space_permissions(space: &PageSpace) -> laravel::Result<Vec<Value>> {
    let rows = SpacePermission::query()
        .filter(SpacePermission::space_id.eq(space.id))
        .order_by(SpacePermission::subject_type.asc())
        .order_by(SpacePermission::subject_id.asc())
        .order_by(SpacePermission::permission.asc())
        .get()
        .await?;

    let mut user_ids = HashSet::new();
    let mut group_ids = HashSet::new();
    let mut role_ids = HashSet::new();
    for row in &rows {
        match row.subject_type {
            SpacePermissionSubjectType::User => {
                user_ids.insert(row.subject_id);
            }
            SpacePermissionSubjectType::Group => {
                group_ids.insert(row.subject_id);
            }
            SpacePermissionSubjectType::ProjectRole => {
                role_ids.insert(row.subject_id);
            }
            SpacePermissionSubjectType::OrgMembers => {}
        }
    }

    let users: HashMap<u64, String> = if user_ids.is_empty() {
        HashMap::new()
    } else {
        User::find_many(user_ids.into_iter().collect::<Vec<_>>())
            .await?
            .into_iter()
            .map(|u| (u.id, u.name))
            .collect()
    };
    let groups: HashMap<u64, String> = if group_ids.is_empty() {
        HashMap::new()
    } else {
        Group::find_many(group_ids.into_iter().collect::<Vec<_>>())
            .await?
            .into_iter()
            .map(|g| (g.id, g.name))
            .collect()
    };
    let roles: HashMap<u64, String> = if role_ids.is_empty() {
        HashMap::new()
    } else {
        ProjectRole::find_many(role_ids.into_iter().collect::<Vec<_>>())
            .await?
            .into_iter()
            .map(|r| (r.id, r.name))
            .collect()
    };

    Ok(rows
        .into_iter()
        .map(|row| {
            let label = match row.subject_type {
                SpacePermissionSubjectType::User => users.get(&row.subject_id).cloned(),
                SpacePermissionSubjectType::Group => groups.get(&row.subject_id).cloned(),
                SpacePermissionSubjectType::ProjectRole => roles.get(&row.subject_id).cloned(),
                SpacePermissionSubjectType::OrgMembers => Some("Organization Members".to_owned()),
            };
            json!({
                "id": row.id,
                "subject_type": row.subject_type,
                "subject_id": row.subject_id,
                "label": label,
                "permission": row.permission,
            })
        })
        .collect())
}

pub async fn replace_space_permissions(
    actor: &User,
    space: &PageSpace,
    grants: Vec<SpacePermissionGrantInput>,
    request: Option<&Request>,
) -> laravel::Result<Vec<Value>> {
    actor.authorize(PageSpacePolicy::manage_permissions, space).await?;

    let mut validated: Vec<(SpacePermissionSubjectType, u64, DocsPermission)> = Vec::with_capacity(grants.len());
    let mut seen = HashSet::new();

    for grant in &grants {
        let permission = parse_docs_permission(&grant.permission)?;
        let (subject_type, subject_id) = match grant.subject_type.trim() {
            "org_members" => (SpacePermissionSubjectType::OrgMembers, 0_u64),
            "user" => {
                let member = OrganizationMember::first_where(
                    OrganizationMember::organization_id.eq(space.organization_id)
                        & OrganizationMember::user_id.eq(grant.subject_id),
                )
                .await?;
                let Some(member) = member else {
                    invalid!(grants => "All granted users must belong to this organization.");
                };
                if member.role == OrgRole::Guest {
                    invalid!(grants => "External guests are managed in the Guests tab.");
                }
                (SpacePermissionSubjectType::User, grant.subject_id)
            }
            "group" => {
                let exists = Group::query()
                    .filter(Group::id.eq(grant.subject_id) & Group::organization_id.eq(space.organization_id))
                    .exists()
                    .await?;
                if !exists {
                    invalid!(grants => "One or more selected groups do not belong to this organization.");
                }
                (SpacePermissionSubjectType::Group, grant.subject_id)
            }
            "project_role" => {
                if space.project_id.is_none() {
                    invalid!(grants => "Project roles can only be used in a project.");
                }
                let exists = ProjectRole::query()
                    .filter(
                        ProjectRole::id.eq(grant.subject_id) & ProjectRole::organization_id.eq(space.organization_id),
                    )
                    .exists()
                    .await?;
                if !exists {
                    invalid!(grants => "One or more selected project roles do not belong to this organization.");
                }
                (SpacePermissionSubjectType::ProjectRole, grant.subject_id)
            }
            _ => invalid!(grants => "Subject type must be user, group, project_role, or org_members."),
        };

        if seen.insert((subject_type, subject_id, permission)) {
            validated.push((subject_type, subject_id, permission));
        }
    }

    let sid = space.id as i64;
    let oid = space.organization_id;
    let actor_id = actor.id;
    db::transaction(async |_| {
        db::query!("DELETE FROM space_permissions WHERE space_id = {sid}")
            .delete()
            .await?;

        for &(subject_type, subject_id, permission) in &validated {
            create!(SpacePermission {
                organization_id: oid,
                space_id: space.id,
                subject_type,
                subject_id,
                permission,
                created_by_id: Some(actor_id),
            })
            .await?;
        }
        Ok(())
    })
    .await?;

    record_audit(
        request,
        space.organization_id,
        actor.id,
        "space.permissions_updated",
        Some("page_space"),
        Some(space.id),
        format!("Updated docs permissions of {} ({})", space.name, space.key),
        json!({ "grant_count": validated.len() }),
    )
    .await?;

    list_space_permissions(space).await
}

pub async fn viewer_space_permissions(user: &User, space: &PageSpace) -> laravel::Result<Vec<DocsPermission>> {
    let mut granted = Vec::new();
    for &perm in DocsPermission::ALL {
        if PageSpacePolicy::has_permission(user, space, perm).await? {
            granted.push(perm);
        }
    }
    Ok(granted)
}

pub fn space_dto(space: &PageSpace, project: Option<&Project>) -> Value {
    let scope = if space.project_id.is_some() {
        PageScope::Project
    } else {
        PageScope::Workspace
    };
    let project_summary = project.map(|p| {
        json!({
            "id": p.id,
            "key": p.key,
            "name": p.name,
            "avatar_color": p.avatar_color,
            "avatar_url": p.avatar_url(),
        })
    });
    let url = match space.project_id {
        Some(pid) => format!("/projects/{pid}/docs"),
        None => "/docs".to_owned(),
    };
    json!({
        "id": space.id,
        "organization_id": space.organization_id,
        "key": project.map_or(space.key.as_str(), |project| project.key.as_str()),
        "name": project.map_or(space.name.as_str(), |project| project.name.as_str()),
        "description": space.description,
        "kind": space.kind,
        "scope": scope,
        "project_id": space.project_id,
        "project": project_summary,
        "home_page_id": space.home_page_id,
        "icon_emoji": space.icon_emoji,
        "cover_color": space.cover_color,
        "is_default": space.is_default,
        "sidebar_links": space.sidebar_links,
        "settings": space.settings,
        "archived_at": space.archived_at,
        "created_at": space.created_at,
        "updated_at": space.updated_at,
        "url": url,
    })
}

async fn seed_default_workspace_permissions(space: &PageSpace, actor_id: Option<u64>) -> laravel::Result<()> {
    for perm in [
        DocsPermission::ViewSpace,
        DocsPermission::CreateEditPages,
        DocsPermission::ExportPages,
        DocsPermission::CommentPages,
    ] {
        insert_permission_ignore_conflict(
            space.organization_id,
            space.id,
            SpacePermissionSubjectType::OrgMembers,
            0,
            perm,
            actor_id,
        )
        .await?;
    }

    if let Some(admins) =
        Group::first_where(Group::organization_id.eq(space.organization_id) & Group::slug.eq("site-admins")).await?
    {
        for &perm in DocsPermission::ALL {
            insert_permission_ignore_conflict(
                space.organization_id,
                space.id,
                SpacePermissionSubjectType::Group,
                admins.id,
                perm,
                actor_id,
            )
            .await?;
        }
    }
    Ok(())
}

async fn seed_default_project_permissions(space: &PageSpace, actor_id: Option<u64>) -> laravel::Result<()> {
    let roles = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(space.organization_id))
        .get()
        .await?;

    for role in roles {
        let perms: &[DocsPermission] = match role.name.trim().to_ascii_lowercase().as_str() {
            "administrators" => DocsPermission::ALL,
            "developers" => &[
                DocsPermission::ViewSpace,
                DocsPermission::CreateEditPages,
                DocsPermission::ExportPages,
                DocsPermission::CommentPages,
            ],
            "viewers" => &[
                DocsPermission::ViewSpace,
                DocsPermission::ExportPages,
                DocsPermission::CommentPages,
            ],
            _ => continue,
        };
        for &perm in perms {
            insert_permission_ignore_conflict(
                space.organization_id,
                space.id,
                SpacePermissionSubjectType::ProjectRole,
                role.id,
                perm,
                actor_id,
            )
            .await?;
        }
    }
    Ok(())
}

async fn insert_permission_ignore_conflict(
    organization_id: u64,
    space_id: u64,
    subject_type: SpacePermissionSubjectType,
    subject_id: u64,
    permission: DocsPermission,
    created_by_id: Option<u64>,
) -> laravel::Result<()> {
    let oid = organization_id as i64;
    let sid = space_id as i64;
    let st = subject_type.as_str();
    let sub_id = subject_id as i64;
    let perm = permission.as_str();
    let actor = created_by_id.map(|id| id as i64);

    db::query!(
        "INSERT INTO space_permissions
            (organization_id, space_id, subject_type, subject_id, permission, created_by_id, created_at, updated_at)
         VALUES ({oid}, {sid}, {st}, {sub_id}, {perm}, {actor}::bigint, NOW(), NOW())
         ON CONFLICT (space_id, subject_type, subject_id, permission) DO NOTHING"
    )
    .insert()
    .await?;
    Ok(())
}

async fn existing_lower_keys(organization_id: u64) -> laravel::Result<HashSet<String>> {
    let oid = organization_id as i64;
    let rows = db::query!("SELECT lower(key) AS lower_key FROM page_spaces WHERE organization_id = {oid}")
        .select_as::<KeyRow>()
        .await?;
    Ok(rows.into_iter().map(|r| r.lower_key).collect())
}

fn normalize_space_key_candidate(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().to_ascii_uppercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('-');
        }
        if out.len() >= 32 {
            break;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '_').to_owned();
    if trimmed.len() < 2 { "PROJ".to_owned() } else { trimmed }
}

fn with_suffix(base: &str, suffix: &str, max_len: usize) -> String {
    let max_base = max_len.saturating_sub(suffix.len());
    let prefix: String = base.chars().take(max_base).collect();
    format!("{prefix}{suffix}")
}

fn pick_unique_key(used: &HashSet<String>, primary: &str, fallbacks: &[&str]) -> String {
    let primary_trimmed = truncate_chars(primary, 32);
    if !used.contains(&primary_trimmed.to_ascii_lowercase()) {
        return primary_trimmed;
    }
    for candidate in fallbacks {
        let trimmed = truncate_chars(candidate, 32);
        if !used.contains(&trimmed.to_ascii_lowercase()) {
            return trimmed;
        }
    }
    let mut counter = 2usize;
    loop {
        let candidate = with_suffix(&primary_trimmed, &format!("-{counter}"), 32);
        if !used.contains(&candidate.to_ascii_lowercase()) {
            return candidate;
        }
        counter += 1;
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn sanitize_sidebar_links(raw: &Value) -> laravel::Result<Value> {
    let Some(items) = raw.as_array() else {
        invalid!(sidebar_links => "Sidebar links must be a list.");
    };
    if items.len() > 25 {
        invalid!(sidebar_links => "There can be at most 25 sidebar links.");
    }

    let mut clean = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            invalid!(sidebar_links => "Each sidebar link must be an object.");
        };
        let label = obj
            .get("label")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| truncate_chars(s, 80));
        let Some(label) = label else {
            invalid!(sidebar_links => "Each sidebar link must have a non-empty label.");
        };
        let url_raw = obj.get("url").and_then(Value::as_str).map(str::trim).unwrap_or("");
        if url_raw.is_empty() || !tiptap::is_safe_url(url_raw) {
            invalid!(sidebar_links => "Sidebar link URLs must use /, http://, or https://.");
        }
        let safe_url = truncate_chars(url_raw, 500);
        let id = obj
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| truncate_chars(s, 64))
            .unwrap_or_else(|| format!("link-{}", idx + 1));
        let icon = obj
            .get("icon")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| truncate_chars(s, 32));

        let mut entry = json!({
            "id": id,
            "label": label,
            "url": safe_url,
        });
        if let Some(icon) = icon {
            entry["icon"] = Value::String(icon);
        }
        clean.push(entry);
    }

    Ok(Value::Array(clean))
}

fn sanitize_space_settings(current: &Value, incoming: &Value) -> laravel::Result<Value> {
    let Some(incoming_obj) = incoming.as_object() else {
        invalid!(settings => "Docs settings must be an object.");
    };
    let mut merged: Map<String, Value> = match current {
        Value::Object(map) => map.clone(),
        _ => Map::new(),
    };

    if let Some(val) = incoming_obj.get("approval_edit_behavior") {
        let Some(mode) = val.as_str() else {
            invalid!(settings => "approval_edit_behavior must be mark_edited or reset_status.");
        };
        if !matches!(mode, "mark_edited" | "reset_status") {
            invalid!(settings => "approval_edit_behavior must be mark_edited or reset_status.");
        }
        merged.insert("approval_edit_behavior".to_owned(), json!(mode));
    }

    if let Some(val) = incoming_obj.get("default_open_mode") {
        let Some(mode) = val.as_str() else {
            invalid!(settings => "default_open_mode must be view or edit.");
        };
        if !matches!(mode, "view" | "edit") {
            invalid!(settings => "default_open_mode must be view or edit.");
        }
        merged.insert("default_open_mode".to_owned(), json!(mode));
    }

    if let Some(val) = incoming_obj.get("default_verify_days") {
        let Some(days) = val.as_i64() else {
            invalid!(settings => "default_verify_days must be an integer.");
        };
        if !(1..=365).contains(&days) {
            invalid!(settings => "default_verify_days must be between 1 and 365.");
        }
        merged.insert("default_verify_days".to_owned(), json!(days));
    }

    for bool_key in [
        "allow_public_links",
        "allow_guest_access",
        "require_change_requests",
        "require_approval_to_publish",
    ] {
        if let Some(val) = incoming_obj.get(bool_key) {
            let Some(flag) = val.as_bool() else {
                invalid!(settings => "Boolean docs settings must be true or false.");
            };
            merged.insert(bool_key.to_owned(), json!(flag));
        }
    }

    Ok(Value::Object(merged))
}

fn parse_docs_permission(raw: &str) -> laravel::Result<DocsPermission> {
    match raw.trim() {
        "view_space" => Ok(DocsPermission::ViewSpace),
        "create_edit_pages" => Ok(DocsPermission::CreateEditPages),
        "delete_pages" => Ok(DocsPermission::DeletePages),
        "export_pages" => Ok(DocsPermission::ExportPages),
        "comment_pages" => Ok(DocsPermission::CommentPages),
        "restrict_pages" => Ok(DocsPermission::RestrictPages),
        "admin_space" => Ok(DocsPermission::AdminSpace),
        _ => invalid!(grants => "Invalid docs permission key."),
    }
}

#[allow(clippy::too_many_arguments)]
async fn record_audit(
    request: Option<&Request>,
    organization_id: u64,
    actor_id: u64,
    action: &str,
    target_type: Option<&str>,
    target_id: Option<u64>,
    summary: String,
    diff: Value,
) -> laravel::Result<()> {
    match request {
        Some(req) => {
            AuditLogger::record_from_request(
                req,
                organization_id,
                actor_id,
                "docs",
                action,
                target_type,
                target_id,
                summary,
                diff,
            )
            .await?;
        }
        None => {
            AuditLogger::record(
                organization_id,
                Some(actor_id),
                "docs",
                action,
                target_type,
                target_id,
                summary,
                diff,
                None,
            )
            .await?;
        }
    }
    Ok(())
}
