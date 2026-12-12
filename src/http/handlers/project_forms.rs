use std::collections::HashMap;

use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::forms::{
    fields_config_to_json, generate_public_token, generate_unique_slug, parse_and_validate_fields_config,
    project_form_to_dto, submission_to_dto, validate_default_reporter, validate_form_issue_type,
};
use crate::actions::organizations::bootstrap::ensure_organization_metadata_defaults;
use crate::models::{
    Component, CustomField, CustomFieldContext, CustomFieldType, FormChannel, FormSubmission, Issue, IssueType, Label,
    OrganizationMember, Priority, Project, ProjectForm, ProjectFormPolicy, ProjectPolicy, User, UserSummary, Version,
};
use crate::services::custom_fields::parse_string_options;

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

#[derive(db::FromRow)]
struct FormSubmissionCountRow {
    project_form_id: i64,
    cnt: i64,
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

    let pid = project.id as i64;
    let count_rows = db::query!(
        "SELECT project_form_id, COUNT(*)::bigint AS cnt
         FROM form_submissions
         WHERE project_id = {pid}
         GROUP BY project_form_id"
    )
    .select_as::<FormSubmissionCountRow>()
    .await?;
    let counts_map: HashMap<u64, usize> = count_rows
        .into_iter()
        .map(|r| (r.project_form_id as u64, r.cnt.max(0) as usize))
        .collect();

    let form_dtos: Vec<_> = forms
        .into_iter()
        .map(|f| {
            let cnt = counts_map.get(&f.id).copied().unwrap_or(0);
            let it = Some((*f.issue_type).clone());
            project_form_to_dto(f, it, cnt)
        })
        .collect();

    let raw_submissions = FormSubmission::query()
        .filter(FormSubmission::project_id.eq(project.id) & FormSubmission::organization_id.eq(project.organization_id))
        .order_by(FormSubmission::id.desc())
        .limit(50)
        .get()
        .await?;

    let issue_ids: Vec<u64> = raw_submissions.iter().filter_map(|s| s.issue_id).collect();
    let issue_key_map: HashMap<u64, String> = if issue_ids.is_empty() {
        HashMap::new()
    } else {
        Issue::query()
            .filter(Issue::id.is_in(issue_ids))
            .get()
            .await?
            .into_iter()
            .map(|i| (i.id, i.key))
            .collect()
    };

    let submission_dtos: Vec<_> = raw_submissions
        .into_iter()
        .map(|s| {
            let key = s.issue_id.and_then(|iid| issue_key_map.get(&iid).cloned());
            submission_to_dto(s, key)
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
    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let users: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();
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
    let custom_fields: Vec<FormCustomFieldDto> = CustomField::query()
        .filter(CustomField::organization_id.eq(project.organization_id))
        .with(CustomField::contexts)
        .order_by(CustomField::id)
        .get()
        .await?
        .into_iter()
        .map(map_custom_field_dto)
        .collect();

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
    let validated_fields = parse_and_validate_fields_config(project.organization_id, &input.fields_config).await?;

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

    let next_fields_json = if let Sometimes::Present(ref fields_val) = input.fields_config {
        let validated_fields = parse_and_validate_fields_config(project.organization_id, fields_val).await?;
        Some(fields_config_to_json(&validated_fields))
    } else {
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
        if let Sometimes::Present(is_active) = input.is_active {
            update!(project_form { is_active }).await?;
        }
        Ok(())
    })
    .await?;

    let issue_type = IssueType::find(project_form.issue_type_id).await?;
    let sub_count = FormSubmission::query()
        .filter(FormSubmission::project_form_id.eq(project_form.id))
        .count()
        .await? as usize;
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
    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let users: Vec<UserSummary> = org_members.into_iter().map(|m| m.user.to_summary()).collect();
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
    let custom_fields: Vec<FormCustomFieldDto> = CustomField::query()
        .filter(CustomField::organization_id.eq(project.organization_id))
        .with(CustomField::contexts)
        .order_by(CustomField::id)
        .get()
        .await?
        .into_iter()
        .map(map_custom_field_dto)
        .collect();

    let submit_url = format!("/projects/{}/forms/{}/submit", project.id, project_form.id);
    let form_dto = project_form_to_dto(project_form, Some(issue_type.clone()), 0);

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
