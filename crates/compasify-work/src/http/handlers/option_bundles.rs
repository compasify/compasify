use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Map, Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    CustomField, CustomFieldOptionBundle, Issue, IssuePolicy, OrganizationPolicy, Project, ProjectPolicy, User,
    Version, Worklog,
};
use crate::services::custom_fields::CustomFieldService;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreOptionBundleInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[serde(default = "empty_arr")]
    pub options: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateOptionBundleInput {
    #[validate(max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub options: Sometimes<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SyncEntityCustomFieldsInput {
    #[serde(default)]
    pub custom_fields: Map<String, Value>,
}

fn empty_arr() -> Value {
    json!([])
}

pub async fn index_bundles(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    let bundles = CustomFieldOptionBundle::query()
        .filter(CustomFieldOptionBundle::organization_id.eq(org.id))
        .order_by(CustomFieldOptionBundle::name.asc())
        .get()
        .await?;
    Ok(Json(json!({ "bundles": bundles })).into_response())
}

pub async fn store_bundle(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreOptionBundleInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, _) = input.into_parts();

    let name = form.name.trim().to_owned();
    let exists = CustomFieldOptionBundle::query()
        .filter(CustomFieldOptionBundle::organization_id.eq(org.id) & CustomFieldOptionBundle::name.eq(&name))
        .exists()
        .await?;
    if exists {
        invalid!(name => format!("An option bundle named '{name}' already exists."));
    }

    let bundle = create!(CustomFieldOptionBundle {
        organization_id: org.id,
        name: &name,
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        options: form.options,
    })
    .await?;

    Ok(Created(json!({ "bundle": bundle })).into_response())
}

pub async fn update_bundle(
    Authenticated(mut user): Authenticated<User>,
    mut bundle: CustomFieldOptionBundle,
    input: ValidRequest<UpdateOptionBundleInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(bundle.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, _) = input.into_parts();

    if let Sometimes::Present(name) = form.name {
        update!(bundle { name: name.trim() }).await?;
    }
    if let Sometimes::Present(desc) = form.description {
        update!(bundle {
            description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        })
        .await?;
    }
    if let Sometimes::Present(options) = form.options {
        update!(bundle { options }).await?;
    }

    Ok(Json(json!({ "bundle": bundle })).into_response())
}

pub async fn destroy_bundle(
    Authenticated(mut user): Authenticated<User>,
    bundle: CustomFieldOptionBundle,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(bundle.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    bundle.delete().await?;
    Ok(Json(json!({ "deleted": true })).into_response())
}

/// Detaches a CustomField from its Shared Option Bundle by copying the bundle's
/// options onto the field locally and clearing `option_bundle_id`.
pub async fn detach_bundle(
    Authenticated(mut user): Authenticated<User>,
    mut custom_field: CustomField,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(custom_field.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    if let Some(bid) = custom_field.option_bundle_id
        && let Some(bundle) = CustomFieldOptionBundle::find(bid).await?
    {
        update!(custom_field {
            options: bundle.options,
            option_bundle_id: None::<u64>,
        })
        .await?;
    } else {
        update!(custom_field {
            option_bundle_id: None::<u64>,
        })
        .await?;
    }

    Ok(Json(json!({
        "detached": true,
        "custom_field": custom_field,
    }))
    .into_response())
}

async fn authorize_entity_access(
    user: &User,
    org_id: u64,
    entity_type: &str,
    entity_id: u64,
    write: bool,
) -> laravel::Result<()> {
    match entity_type {
        "project" => {
            let project = Project::find_or_fail(entity_id).await?;
            laravel::abort_unless(project.organization_id == org_id, 404)?;
            if write {
                user.authorize(ProjectPolicy::administer, &project).await?;
            } else {
                user.authorize(ProjectPolicy::browse, &project).await?;
            }
        }
        "version" => {
            let version = Version::find_or_fail(entity_id).await?;
            let project = Project::find_or_fail(version.project_id).await?;
            laravel::abort_unless(project.organization_id == org_id, 404)?;
            if write {
                user.authorize(ProjectPolicy::administer, &project).await?;
            } else {
                user.authorize(ProjectPolicy::browse, &project).await?;
            }
        }
        "worklog" => {
            let worklog = Worklog::find_or_fail(entity_id).await?;
            let issue = Issue::find_or_fail(worklog.issue_id).await?;
            laravel::abort_unless(issue.organization_id == org_id, 404)?;
            if write {
                user.authorize(IssuePolicy::update, &issue).await?;
            } else {
                user.authorize(IssuePolicy::view, &issue).await?;
            }
        }
        _ => return Err(laravel::abort(404)),
    }
    Ok(())
}

pub async fn show_entity_values(
    Authenticated(mut user): Authenticated<User>,
    Params((entity_type, entity_id)): Params<(String, u64)>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    authorize_entity_access(&user, org.id, &entity_type, entity_id, false).await?;
    let values = CustomFieldService::load_entity_values(&entity_type, entity_id).await?;
    Ok(Json(json!({ "custom_fields": values })).into_response())
}

pub async fn sync_entity_values(
    Authenticated(mut user): Authenticated<User>,
    Params((entity_type, entity_id)): Params<(String, u64)>,
    input: ValidRequest<SyncEntityCustomFieldsInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    authorize_entity_access(&user, org.id, &entity_type, entity_id, true).await?;
    let (form, _) = input.into_parts();
    let values = CustomFieldService::sync_entity_values(org.id, &entity_type, entity_id, &form.custom_fields).await?;
    Ok(Json(json!({ "custom_fields": values })).into_response())
}
