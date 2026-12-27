use std::collections::HashMap;

use laravel::db;
use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::handlers::pages::wants_json;
use crate::models::{PageLabel, PagePolicy, PageSpace, PageSpacePolicy, Project, User};
use crate::services::docs_spaces;
use crate::services::page_search::{DocsVisibility, PageSearchHit, SearchCandidate, hydrate_search_hits};
use compasify_core::services::org_context::ensure_user_has_organization;

#[laravel::query]
pub struct LabelsQuery {
    /// Project key or ID, or `GENERAL`.
    pub project: Option<String>,
    pub q: Option<String>,
}

#[derive(db::FromRow)]
struct LabelCountRow {
    page_label_id: i64,
    page_count: i64,
}

#[derive(db::FromRow)]
struct LabelPageRow {
    id: i64,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<LabelsQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let Some(member) = PagePolicy::membership(&user, org.id).await? else {
        return Err(laravel::abort(404));
    };
    if member.role.is_guest() {
        return Err(laravel::abort_with(
            403,
            "External guests cannot access the labels directory.",
        ));
    }

    let scoped_space = resolve_optional_space(&user, org.id, query.project.as_deref()).await?;
    let labels = list_labels_with_counts(&user, org.id, scoped_space.as_ref(), query.q.as_deref()).await?;
    let spaces = visible_spaces_dto(&user, org.id).await?;
    let space_key = match &scoped_space {
        Some(space) => Some(docs_spaces::shown_key(space).await?),
        None => None,
    };

    let payload = json!({
        "labels": labels,
        "spaces": spaces,
        "spaceKey": space_key,
    });

    if wants_json(&request) {
        return Ok(Json(payload).into_response());
    }
    Ok(inertia::render("Docs/Labels", props! { "docs" => payload }).into_response())
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    page_label: PageLabel,
    Query(query): Query<LabelsQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let Some(member) = PagePolicy::membership(&user, page_label.organization_id).await? else {
        return Err(laravel::abort(404));
    };
    if member.role.is_guest() {
        return Err(laravel::abort_with(
            403,
            "External guests cannot access the labels directory.",
        ));
    }

    let scoped_space = resolve_optional_space(&user, page_label.organization_id, query.project.as_deref()).await?;
    let pages = pages_for_label(&user, &page_label, scoped_space.as_ref()).await?;
    let space_key = match &scoped_space {
        Some(space) => Some(docs_spaces::shown_key(space).await?),
        None => None,
    };

    if wants_json(&request) {
        return Ok(Json(json!({
            "selectedLabel": page_label,
            "label": page_label,
            "pages": pages,
            "items": pages,
            "spaceKey": space_key,
        }))
        .into_response());
    }

    let labels = list_labels_with_counts(
        &user,
        page_label.organization_id,
        scoped_space.as_ref(),
        query.q.as_deref(),
    )
    .await?;
    let spaces = visible_spaces_dto(&user, page_label.organization_id).await?;

    let payload = json!({
        "labels": labels,
        "selectedLabel": page_label,
        "pages": pages,
        "spaces": spaces,
        "spaceKey": space_key,
    });
    Ok(inertia::render("Docs/Labels", props! { "docs" => payload }).into_response())
}

async fn resolve_optional_space(
    user: &User,
    organization_id: u64,
    raw_space: Option<&str>,
) -> laravel::Result<Option<PageSpace>> {
    let Some(key_or_id) = raw_space.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let space = docs_spaces::resolve_space(organization_id, key_or_id)
        .await?
        .or_abort(404)?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    Ok(Some(space))
}

async fn visible_spaces_dto(user: &User, organization_id: u64) -> laravel::Result<Vec<Value>> {
    let spaces = docs_spaces::list_visible_spaces(user, organization_id, false).await?;
    let project_ids: Vec<u64> = spaces.iter().filter_map(|s| s.project_id).collect();
    let projects: HashMap<u64, Project> = if project_ids.is_empty() {
        HashMap::new()
    } else {
        Project::find_many(project_ids)
            .await?
            .into_iter()
            .map(|p| (p.id, p))
            .collect()
    };

    Ok(spaces
        .iter()
        .map(|s| docs_spaces::space_dto(s, s.project_id.and_then(|pid| projects.get(&pid))))
        .collect())
}

pub async fn list_labels_with_counts(
    user: &User,
    organization_id: u64,
    space: Option<&PageSpace>,
    filter_q: Option<&str>,
) -> laravel::Result<Vec<Value>> {
    let visibility = DocsVisibility::for_user_org_or_space(user, organization_id, space).await?;
    let all_labels = PageLabel::query()
        .filter(PageLabel::organization_id.eq(organization_id))
        .order_by(PageLabel::name.asc())
        .get()
        .await?;

    let counts: HashMap<u64, i64> = if !visibility.is_member || visibility.visible_page_ids.is_empty() {
        HashMap::new()
    } else {
        let oid = organization_id as i64;
        let visible_csv = visibility.visible_ids_csv();
        let rows = db::query!(
            "SELECT pla.page_label_id, COUNT(DISTINCT p.id)::bigint AS page_count
             FROM page_label_assignments pla
             INNER JOIN pages p ON p.id = pla.page_id
             WHERE pla.organization_id = {oid}
               AND p.organization_id = {oid}
               AND p.deleted_at IS NULL
               AND p.moved_to_page_id IS NULL
               AND p.archived_at IS NULL
               AND p.id = ANY(string_to_array({visible_csv}::text, ',')::bigint[])
             GROUP BY pla.page_label_id"
        )
        .select_as::<LabelCountRow>()
        .await?;
        rows.into_iter()
            .map(|r| (r.page_label_id as u64, r.page_count))
            .collect()
    };

    let q_lower = filter_q
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    Ok(all_labels
        .into_iter()
        .filter(|label| {
            q_lower
                .as_ref()
                .is_none_or(|needle| label.name.to_ascii_lowercase().contains(needle))
        })
        .map(|label| {
            let page_count = counts.get(&label.id).copied().unwrap_or(0);
            json!({
                "id": label.id,
                "organization_id": label.organization_id,
                "name": label.name,
                "color": label.color,
                "page_count": page_count,
            })
        })
        .collect())
}

pub async fn pages_for_label(
    user: &User,
    page_label: &PageLabel,
    space: Option<&PageSpace>,
) -> laravel::Result<Vec<PageSearchHit>> {
    let visibility = DocsVisibility::for_user_org_or_space(user, page_label.organization_id, space).await?;
    if !visibility.is_member || visibility.visible_page_ids.is_empty() {
        return Ok(Vec::new());
    }

    let oid = page_label.organization_id as i64;
    let lid = page_label.id as i64;
    let visible_csv = visibility.visible_ids_csv();

    let rows = db::query!(
        "SELECT p.id
         FROM pages p
         INNER JOIN page_label_assignments pla ON pla.page_id = p.id
         WHERE pla.organization_id = {oid}
           AND pla.page_label_id = {lid}
           AND p.organization_id = {oid}
           AND p.deleted_at IS NULL
           AND p.moved_to_page_id IS NULL
           AND p.archived_at IS NULL
           AND p.id = ANY(string_to_array({visible_csv}::text, ',')::bigint[])
         ORDER BY p.updated_at DESC, p.id DESC
         LIMIT 100"
    )
    .select_as::<LabelPageRow>()
    .await?;

    let candidates: Vec<SearchCandidate> = rows
        .into_iter()
        .map(|r| SearchCandidate {
            id: r.id as u64,
            rank: 0.0,
            title_hit: false,
            body_hit: false,
            attachment_hit: false,
            comment_hit: false,
        })
        .collect();

    hydrate_search_hits(user, &visibility, candidates, None, 100).await
}
