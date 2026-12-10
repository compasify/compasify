use laravel::auth::Authenticate;
use laravel::prelude::*;
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::http::guards::ApiTokens;
use crate::http::handlers::{api_v1, automation_webhooks, openapi};
use crate::models::{OrganizationMember, User};

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
    route.get("/openapi.json", openapi::spec);
    route.get("/docs", openapi::docs);
    route.post("/automation/webhooks/{token}", automation_webhooks::trigger);

    route.middleware(Authenticate::via::<ApiTokens>()).group(|route| {
        route.get("/me", api_v1_me);

        route.get("/projects", api_v1::projects::index);
        route.post("/projects", api_v1::projects::store);
        route.get("/projects/{project}", api_v1::projects::show);
        route.patch("/projects/{project}", api_v1::projects::update);
        route.delete("/projects/{project}", api_v1::projects::destroy);

        route.get("/issues/search", api_v1::issues::search);
        route.post("/issues", api_v1::issues::store);
        route.get("/issues/{key}", api_v1::issues::show);
        route.patch("/issues/{key}", api_v1::issues::update_handler);
        route.delete("/issues/{key}", api_v1::issues::destroy);
        route.post("/issues/{key}/transitions", api_v1::issues::transitions);
        route.get("/issues/{key}/comments", api_v1::issues::comments_index);
        route.post("/issues/{key}/comments", api_v1::issues::comments_store);
        route.get("/issues/{key}/worklogs", api_v1::issues::worklogs_index);
        route.post("/issues/{key}/worklogs", api_v1::issues::worklogs_store);

        route.get("/projects/{project}/sprints", api_v1::agile::sprints_index);
        route.post("/projects/{project}/sprints", api_v1::agile::sprints_store);
        route.get("/boards/{board}", api_v1::agile::boards_show);

        route.get("/filters", api_v1::workspace::filters_index);
        route.post("/filters", api_v1::workspace::filters_store);

        route.get("/dashboards", api_v1::workspace::dashboards_index);
        route.post("/dashboards", api_v1::workspace::dashboards_store);

        route.get("/webhooks", api_v1::workspace::webhooks_index);
        route.post("/webhooks", api_v1::workspace::webhooks_store);
        route.delete("/webhooks/{webhook}", api_v1::workspace::webhooks_destroy);
    });
}

async fn api_v1_me(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<serde_json::Value>> {
    let active_org = ensure_user_has_organization(&mut user).await?;
    let memberships = OrganizationMember::query()
        .filter(OrganizationMember::user_id.eq(user.id))
        .with(OrganizationMember::organization)
        .get()
        .await?;

    let organizations: Vec<serde_json::Value> = memberships
        .into_iter()
        .map(|m| {
            json!({
                "id": m.organization.id,
                "name": m.organization.name,
                "slug": m.organization.slug,
                "role": m.role,
            })
        })
        .collect();

    Ok(Json(json!({
        "user": user.to_summary(),
        "active_organization": {
            "id": active_org.id,
            "name": active_org.name,
            "slug": active_org.slug,
        },
        "organizations": organizations,
    })))
}
