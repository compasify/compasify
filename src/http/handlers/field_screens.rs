use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{CustomField, FieldScreen, FieldScreenScheme, OrganizationPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreFieldScreenInput {
    #[serde(default = "default_kind")]
    pub kind: String,
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[serde(default = "empty_array")]
    pub fields_config: Value,
    pub create_screen_id: Option<u64>,
    pub edit_screen_id: Option<u64>,
    pub view_screen_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateFieldScreenInput {
    #[serde(default = "default_kind")]
    pub kind: String,
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub fields_config: Sometimes<Value>,
    pub create_screen_id: Sometimes<Option<u64>>,
    pub edit_screen_id: Sometimes<Option<u64>>,
    pub view_screen_id: Sometimes<Option<u64>>,
}

#[laravel::query]
pub struct DestroyKindQuery {
    #[default = "screen".to_owned()]
    pub kind: String,
}

fn default_kind() -> String {
    "screen".to_owned()
}

fn empty_array() -> Value {
    json!([])
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    let can_manage = user.can(OrganizationPolicy::manage_schemes, &org).await?;

    let screens = FieldScreen::query()
        .filter(FieldScreen::organization_id.eq(org.id))
        .order_by(FieldScreen::id)
        .get()
        .await?;
    let screen_schemes = FieldScreenScheme::query()
        .filter(FieldScreenScheme::organization_id.eq(org.id))
        .order_by(FieldScreenScheme::id)
        .get()
        .await?;
    let custom_fields = CustomField::query()
        .filter(CustomField::organization_id.eq(org.id))
        .order_by(CustomField::name)
        .get()
        .await?;

    Ok(inertia::render(
        "Admin/FieldScreens",
        props! {
            "organization" => org,
            "screens" => screens,
            "screenSchemes" => screen_schemes,
            "customFields" => custom_fields,
            "canManage" => can_manage,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreFieldScreenInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    if form.kind == "scheme" {
        validate_screen_ids(org.id, form.create_screen_id, form.edit_screen_id, form.view_screen_id).await?;
        let scheme = create!(FieldScreenScheme {
            organization_id: org.id,
            name: form.name.trim(),
            create_screen_id: form.create_screen_id,
            edit_screen_id: form.edit_screen_id,
            view_screen_id: form.view_screen_id,
        })
        .await?;

        if request.wants_json() && request.header("x-inertia").is_none() {
            return Ok(Created(scheme).into_response());
        }
        inertia::flash("toast", format!("Field screen scheme '{}' created.", scheme.name))?;
        return Ok(Redirect::back().into_response());
    }

    let screen = create!(FieldScreen {
        organization_id: org.id,
        name: form.name.trim(),
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        fields_config: form.fields_config,
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(screen).into_response());
    }

    inertia::flash("toast", format!("Field screen '{}' created.", screen.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Params(id): Params<u64>,
    input: ValidRequest<UpdateFieldScreenInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    if form.kind == "scheme" {
        let mut scheme = FieldScreenScheme::first_where(
            FieldScreenScheme::id.eq(id) & FieldScreenScheme::organization_id.eq(org.id),
        )
        .await?
        .or_abort(404)?;

        validate_screen_ids(
            org.id,
            form.create_screen_id.present().and_then(|v| *v),
            form.edit_screen_id.present().and_then(|v| *v),
            form.view_screen_id.present().and_then(|v| *v),
        )
        .await?;

        if let Sometimes::Present(ref name) = form.name {
            update!(scheme { name: name.trim() }).await?;
        }
        if let Sometimes::Present(cid) = form.create_screen_id {
            update!(scheme { create_screen_id: cid }).await?;
        }
        if let Sometimes::Present(eid) = form.edit_screen_id {
            update!(scheme { edit_screen_id: eid }).await?;
        }
        if let Sometimes::Present(vid) = form.view_screen_id {
            update!(scheme { view_screen_id: vid }).await?;
        }

        if request.wants_json() && request.header("x-inertia").is_none() {
            return Ok(Json(scheme).into_response());
        }
        inertia::flash("toast", "Field screen scheme updated.")?;
        return Ok(Redirect::back().into_response());
    }

    let mut screen = FieldScreen::first_where(FieldScreen::id.eq(id) & FieldScreen::organization_id.eq(org.id))
        .await?
        .or_abort(404)?;

    if let Sometimes::Present(ref name) = form.name {
        update!(screen { name: name.trim() }).await?;
    }
    if let Sometimes::Present(ref desc) = form.description {
        update!(screen {
            description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(cfg) = form.fields_config {
        update!(screen { fields_config: cfg }).await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(screen).into_response());
    }

    inertia::flash("toast", "Field screen updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(id): Params<u64>,
    Query(query): Query<DestroyKindQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    if query.kind == "scheme" {
        let scheme = FieldScreenScheme::first_where(
            FieldScreenScheme::id.eq(id) & FieldScreenScheme::organization_id.eq(org.id),
        )
        .await?
        .or_abort(404)?;
        scheme.delete().await?;
    } else {
        let screen = FieldScreen::first_where(FieldScreen::id.eq(id) & FieldScreen::organization_id.eq(org.id))
            .await?
            .or_abort(404)?;
        screen.delete().await?;
    }

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Deleted successfully.")?;
    Ok(Redirect::back().into_response())
}

async fn validate_screen_ids(
    org_id: u64,
    create_id: Option<u64>,
    edit_id: Option<u64>,
    view_id: Option<u64>,
) -> laravel::Result<()> {
    for sid in [create_id, edit_id, view_id].into_iter().flatten() {
        let valid = FieldScreen::query()
            .filter(FieldScreen::id.eq(sid) & FieldScreen::organization_id.eq(org_id))
            .exists()
            .await?;
        if !valid {
            invalid!(create_screen_id => "Selected screen does not belong to this organization.");
        }
    }
    Ok(())
}
