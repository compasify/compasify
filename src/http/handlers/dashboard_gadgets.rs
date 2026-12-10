use laravel::db;
use laravel::http::Created;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest};
use serde_json::{Value, json};

use crate::http::handlers::dashboards::compute_gadget_data;
use crate::models::{Dashboard, DashboardGadget, DashboardPolicy, GadgetType, User};

#[laravel::input]
#[derive(Clone, Debug)]
pub struct GadgetPositionItem {
    pub id: u64,
    pub column_index: i32,
    pub position: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreGadgetInput {
    pub gadget_type: GadgetType,
    #[validate(required, max_length(120))]
    pub title: String,
    #[serde(default)]
    pub column_index: i32,
    pub position: Option<i32>,
    #[serde(default = "empty_obj")]
    pub config: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateGadgetInput {
    pub gadget_id: Option<u64>,
    pub title: Sometimes<String>,
    pub column_index: Sometimes<i32>,
    pub position: Sometimes<i32>,
    pub config: Sometimes<Value>,
    pub layout_items: Option<Vec<GadgetPositionItem>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DestroyGadgetInput {
    pub gadget_id: u64,
}

fn empty_obj() -> Value {
    json!({})
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    dashboard: Dashboard,
    input: ValidRequest<StoreGadgetInput>,
) -> laravel::Result<Response> {
    user.authorize(DashboardPolicy::update, &dashboard).await?;
    let (form, request) = input.into_parts();

    let max_cols = dashboard.layout.column_count().max(1);
    let col = form.column_index.clamp(0, max_cols - 1);

    let next_pos = if let Some(p) = form.position {
        p
    } else {
        let count = DashboardGadget::query()
            .filter(DashboardGadget::dashboard_id.eq(dashboard.id) & DashboardGadget::column_index.eq(col))
            .count()
            .await?;
        count as i32
    };

    let gadget = create!(DashboardGadget {
        dashboard_id: dashboard.id,
        column_index: col,
        position: next_pos,
        gadget_type: form.gadget_type,
        title: form.title.trim(),
        config: form.config,
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        let data = compute_gadget_data(&user, dashboard.organization_id, &gadget).await?;
        return Ok(Created(json!({
            "id": gadget.id,
            "dashboard_id": gadget.dashboard_id,
            "column_index": gadget.column_index,
            "position": gadget.position,
            "gadget_type": gadget.gadget_type,
            "title": gadget.title,
            "config": gadget.config,
            "data": data,
        }))
        .into_response());
    }

    inertia::flash("toast", format!("Gadget '{}' added.", gadget.title))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    dashboard: Dashboard,
    input: ValidRequest<UpdateGadgetInput>,
) -> laravel::Result<Response> {
    user.authorize(DashboardPolicy::update, &dashboard).await?;
    let (form, request) = input.into_parts();
    let max_cols = dashboard.layout.column_count().max(1);

    if let Some(ref items) = form.layout_items {
        db::transaction(async |_| {
            for item in items {
                if let Some(mut g) = DashboardGadget::first_where(
                    DashboardGadget::id.eq(item.id) & DashboardGadget::dashboard_id.eq(dashboard.id),
                )
                .await?
                {
                    let col = item.column_index.clamp(0, max_cols - 1);
                    update!(g {
                        column_index: col,
                        position: item.position,
                    })
                    .await?;
                }
            }
            Ok(())
        })
        .await?;

        if request.wants_json() && request.header("x-inertia").is_none() {
            return Ok(Json(json!({ "reordered": true })).into_response());
        }
        return Ok(Redirect::back().into_response());
    }

    let Some(gid) = form.gadget_id else {
        return Err(laravel::abort(422));
    };

    let mut gadget =
        DashboardGadget::first_where(DashboardGadget::id.eq(gid) & DashboardGadget::dashboard_id.eq(dashboard.id))
            .await?
            .or_abort(404)?;

    if let Sometimes::Present(ref title) = form.title {
        update!(gadget { title: title.trim() }).await?;
    }
    if let Sometimes::Present(col) = form.column_index {
        update!(gadget {
            column_index: col.clamp(0, max_cols - 1),
        })
        .await?;
    }
    if let Sometimes::Present(pos) = form.position {
        update!(gadget { position: pos }).await?;
    }
    if let Sometimes::Present(cfg) = form.config {
        update!(gadget { config: cfg }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        let data = compute_gadget_data(&user, dashboard.organization_id, &gadget).await?;
        return Ok(Json(json!({
            "id": gadget.id,
            "title": gadget.title,
            "column_index": gadget.column_index,
            "position": gadget.position,
            "config": gadget.config,
            "data": data,
        }))
        .into_response());
    }

    inertia::flash("toast", "Gadget updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    dashboard: Dashboard,
    input: ValidRequest<DestroyGadgetInput>,
) -> laravel::Result<Response> {
    user.authorize(DashboardPolicy::update, &dashboard).await?;
    let (form, request) = input.into_parts();

    let gadget = DashboardGadget::first_where(
        DashboardGadget::id.eq(form.gadget_id) & DashboardGadget::dashboard_id.eq(dashboard.id),
    )
    .await?
    .or_abort(404)?;

    gadget.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Gadget removed.")?;
    Ok(Redirect::back().into_response())
}

pub async fn update_by_id(
    Authenticated(user): Authenticated<User>,
    Params((_dash_id, gadget_id)): Params<(u64, u64)>,
    dashboard: Dashboard,
    input: ValidRequest<UpdateGadgetInput>,
) -> laravel::Result<Response> {
    user.authorize(DashboardPolicy::update, &dashboard).await?;
    let (form, request) = input.into_parts();
    let max_cols = dashboard.layout.column_count().max(1);

    let mut gadget = DashboardGadget::first_where(
        DashboardGadget::id.eq(gadget_id) & DashboardGadget::dashboard_id.eq(dashboard.id),
    )
    .await?
    .or_abort(404)?;

    if let Sometimes::Present(ref title) = form.title {
        update!(gadget { title: title.trim() }).await?;
    }
    if let Sometimes::Present(col) = form.column_index {
        update!(gadget {
            column_index: col.clamp(0, max_cols - 1),
        })
        .await?;
    }
    if let Sometimes::Present(pos) = form.position {
        update!(gadget { position: pos }).await?;
    }
    if let Sometimes::Present(cfg) = form.config {
        update!(gadget { config: cfg }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        let data = compute_gadget_data(&user, dashboard.organization_id, &gadget).await?;
        return Ok(Json(json!({
            "id": gadget.id,
            "title": gadget.title,
            "column_index": gadget.column_index,
            "position": gadget.position,
            "config": gadget.config,
            "data": data,
        }))
        .into_response());
    }

    inertia::flash("toast", "Gadget updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy_by_id(
    Authenticated(user): Authenticated<User>,
    Params((_dash_id, gadget_id)): Params<(u64, u64)>,
    dashboard: Dashboard,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(DashboardPolicy::update, &dashboard).await?;

    let gadget = DashboardGadget::first_where(
        DashboardGadget::id.eq(gadget_id) & DashboardGadget::dashboard_id.eq(dashboard.id),
    )
    .await?
    .or_abort(404)?;

    gadget.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Gadget removed.")?;
    Ok(Redirect::back().into_response())
}
