//! Finding designs: in a project, across all of them, and on issues.

use std::collections::{HashMap, HashSet};

use laravel::db;
use serde_json::{Value, json};

use crate::models::{IssuePage, Page, PageContentType, PageFavorite, PagePolicy, PageSpace, Project, User};
use crate::services::{docs_permissions, docs_spaces, page_search};

#[derive(db::FromRow)]
struct SizeRow {
    page_id: i64,
    version: i32,
    width: Option<f64>,
    height: Option<f64>,
    unit: Option<String>,
    pages: Option<i32>,
}

#[derive(db::FromRow)]
struct InterfaceRow {
    page_id: i64,
    version: i32,
    library_revision: Option<String>,
}

/// The designs `user` may see in these places, newest change first.
pub async fn in_spaces(user: &User, spaces: &[PageSpace], archived: bool) -> laravel::Result<Vec<Value>> {
    let ids: Vec<u64> = spaces.iter().map(|space| space.id).collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut query = Page::query().filter(
        Page::space_id.is_in(&ids)
            & Page::content_type.is_in(PageContentType::LIBRARY)
            & Page::deleted_at.is_null()
            & Page::moved_to_page_id.is_null(),
    );
    query = if archived {
        query.filter(Page::archived_at.is_not_null())
    } else {
        query.filter(Page::archived_at.is_null())
    };
    let designs = query.order_by(Page::updated_at.desc()).get().await?;

    // Only places that hold designs are worth asking about.
    let used: HashSet<u64> = designs.iter().filter_map(|page| page.space_id).collect();
    let mut visible = HashSet::new();
    for space in spaces.iter().filter(|space| used.contains(&space.id)) {
        visible.extend(
            docs_permissions::visible_tree_page_ids_in_space(user, space, archived)
                .await?
                .into_keys(),
        );
    }
    let designs: Vec<Page> = designs.into_iter().filter(|page| visible.contains(&page.id)).collect();
    summaries(user, &designs).await
}

/// The designs of everything `user` can open.
pub async fn everywhere(user: &User, organization_id: u64, archived: bool) -> laravel::Result<Vec<Value>> {
    let spaces = docs_spaces::list_visible_spaces(user, organization_id, false).await?;
    in_spaces(user, &spaces, archived).await
}

pub async fn on_issue(user: &User, organization_id: u64, issue_id: u64) -> laravel::Result<Vec<Value>> {
    let ids: Vec<u64> = IssuePage::query()
        .filter(IssuePage::issue_id.eq(issue_id) & IssuePage::organization_id.eq(organization_id))
        .order_by(IssuePage::id.asc())
        .pluck(IssuePage::page_id)
        .await?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut designs = Vec::new();
    for page in Page::find_many(ids.clone()).await? {
        if page.organization_id == organization_id
            && !page.is_deleted()
            && page.moved_to_page_id.is_none()
            && docs_permissions::can_view_page(user, &page).await?
        {
            designs.push(page);
        }
    }
    designs.sort_by_key(|page| ids.iter().position(|id| *id == page.id));
    summaries(user, &designs).await
}

/// Shows a design on an issue. The caller checks that the person may change the issue.
pub async fn show_on_issue(user: &User, page: &Page, issue_id: u64) -> laravel::Result<()> {
    let (organization_id, issue, page_id, actor) = (
        page.organization_id as i64,
        issue_id as i64,
        page.id as i64,
        user.id as i64,
    );
    db::query!(
        "INSERT INTO issue_pages (organization_id, issue_id, page_id, created_by_id, created_at)
         VALUES ({organization_id}, {issue}, {page_id}, {actor}, NOW())
         ON CONFLICT (issue_id, page_id) DO NOTHING"
    )
    .insert()
    .await?;
    Ok(())
}

pub async fn take_off_issue(page: &Page, issue_id: u64) -> laravel::Result<()> {
    let (issue, page_id) = (issue_id as i64, page.id as i64);
    db::query!("DELETE FROM issue_pages WHERE issue_id = {issue} AND page_id = {page_id}")
        .delete()
        .await?;
    Ok(())
}

async fn summaries(user: &User, designs: &[Page]) -> laravel::Result<Vec<Value>> {
    let Some(organization_id) = designs.first().map(|page| page.organization_id) else {
        return Ok(Vec::new());
    };
    let ids: Vec<i64> = designs.iter().map(|page| page.id as i64).collect();
    let sizes: HashMap<u64, SizeRow> = db::query!(
        "SELECT page_id, version,
                (document->>'width')::float8 AS width,
                (document->>'height')::float8 AS height,
                document->>'unit' AS unit,
                jsonb_array_length(document->'pages') AS pages
         FROM page_designs WHERE page_id IN ({...ids})"
    )
    .select_as::<SizeRow>()
    .await?
    .into_iter()
    .map(|row| (row.page_id as u64, row))
    .collect();
    let interfaces: HashMap<u64, InterfaceRow> = db::query!(
        "SELECT DISTINCT ON (page_id) page_id, version, library_revision
         FROM page_interfaces WHERE page_id IN ({...ids}) ORDER BY page_id, version DESC"
    )
    .select_as::<InterfaceRow>()
    .await?
    .into_iter()
    .map(|row| (row.page_id as u64, row))
    .collect();
    let page_ids: Vec<u64> = designs.iter().map(|page| page.id).collect();
    let page_projects = page_search::project_ids_for_pages(&page_ids).await?;
    let project_ids: HashSet<u64> = page_projects.values().copied().collect();
    let projects: HashMap<u64, Project> = Project::find_many(project_ids.into_iter().collect::<Vec<_>>())
        .await?
        .into_iter()
        .map(|project| (project.id, project))
        .collect();
    let owner_ids: HashSet<u64> = designs.iter().map(|page| page.owned_by_id).collect();
    let owners: HashMap<u64, User> = User::find_many(owner_ids.into_iter().collect::<Vec<_>>())
        .await?
        .into_iter()
        .map(|owner| (owner.id, owner))
        .collect();
    let favorites: HashSet<u64> = PageFavorite::query()
        .filter(PageFavorite::user_id.eq(user.id) & PageFavorite::organization_id.eq(organization_id))
        .pluck(PageFavorite::page_id)
        .await?
        .into_iter()
        .collect();
    let is_guest = PagePolicy::membership(user, organization_id)
        .await?
        .is_some_and(|member| member.role.is_guest());
    let blank = compasify_design::Document::default();

    Ok(designs
        .iter()
        .map(|page| {
            let size = sizes.get(&page.id);
            let is_interface = page.content_type == PageContentType::Interface;
            let version = if is_interface {
                interfaces.get(&page.id).map_or(0, |row| row.version)
            } else {
                size.map_or(0, |size| size.version)
            };
            let thumbnail_url = match (is_interface, version) {
                (true, 0) => None,
                (true, _) => Some(format!("/docs/{}/interface/thumbnail?v={version}", page.id)),
                (false, _) => Some(format!("/docs/{}/design/preview?width=480&v={version}", page.id)),
            };
            let project = page_projects.get(&page.id).and_then(|id| projects.get(id));
            json!({
                "id": page.id,
                "title": page.title,
                "url": page.url_for(project.map(|project| project.id).filter(|_| !is_guest)),
                "kind": page.content_type,
                "thumbnail_url": thumbnail_url,
                "version": version,
                "library_revision": interfaces.get(&page.id).and_then(|row| row.library_revision.as_deref()),
                "width": size.and_then(|size| size.width).unwrap_or(blank.width),
                "height": size.and_then(|size| size.height).unwrap_or(blank.height),
                "unit": size.and_then(|size| size.unit.as_deref()).unwrap_or("mm"),
                "page_count": size.and_then(|size| size.pages).unwrap_or(1),
                "project": project.map(|project| json!({
                    "id": project.id,
                    "key": project.key,
                    "name": project.name,
                    "avatar_color": project.avatar_color,
                    "avatar_url": project.avatar_url(),
                })),
                "owner": owners.get(&page.owned_by_id).map(|owner| json!({
                    "id": owner.id,
                    "name": owner.name,
                    "avatar_url": owner.avatar_url(),
                })),
                "access": page.access,
                "is_favorite": favorites.contains(&page.id),
                "archived_at": page.archived_at,
                "updated_at": page.updated_at,
            })
        })
        .collect())
}
