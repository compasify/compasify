use compasify_core::services::org_context::ensure_user_has_organization;
use laravel::http::Response;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::guards;
use crate::http::handlers::pages::wants_json;
use crate::models::{PagePolicy, PageSpace, PageSpacePolicy, Project, User};
use crate::services::{design_library, docs_permissions, docs_spaces};

#[laravel::query]
pub struct DesignsQuery {
    #[default]
    pub archived: bool,
    /// Project key or ID, or `GENERAL`. Everything when left out.
    pub project: Option<String>,
    pub q: Option<String>,
}

fn matching(mut designs: Vec<Value>, wanted: Option<&str>) -> Vec<Value> {
    if let Some(wanted) = wanted
        .map(|text| text.trim().to_lowercase())
        .filter(|text| !text.is_empty())
    {
        designs.retain(|design| {
            design["title"]
                .as_str()
                .is_some_and(|title| title.to_lowercase().contains(&wanted))
        });
    }
    designs
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<DesignsQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let is_guest = PagePolicy::membership(&user, org.id)
        .await?
        .is_some_and(|member| member.role.is_guest());
    if !is_guest {
        docs_spaces::ensure_default_workspace_space(org.id, user.id).await?;
    }
    let places = docs_spaces::list_visible_spaces(&user, org.id, false).await?;
    let designs = matching(
        design_library::in_spaces(&user, &places, query.archived).await?,
        query.q.as_deref(),
    );
    if wants_json(&request) {
        return Ok(Json(json!({ "designs": designs })).into_response());
    }
    Ok(inertia::render(
        "Designs/Index",
        props! {
            "designs" => designs,
            "places" => places_to_create(&user, &places).await?,
            "project" => Value::Null,
            "archived" => query.archived,
        },
    )
    .into_response())
}

pub async fn project_index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<DesignsQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let space = docs_spaces::ensure_project_space(&project, user.id).await?;
    user.authorize(PageSpacePolicy::view, &space).await?;
    let places = [space];
    let designs = matching(
        design_library::in_spaces(&user, &places, query.archived).await?,
        query.q.as_deref(),
    );
    if wants_json(&request) {
        return Ok(Json(json!({ "designs": designs })).into_response());
    }
    Ok(inertia::render(
        "Designs/Index",
        props! {
            "designs" => designs,
            "places" => places_to_create(&user, &places).await?,
            "project" => project,
            "archived" => query.archived,
        },
    )
    .into_response())
}

/// Where this person can put a new design.
async fn places_to_create(user: &User, places: &[PageSpace]) -> laravel::Result<Vec<Value>> {
    let mut open = Vec::new();
    for place in places {
        if docs_permissions::can_create_in_space(user, place, None).await? {
            open.push(place.clone());
        }
    }
    docs_spaces::space_dtos(&open).await
}

pub async fn api_index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<DesignsQuery>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let mut places = match query.project.as_deref().map(str::trim).filter(|key| !key.is_empty()) {
        Some(key) => {
            let place = docs_spaces::resolve_space(org.id, key).await?.or_abort(404)?;
            user.authorize(PageSpacePolicy::view, &place).await?;
            vec![place]
        }
        None => docs_spaces::list_visible_spaces(&user, org.id, false).await?,
    };
    if let Some(allowed) = guards::token_allowed_project_ids(&request) {
        places.retain(|place| place.project_id.is_some_and(|id| allowed.contains(&id)));
    }
    let designs = design_library::in_spaces(&user, &places, query.archived).await?;
    Ok(Json(json!({ "designs": matching(designs, query.q.as_deref()) })))
}
