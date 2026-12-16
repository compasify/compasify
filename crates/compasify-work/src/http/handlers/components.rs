use std::collections::HashMap;

use laravel::db;
use laravel::http::Created;
use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde::Serialize;

use crate::models::{Component, OrganizationMember, Project, ProjectPolicy, User};
use crate::services::issue_security::IssueSecurityService;

#[derive(Serialize)]
pub struct ProjectPerson {
    pub id: u64,
    pub name: String,
}

impl From<&User> for ProjectPerson {
    fn from(user: &User) -> Self {
        Self {
            id: user.id,
            name: user.name.clone(),
        }
    }
}

#[derive(Serialize)]
pub struct ComponentDto {
    pub id: u64,
    pub project_id: u64,
    pub name: String,
    pub description: Option<String>,
    pub lead_id: Option<u64>,
    lead: Option<ProjectPerson>,
    pub default_assignee_type: String,
    pub issue_count: i64,
}

#[derive(db::FromRow)]
struct ComponentCountRow {
    component_id: i64,
    cnt: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreComponentInput {
    #[validate(required, max_length(100))]
    pub name: String,
    #[validate(max_length(500))]
    pub description: Option<String>,
    pub lead_id: Option<u64>,
    #[serde(default = "default_assignee_type")]
    pub default_assignee_type: String,
}

fn default_assignee_type() -> String {
    "project_default".to_owned()
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateComponentInput {
    #[validate(required, max_length(100))]
    pub name: Sometimes<String>,
    #[validate(max_length(500))]
    pub description: Sometimes<Option<String>>,
    pub lead_id: Sometimes<Option<u64>>,
    pub default_assignee_type: Sometimes<String>,
}

pub async fn index(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;

    let components = Component::query()
        .filter(Component::project_id.eq(project.id))
        .with(Component::lead)
        .order_by(Component::name)
        .get()
        .await?;

    let pid = project.id as i64;
    let mut next_parameter = 2;
    let (security_filter, security_bindings) = IssueSecurityService::sql_filter_for_user(
        user.id,
        project.organization_id,
        std::slice::from_ref(&project),
        &mut next_parameter,
    )
    .await?;
    let counts_sql = format!(
        "SELECT ic.component_id, COUNT(*)::bigint AS cnt
         FROM issue_components ic
         INNER JOIN components c ON c.id = ic.component_id
         INNER JOIN issues i ON i.id = ic.issue_id AND i.project_id = c.project_id
         WHERE c.project_id = $1 AND i.archived_at IS NULL AND i.deleted_at IS NULL AND {security_filter}
         GROUP BY ic.component_id"
    );
    let connection = db::default_connection()?;
    let mut counts_query = connection.query(db::AssertSqlSafe(counts_sql)).bind(pid);
    for value in security_bindings {
        counts_query = counts_query.bind(value);
    }
    let counts_rows = counts_query.select_as::<ComponentCountRow>().await?;
    let counts_map: HashMap<u64, i64> = counts_rows
        .into_iter()
        .map(|r| (r.component_id as u64, r.cnt))
        .collect();

    let dtos: Vec<ComponentDto> = components
        .into_iter()
        .map(|c| {
            let issue_count = counts_map.get(&c.id).copied().unwrap_or(0);
            let lead = c.lead.as_ref().map(ProjectPerson::from);
            ComponentDto {
                id: c.id,
                project_id: c.project_id,
                name: c.name,
                description: c.description,
                lead_id: c.lead_id,
                lead,
                default_assignee_type: c.default_assignee_type,
                issue_count,
            }
        })
        .collect();

    let users: Vec<ProjectPerson> = if can_administer {
        OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(project.organization_id))
            .with(OrganizationMember::user)
            .get()
            .await?
            .into_iter()
            .map(|member| ProjectPerson::from(&*member.user))
            .collect()
    } else {
        Vec::new()
    };

    Ok(inertia::render(
        "Projects/Components",
        props! {
            "project" => project,
            "components" => dtos,
            "users" => users,
            "canAdminister" => can_administer,
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreComponentInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    let name = form.name.trim().to_owned();
    let exists = Component::query()
        .filter(Component::project_id.eq(project.id) & Component::name.eq(&name))
        .exists()
        .await?;
    if exists {
        invalid!(name => "A component with this name already exists in this project.");
    }

    if let Some(lid) = form.lead_id {
        let valid_member = OrganizationMember::query()
            .filter(
                OrganizationMember::organization_id.eq(project.organization_id) & OrganizationMember::user_id.eq(lid),
            )
            .exists()
            .await?;
        if !valid_member {
            invalid!(lead_id => "Component lead must be a member of this organization.");
        }
    }

    let assignee_type = normalize_assignee_type(&form.default_assignee_type)?;

    let component = create!(Component {
        project_id: project.id,
        name: &name,
        description: form.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        lead_id: form.lead_id,
        default_assignee_type: assignee_type,
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(component).into_response());
    }

    inertia::flash("toast", format!("Component '{}' created.", component.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut component: Component,
    input: ValidRequest<UpdateComponentInput>,
) -> laravel::Result<Response> {
    if component.project_id != project.id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    let (form, request) = input.into_parts();

    db::transaction(async |_| {
        if let Sometimes::Present(ref name) = form.name {
            let trimmed = name.trim();
            if trimmed != component.name {
                let exists = Component::query()
                    .filter(
                        Component::project_id.eq(project.id)
                            & Component::name.eq(trimmed)
                            & Component::id.ne(component.id),
                    )
                    .exists()
                    .await?;
                if exists {
                    invalid!(name => "A component with this name already exists.");
                }
                update!(component { name: trimmed }).await?;
            }
        }
        if let Sometimes::Present(ref desc) = form.description {
            update!(component {
                description: desc.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            })
            .await?;
        }
        if let Sometimes::Present(lead_id) = form.lead_id {
            if let Some(lid) = lead_id {
                let valid_member = OrganizationMember::query()
                    .filter(
                        OrganizationMember::organization_id.eq(project.organization_id)
                            & OrganizationMember::user_id.eq(lid),
                    )
                    .exists()
                    .await?;
                if !valid_member {
                    invalid!(lead_id => "Component lead must be a member of this organization.");
                }
            }
            update!(component { lead_id }).await?;
        }
        if let Sometimes::Present(ref dat) = form.default_assignee_type {
            let normalized = normalize_assignee_type(dat)?;
            update!(component {
                default_assignee_type: normalized,
            })
            .await?;
        }
        Ok(())
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(component).into_response());
    }

    inertia::flash("toast", "Component updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    component: Component,
) -> laravel::Result<Redirect> {
    if component.project_id != project.id {
        return Err(laravel::abort(404));
    }
    user.authorize(ProjectPolicy::administer, &project).await?;
    component.delete().await?;
    inertia::flash("toast", "Component deleted.")?;
    Ok(Redirect::back())
}

fn normalize_assignee_type(raw: &str) -> laravel::Result<&'static str> {
    match raw {
        "project_default" => Ok("project_default"),
        "component_lead" => Ok("component_lead"),
        "project_lead" => Ok("project_lead"),
        "unassigned" => Ok("unassigned"),
        _ => invalid!(default_assignee_type => "Invalid default assignee type."),
    }
}
