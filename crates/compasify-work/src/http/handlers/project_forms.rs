use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde::Serialize;
use serde_json::{Value, json};

use super::components::ProjectPerson;
use crate::actions::forms::{
    fields_config_to_json, generate_public_token, generate_unique_slug, intake_fields, missing_required_intake_field,
    parse_and_validate_fields_config, project_form_to_dto, validate_default_reporter, validate_form_issue_type,
    visible_submissions,
};
use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::models::{
    Component, CustomField, CustomFieldContext, CustomFieldType, FormChannel, IssueType, Label, OrganizationMember,
    Priority, Project, ProjectForm, ProjectFormPolicy, ProjectPolicy, User, Version,
};
use crate::services::custom_fields::{CustomFieldService, is_people_field, parse_string_options};

#[derive(Clone, Debug, Serialize)]
pub struct FormCustomFieldDto {
    pub id: u64,
    pub organization_id: u64,
    pub name: String,
    pub field_key: String,
    pub field_type: CustomFieldType,
    pub description: Option<String>,
    pub options: Vec<String>,
    pub contexts: Vec<CustomFieldContext>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreProjectFormInput {
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(max_length(2000))]
    pub description: Option<String>,
    pub issue_type_id: u64,
    pub default_reporter_id: Option<u64>,
    #[serde(default = "empty_array")]
    pub fields_config: Value,
    #[serde(default = "default_true")]
    pub allow_attachments: bool,
    #[serde(default = "default_true")]
    pub internal_enabled: bool,
    #[serde(default)]
    pub public_enabled: bool,
    #[serde(default)]
    pub route_to_inbox: bool,
    pub blueprint_id: Option<u64>,
    #[validate(max_length(120))]
    pub blueprint_launch_date_field: Option<String>,
    #[serde(default = "empty_array")]
    pub allowed_email_domains: Value,
    #[serde(default)]
    pub branding_config: Value,
    #[serde(default = "empty_array")]
    pub branching_rules: Value,
    #[serde(default = "default_true")]
    pub is_active: bool,
    #[validate(max_length(2000))]
    pub confirmation_message: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProjectFormInput {
    #[validate(required, max_length(255))]
    pub title: Sometimes<String>,
    #[validate(max_length(2000))]
    pub description: Sometimes<Option<String>>,
    pub issue_type_id: Sometimes<u64>,
    pub default_reporter_id: Sometimes<Option<u64>>,
    pub fields_config: Sometimes<Value>,
    pub allow_attachments: Sometimes<bool>,
    pub internal_enabled: Sometimes<bool>,
    pub public_enabled: Sometimes<bool>,
    pub route_to_inbox: Sometimes<bool>,
    pub blueprint_id: Sometimes<Option<u64>>,
    pub blueprint_launch_date_field: Sometimes<Option<String>>,
    pub allowed_email_domains: Sometimes<Value>,
    pub branding_config: Sometimes<Value>,
    pub branching_rules: Sometimes<Value>,
    pub is_active: Sometimes<bool>,
    #[validate(max_length(2000))]
    pub confirmation_message: Sometimes<Option<String>>,
}

fn empty_array() -> Value {
    json!([])
}

fn default_true() -> bool {
    true
}

fn map_custom_field_dto(cf: CustomField) -> FormCustomFieldDto {
    let options = parse_string_options(&cf.options);
    FormCustomFieldDto {
        id: cf.id,
        organization_id: cf.organization_id,
        name: cf.name,
        field_key: cf.field_key,
        field_type: cf.field_type,
        description: cf.description,
        options,
        contexts: cf.contexts.to_vec(),
    }
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;

    let can_administer = user.can(ProjectPolicy::administer, &project).await?;
    let can_create_issues = user.can(ProjectPolicy::create_issues, &project).await?;

    let forms = ProjectForm::query()
        .filter(ProjectForm::project_id.eq(project.id) & ProjectForm::organization_id.eq(project.organization_id))
        .with(ProjectForm::issue_type)
        .order_by(ProjectForm::id.desc())
        .get()
        .await?;

    let (counts_map, submission_dtos) = visible_submissions(&user, &project, true).await?;

    let form_dtos: Vec<_> = forms
        .into_iter()
        .map(|f| {
            let cnt = counts_map.get(&f.id).copied().unwrap_or(0);
            let it = Some((*f.issue_type).clone());
            let mut form = project_form_to_dto(f, it, cnt);
            if !can_administer {
                for field in &mut form.fields_config {
                    field.default_value = None;
                }
            }
            form
        })
        .collect();

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "forms": form_dtos,
            "submissions": submission_dtos,
            "canAdminister": can_administer,
            "canCreateIssues": can_create_issues,
        }))
        .into_response());
    }

    let issue_types = IssueType::for_project(&project, &[]).await?;
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let users = if can_administer {
        form_people(&project).await?
    } else {
        Vec::new()
    };
    let labels = Label::query()
        .filter(Label::organization_id.eq(project.organization_id))
        .order_by(Label::name)
        .get()
        .await?;
    let components = Component::query()
        .filter(Component::project_id.eq(project.id))
        .order_by(Component::name)
        .get()
        .await?;
    let versions = Version::query()
        .filter(Version::project_id.eq(project.id))
        .order_by(Version::id.desc())
        .get()
        .await?;
    let custom_fields: Vec<FormCustomFieldDto> = if can_administer {
        CustomField::query()
            .filter(CustomField::organization_id.eq(project.organization_id))
            .with(CustomField::contexts)
            .order_by(CustomField::id)
            .get()
            .await?
            .into_iter()
            .map(map_custom_field_dto)
            .collect()
    } else {
        Vec::new()
    };

    Ok(inertia::render(
        "Projects/Forms",
        props! {
            "project" => project,
            "forms" => form_dtos,
            "submissions" => submission_dtos,
            "issueTypes" => issue_types,
            "priorities" => priorities,
            "users" => users,
            "labels" => labels,
            "components" => components,
            "versions" => versions,
            "customFields" => custom_fields,
            "canAdminister" => can_administer,
            "canCreateIssues" => can_create_issues,
        },
    )
    .into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let input = request.validate::<StoreProjectFormInput>().await?;

    let issue_type = validate_form_issue_type(&project, input.issue_type_id).await?;
    validate_default_reporter(project.organization_id, input.default_reporter_id).await?;
    let validated_fields = parse_and_validate_fields_config(
        &project,
        issue_type.id,
        input.is_active && input.internal_enabled,
        input.is_active && input.public_enabled,
        &input.fields_config,
    )
    .await?;

    let title = input.title.trim().to_owned();
    let description = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let confirmation_message = input
        .confirmation_message
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let slug = generate_unique_slug(project.id, &title, None).await?;
    let public_token = generate_public_token();
    let fields_json = fields_config_to_json(&validated_fields);

    let created = create!(ProjectForm {
        organization_id: project.organization_id,
        project_id: project.id,
        created_by: user.id,
        default_reporter_id: input.default_reporter_id,
        issue_type_id: issue_type.id,
        title: &title,
        description,
        slug: &slug,
        public_token: &public_token,
        fields_config: fields_json,
        allow_attachments: input.allow_attachments,
        internal_enabled: input.internal_enabled,
        public_enabled: input.public_enabled,
        route_to_inbox: input.route_to_inbox,
        blueprint_id: input.blueprint_id,
        blueprint_launch_date_field: input
            .blueprint_launch_date_field
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        allowed_email_domains: if input.allowed_email_domains.is_array() {
            input.allowed_email_domains
        } else {
            json!([])
        },
        branding_config: if input.branding_config.is_object() {
            input.branding_config
        } else {
            json!({})
        },
        branching_rules: if input.branching_rules.is_array() {
            input.branching_rules
        } else {
            json!([])
        },
        is_active: input.is_active,
        confirmation_message,
    })
    .await?;

    let dto = project_form_to_dto(created, Some(issue_type), 0);

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(dto).into_response());
    }

    inertia::flash("toast", format!("Form '{}' created.", dto.title))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut project_form: ProjectForm,
    request: Request,
) -> laravel::Result<Response> {
    if project_form.project_id != project.id || project_form.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    let input = request.validate::<UpdateProjectFormInput>().await?;

    // Validate ALL inputs before performing any DB writes so a 422 leaves zero partial changes.
    let next_issue_type_id = if let Sometimes::Present(issue_type_id) = input.issue_type_id {
        Some(validate_form_issue_type(&project, issue_type_id).await?.id)
    } else {
        None
    };

    if let Sometimes::Present(default_reporter_id) = input.default_reporter_id {
        validate_default_reporter(project.organization_id, default_reporter_id).await?;
    }

    let issue_type_id = next_issue_type_id.unwrap_or(project_form.issue_type_id);
    let active = match input.is_active {
        Sometimes::Present(active) => active,
        Sometimes::Missing => project_form.is_active,
    };
    let internal_enabled = active
        && match input.internal_enabled {
            Sometimes::Present(enabled) => enabled,
            Sometimes::Missing => project_form.internal_enabled,
        };
    let public_enabled = active
        && match input.public_enabled {
            Sometimes::Present(enabled) => enabled,
            Sometimes::Missing => project_form.public_enabled,
        };
    let next_fields_json = if let Sometimes::Present(ref fields_val) = input.fields_config {
        let validated_fields =
            parse_and_validate_fields_config(&project, issue_type_id, internal_enabled, public_enabled, fields_val)
                .await?;
        Some(fields_config_to_json(&validated_fields))
    } else {
        if next_issue_type_id.is_some()
            || matches!(input.is_active, Sometimes::Present(true))
            || matches!(input.internal_enabled, Sometimes::Present(true))
            || matches!(input.public_enabled, Sometimes::Present(true))
        {
            parse_and_validate_fields_config(
                &project,
                issue_type_id,
                internal_enabled,
                public_enabled,
                &project_form.fields_config,
            )
            .await?;
        }
        None
    };

    let next_title_slug = if let Sometimes::Present(ref raw_title) = input.title {
        let title = raw_title.trim().to_owned();
        let slug = generate_unique_slug(project.id, &title, Some(project_form.id)).await?;
        Some((title, slug))
    } else {
        None
    };

    let next_description = match input.description {
        Sometimes::Present(ref desc) => Some(
            desc.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        ),
        Sometimes::Missing => None,
    };

    let next_confirmation_message = match input.confirmation_message {
        Sometimes::Present(ref msg) => Some(
            msg.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        ),
        Sometimes::Missing => None,
    };

    db::transaction(async |_| {
        if let Some(issue_type_id) = next_issue_type_id {
            update!(project_form { issue_type_id }).await?;
        }
        if let Sometimes::Present(default_reporter_id) = input.default_reporter_id {
            update!(project_form { default_reporter_id }).await?;
        }
        if let Some(fields_config) = next_fields_json {
            update!(project_form { fields_config }).await?;
        }
        if let Some((ref title, ref slug)) = next_title_slug {
            update!(project_form {
                title: title.as_str(),
                slug: slug.as_str(),
            })
            .await?;
        }
        if let Some(description) = next_description {
            update!(project_form { description }).await?;
        }
        if let Some(confirmation_message) = next_confirmation_message {
            update!(project_form { confirmation_message }).await?;
        }
        if let Sometimes::Present(allow_attachments) = input.allow_attachments {
            update!(project_form { allow_attachments }).await?;
        }
        if let Sometimes::Present(internal_enabled) = input.internal_enabled {
            update!(project_form { internal_enabled }).await?;
        }
        if let Sometimes::Present(public_enabled) = input.public_enabled {
            update!(project_form { public_enabled }).await?;
        }
        if let Sometimes::Present(route_to_inbox) = input.route_to_inbox {
            update!(project_form { route_to_inbox }).await?;
        }
        if let Sometimes::Present(blueprint_id) = input.blueprint_id {
            update!(project_form { blueprint_id }).await?;
        }
        if let Sometimes::Present(blueprint_launch_date_field) = input.blueprint_launch_date_field {
            update!(project_form {
                blueprint_launch_date_field,
            })
            .await?;
        }
        if let Sometimes::Present(allowed_email_domains) = input.allowed_email_domains {
            update!(project_form { allowed_email_domains }).await?;
        }
        if let Sometimes::Present(branding_config) = input.branding_config {
            update!(project_form { branding_config }).await?;
        }
        if let Sometimes::Present(branching_rules) = input.branching_rules {
            update!(project_form { branching_rules }).await?;
        }
        if let Sometimes::Present(is_active) = input.is_active {
            update!(project_form { is_active }).await?;
        }
        Ok(())
    })
    .await?;

    let issue_type = IssueType::find(project_form.issue_type_id).await?;
    let (counts, _) = visible_submissions(&user, &project, false).await?;
    let sub_count = counts.get(&project_form.id).copied().unwrap_or_default();
    let dto = project_form_to_dto(project_form, issue_type, sub_count);

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(dto).into_response());
    }

    inertia::flash("toast", format!("Form '{}' updated.", dto.title))?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    project_form: ProjectForm,
    request: Request,
) -> laravel::Result<Response> {
    if project_form.project_id != project.id || project_form.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    project_form.delete().await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Form deleted.")?;
    Ok(Redirect::back().into_response())
}

pub async fn show_internal(
    Authenticated(user): Authenticated<User>,
    project: Project,
    project_form: ProjectForm,
    request: Request,
) -> laravel::Result<Response> {
    if project_form.project_id != project.id || project_form.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectFormPolicy::submit_internal, &project_form)
        .await?;

    if !project_form.is_active || project.is_archived() {
        return Err(laravel::abort(404));
    }
    if !project_form.internal_enabled {
        return Err(laravel::abort(403));
    }

    ensure_organization_metadata_defaults(project.organization_id).await?;
    let issue_type = IssueType::first_where(
        IssueType::id.eq(project_form.issue_type_id) & IssueType::organization_id.eq(project.organization_id),
    )
    .await?
    .or_abort(404)?;

    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .order_by(Priority::rank)
        .get()
        .await?;
    let labels = Label::query()
        .filter(Label::organization_id.eq(project.organization_id))
        .order_by(Label::name)
        .get()
        .await?;
    let components = Component::query()
        .filter(Component::project_id.eq(project.id))
        .order_by(Component::name)
        .get()
        .await?;
    let versions = Version::query()
        .filter(Version::project_id.eq(project.id))
        .order_by(Version::id.desc())
        .get()
        .await?;
    let applicable = CustomFieldService::issue_fields(&project, issue_type.id, "create").await?;
    let fields = intake_fields(&project_form.fields_config, &applicable, FormChannel::Internal);
    if missing_required_intake_field(&fields, &applicable, FormChannel::Internal).is_some() {
        return Err(laravel::abort(404));
    }
    let custom_fields: Vec<_> = applicable
        .into_iter()
        .filter(|field| {
            fields
                .iter()
                .any(|config| !config.hidden && config.source == "custom" && config.custom_id() == Some(field.id))
        })
        .collect();
    let users = if fields
        .iter()
        .any(|field| !field.hidden && field.field_key == "assignee_id")
        || custom_fields.iter().any(|field| is_people_field(field.field_type))
    {
        form_people(&project).await?
    } else {
        Vec::new()
    };
    let custom_fields: Vec<_> = custom_fields
        .into_iter()
        .map(|field| {
            json!({
                "id": field.id, "name": field.name, "field_type": field.field_type,
                "description": field.description, "options": field.options,
            })
        })
        .collect();

    let submit_url = format!("/projects/{}/forms/{}/submit", project.id, project_form.id);
    let mut form_dto = project_form_to_dto(project_form, Some(issue_type.clone()), 0);
    form_dto.fields_config = fields.into_iter().filter(|field| !field.hidden).collect();

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "project": project,
            "form": form_dto,
            "issueType": issue_type,
            "metadata": {
                "priorities": priorities,
                "users": users,
                "labels": labels,
                "components": components,
                "versions": versions,
                "customFields": custom_fields,
            },
            "submitUrl": submit_url,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Forms/Submit",
        props! {
            "project" => project,
            "form" => form_dto,
            "issueType" => issue_type,
            "metadata" => json!({
                "priorities": priorities,
                "users": users,
                "labels": labels,
                "components": components,
                "versions": versions,
                "customFields": custom_fields,
            }),
            "submitUrl" => submit_url,
        },
    )
    .into_response())
}

async fn form_people(project: &Project) -> laravel::Result<Vec<ProjectPerson>> {
    Ok(OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?
        .into_iter()
        .map(|member| ProjectPerson::from(&*member.user))
        .collect())
}

pub async fn submit_internal(
    Authenticated(user): Authenticated<User>,
    project: Project,
    project_form: ProjectForm,
    request: Request,
) -> laravel::Result<Response> {
    // Check nested ownership, ProjectPolicy, active/archived status, and channel toggle BEFORE validating body.
    if project_form.project_id != project.id || project_form.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectFormPolicy::submit_internal, &project_form)
        .await?;

    if !project_form.is_active || project.is_archived() {
        return Err(laravel::abort(404));
    }
    if !project_form.internal_enabled {
        return Err(laravel::abort(403));
    }

    crate::actions::forms::submit::submit_form(&project, &project_form, FormChannel::Internal, Some(&user), request)
        .await
}

#[derive(serde::Serialize, serde::Deserialize)]
struct FormYamlSpec {
    title: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    issue_type_slug: Option<String>,
    #[serde(default)]
    route_to_inbox: bool,
    #[serde(default = "default_true")]
    allow_attachments: bool,
    #[serde(default = "default_true")]
    internal_enabled: bool,
    #[serde(default)]
    public_enabled: bool,
    #[serde(default)]
    allowed_email_domains: Vec<String>,
    #[serde(default)]
    blueprint_id: Option<u64>,
    #[serde(default)]
    blueprint_launch_date_field: Option<String>,
    #[serde(default)]
    fields_config: Value,
    #[serde(default)]
    branching_rules: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ImportFormYamlInput {
    #[validate(required)]
    pub yaml: String,
}

pub async fn export_yaml(
    Authenticated(user): Authenticated<User>,
    project: Project,
    project_form: ProjectForm,
) -> laravel::Result<Json<Value>> {
    if project_form.project_id != project.id || project_form.organization_id != project.organization_id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::browse, &project).await?;
    let issue_type_slug = IssueType::find(project_form.issue_type_id).await?.map(|t| t.slug);
    let domains: Vec<String> = project_form
        .allowed_email_domains
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    let spec = FormYamlSpec {
        title: project_form.title,
        description: project_form.description,
        issue_type_slug,
        route_to_inbox: project_form.route_to_inbox,
        allow_attachments: project_form.allow_attachments,
        internal_enabled: project_form.internal_enabled,
        public_enabled: project_form.public_enabled,
        allowed_email_domains: domains,
        blueprint_id: project_form.blueprint_id,
        blueprint_launch_date_field: project_form.blueprint_launch_date_field,
        fields_config: project_form.fields_config,
        branching_rules: project_form.branching_rules,
    };
    let yaml = serde_yml::to_string(&spec).map_err(|e| laravel::Error::msg(format!("YAML encode error: {e}")))?;
    Ok(Json(json!({ "yaml": yaml })))
}

pub async fn import_yaml(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<ImportFormYamlInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let spec: FormYamlSpec = serde_yml::from_str(&input.yaml)
        .map_err(|e| laravel::abort_with(422, format!("Invalid form YAML: {e}")))?;
    let title = spec.title.trim().to_owned();
    if title.is_empty() {
        return Err(laravel::abort_with(422, "YAML form title is required."));
    }
    let issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id))
        .order_by(IssueType::id.asc())
        .get()
        .await?;
    let issue_type = spec
        .issue_type_slug
        .as_deref()
        .and_then(|slug| issue_types.iter().find(|t| t.slug.eq_ignore_ascii_case(slug)))
        .or_else(|| issue_types.iter().find(|t| !t.is_subtask))
        .or_else(|| issue_types.first())
        .cloned()
        .or_abort(404)?;

    let slug = generate_unique_slug(project.id, &title, None).await?;
    let public_token = generate_public_token();
    let created = create!(ProjectForm {
        organization_id: project.organization_id,
        project_id: project.id,
        created_by: user.id,
        issue_type_id: issue_type.id,
        title: &title,
        description: spec.description,
        slug: &slug,
        public_token: &public_token,
        fields_config: if spec.fields_config.is_array() {
            spec.fields_config
        } else {
            json!([])
        },
        allow_attachments: spec.allow_attachments,
        internal_enabled: spec.internal_enabled,
        public_enabled: spec.public_enabled,
        route_to_inbox: spec.route_to_inbox,
        blueprint_id: spec.blueprint_id,
        blueprint_launch_date_field: spec.blueprint_launch_date_field,
        allowed_email_domains: json!(spec.allowed_email_domains),
        branding_config: json!({}),
        branching_rules: if spec.branching_rules.is_array() {
            spec.branching_rules
        } else {
            json!([])
        },
        is_active: true,
    })
    .await?;

    let dto = project_form_to_dto(created, Some(issue_type), 0);
    Ok(Created(json!({ "form": dto })))
}
