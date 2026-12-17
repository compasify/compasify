use laravel::db;
use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::models::{
    CustomField, CustomFieldContext, CustomFieldEntityScope, CustomFieldType, IssueType, OrganizationPolicy, Project,
    ProjectPolicy, User,
};
use crate::services::formula_engine::{evaluate_formula, recalculate_project_computed_fields};

#[derive(Serialize)]
pub struct CustomFieldDto {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub field_key: String,
    pub field_type: CustomFieldType,
    pub description: Option<String>,
    pub options: Value,
    pub formula_config: Value,
    pub is_computed: bool,
    pub option_bundle_id: Option<u64>,
    pub entity_scope: CustomFieldEntityScope,
    pub contexts: Vec<CustomFieldContext>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

#[laravel::input]
#[derive(Clone, Debug)]
pub struct CustomFieldContextInput {
    pub project_ids: Option<Value>,
    pub issue_type_ids: Option<Value>,
    pub default_value: Option<Value>,
    #[serde(default)]
    pub is_required: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCustomFieldInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(80))]
    pub field_key: Option<String>,
    pub field_type: CustomFieldType,
    #[validate(max_length(500))]
    pub description: Option<String>,
    #[serde(default = "empty_array")]
    pub options: Value,
    #[serde(default = "empty_object")]
    pub formula_config: Value,
    pub option_bundle_id: Option<u64>,
    #[serde(default)]
    pub entity_scope: CustomFieldEntityScope,
    #[serde(default)]
    pub contexts: Vec<CustomFieldContextInput>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateCustomFieldInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub options: Sometimes<Value>,
    pub formula_config: Sometimes<Value>,
    pub option_bundle_id: Sometimes<Option<u64>>,
    pub contexts: Option<Vec<CustomFieldContextInput>>,
}

fn empty_array() -> Value {
    json!([])
}

fn empty_object() -> Value {
    json!({})
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::view, &org).await?;
    ensure_organization_metadata_defaults(org.id).await?;

    let can_manage = user.can(OrganizationPolicy::manage_schemes, &org).await?;

    let fields = CustomField::query()
        .filter(CustomField::organization_id.eq(org.id))
        .with(CustomField::contexts)
        .order_by(CustomField::id)
        .get()
        .await?;
    let field_dtos: Vec<CustomFieldDto> = fields
        .into_iter()
        .map(|f| CustomFieldDto {
            id: f.id,
            organization_id: f.organization_id,
            name: f.name,
            field_key: f.field_key,
            field_type: f.field_type,
            description: f.description,
            options: f.options,
            formula_config: f.formula_config,
            is_computed: f.is_computed || matches!(f.field_type, CustomFieldType::Formula | CustomFieldType::Rollup),
            option_bundle_id: f.option_bundle_id,
            entity_scope: f.entity_scope,
            contexts: f.contexts.to_vec(),
            created_at: f.created_at,
            updated_at: f.updated_at,
        })
        .collect();

    let projects = Project::query()
        .filter(Project::organization_id.eq(org.id))
        .order_by(Project::name)
        .get()
        .await?;
    let issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id))
        .order_by(IssueType::hierarchy_level.desc())
        .order_by(IssueType::id)
        .get()
        .await?;

    Ok(inertia::render(
        "Admin/CustomFields",
        props! {
            "organization" => org,
            "customFields" => field_dtos,
            "projects" => projects,
            "issueTypes" => issue_types,
            "canManage" => can_manage,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<StoreCustomFieldInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    let name = form.name.trim().to_owned();
    let base_key = form
        .field_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let slug = name.slug().replace('-', "_");
            if slug.is_empty() {
                "custom_field".to_owned()
            } else {
                slug
            }
        });

    let exists = CustomField::query()
        .filter(CustomField::organization_id.eq(org.id) & CustomField::field_key.eq(&base_key))
        .exists()
        .await?;
    if exists {
        invalid!(field_key => format!("A custom field with key '{base_key}' already exists."));
    }

    let is_computed = matches!(form.field_type, CustomFieldType::Formula | CustomFieldType::Rollup);
    if form.field_type == CustomFieldType::Formula {
        let expr = form
            .formula_config
            .get("expression")
            .and_then(Value::as_str)
            .unwrap_or("");
        if expr.trim().is_empty() {
            invalid!(formula_config => "Formula custom fields require a non-empty expression.");
        }
        if let Err(err) = evaluate_formula(expr, &std::collections::HashMap::new()) {
            invalid!(formula_config => format!("Invalid formula expression: {err}"));
        }
    }

    let cf = db::transaction(async |_| {
        let cf = create!(CustomField {
            organization_id: org.id,
            name: &name,
            field_key: &base_key,
            field_type: form.field_type,
            description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            options: form.options.clone(),
            formula_config: form.formula_config.clone(),
            is_computed,
            option_bundle_id: form.option_bundle_id,
            entity_scope: form.entity_scope,
        })
        .await?;

        for ctx in &form.contexts {
            create!(CustomFieldContext {
                custom_field_id: cf.id,
                project_ids: ctx.project_ids.clone(),
                issue_type_ids: ctx.issue_type_ids.clone(),
                default_value: ctx.default_value.clone(),
                is_required: ctx.is_required,
            })
            .await?;
        }

        Ok(cf)
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        let mut loaded = CustomField::find_or_fail(cf.id).await?;
        loaded.load(CustomField::contexts).await?;
        return Ok(Created(json!({
            "id": loaded.id,
            "name": loaded.name,
            "field_key": loaded.field_key,
            "field_type": loaded.field_type,
            "formula_config": loaded.formula_config,
            "is_computed": loaded.is_computed,
            "option_bundle_id": loaded.option_bundle_id,
            "entity_scope": loaded.entity_scope,
            "contexts": *loaded.contexts,
        }))
        .into_response());
    }

    inertia::flash("toast", format!("Custom field '{}' created.", cf.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    mut custom_field: CustomField,
    input: ValidRequest<UpdateCustomFieldInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if custom_field.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    let (form, request) = input.into_parts();

    db::transaction(async |_| {
        if let Sometimes::Present(ref name) = form.name {
            update!(custom_field { name: name.trim() }).await?;
        }
        if let Sometimes::Present(ref desc) = form.description {
            update!(custom_field {
                description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            })
            .await?;
        }
        if let Sometimes::Present(ref opts) = form.options {
            update!(custom_field { options: opts.clone() }).await?;
        }
        if let Sometimes::Present(opt_bid) = form.option_bundle_id {
            update!(custom_field {
                option_bundle_id: opt_bid,
            })
            .await?;
        }
        if let Sometimes::Present(ref fcfg) = form.formula_config {
            if custom_field.field_type == CustomFieldType::Formula {
                let expr = fcfg.get("expression").and_then(Value::as_str).unwrap_or("");
                if !expr.trim().is_empty()
                    && let Err(err) = evaluate_formula(expr, &std::collections::HashMap::new())
                {
                    invalid!(formula_config => format!("Invalid formula expression: {err}"));
                }
            }
            update!(custom_field {
                formula_config: fcfg.clone(),
            })
            .await?;
        }
        if let Some(ref contexts) = form.contexts {
            let cfid = custom_field.id as i64;
            db::query!("DELETE FROM custom_field_contexts WHERE custom_field_id = {cfid}")
                .delete()
                .await?;
            for ctx in contexts {
                create!(CustomFieldContext {
                    custom_field_id: custom_field.id,
                    project_ids: ctx.project_ids.clone(),
                    issue_type_ids: ctx.issue_type_ids.clone(),
                    default_value: ctx.default_value.clone(),
                    is_required: ctx.is_required,
                })
                .await?;
            }
        }
        Ok(())
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "id": custom_field.id, "updated": true })).into_response());
    }

    inertia::flash("toast", "Custom field updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    custom_field: CustomField,
    request: Request,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    if custom_field.organization_id != org.id {
        return Err(laravel::abort(404));
    }
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;

    custom_field.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Custom field deleted.")?;
    Ok(Redirect::back().into_response())
}

pub async fn recalculate_project(
    Authenticated(user): Authenticated<User>,
    project: Project,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let updated = recalculate_project_computed_fields(project.organization_id, project.id).await?;
    Ok(Json(json!({
        "project_id": project.id,
        "recalculated_issues": updated,
    }))
    .into_response())
}
