use std::collections::HashMap;

use laravel::http::Created;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use laravel::validation::Sometimes;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_issue};
use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::actions::projects::create::{CreateProjectParams, create_project};
use crate::models::{
    BlueprintStatus, DefaultAssignee, Issue, IssueChecklistItem, IssueLink, IssueLinkType, IssueType,
    OrganizationMember, OrganizationPolicy, Priority, Project, ProjectBlueprint, ProjectPolicy, ProjectTemplate, User,
};

#[derive(Debug, Deserialize)]
struct StagedTaskSpec {
    ref_id: String,
    summary: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    issue_type_slug: Option<String>,
    #[serde(default)]
    priority_slug: Option<String>,
    #[serde(default)]
    parent_ref: Option<String>,
    #[serde(default)]
    offset_days: i64,
    #[serde(default)]
    duration_days: Option<i64>,
    #[serde(default)]
    role_placeholder: Option<String>,
    #[serde(default)]
    checklist: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct StagedLinkSpec {
    from_ref: String,
    to_ref: String,
    #[serde(default)]
    link_type: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct StagingDataSpec {
    #[serde(default)]
    tasks: Vec<StagedTaskSpec>,
    #[serde(default)]
    links: Vec<StagedLinkSpec>,
    #[serde(default)]
    #[allow(dead_code)]
    roles: Vec<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreBlueprintInput {
    #[validate(required, max_length(140))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    #[serde(default = "default_template")]
    pub template: ProjectTemplate,
    #[serde(default)]
    pub status: BlueprintStatus,
    #[serde(default)]
    pub staging_data: Value,
}

fn default_template() -> ProjectTemplate {
    ProjectTemplate::Scrum
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateBlueprintInput {
    #[validate(required, max_length(140))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub description: Sometimes<Option<String>>,
    pub template: Sometimes<ProjectTemplate>,
    pub status: Sometimes<BlueprintStatus>,
    pub staging_data: Sometimes<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LaunchBlueprintInput {
    pub target_project_id: Option<u64>,
    #[transform(uppercase)]
    #[validate(max_length(10))]
    pub key: Option<String>,
    #[validate(max_length(120))]
    pub name: Option<String>,
    pub launch_date: Option<Date>,
    #[serde(default)]
    pub role_mappings: HashMap<String, u64>,
}

pub async fn index(Authenticated(mut user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let blueprints = ProjectBlueprint::query()
        .filter(ProjectBlueprint::organization_id.eq(org.id))
        .order_by(ProjectBlueprint::id.desc())
        .get()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "blueprints": blueprints })).into_response());
    }

    let members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let users: Vec<_> = members.into_iter().map(|m| m.user.to_summary()).collect();

    Ok(inertia::render(
        "Projects/Blueprints",
        props! {
            "organization" => org,
            "blueprints" => blueprints,
            "users" => users,
        },
    )
    .into_response())
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreBlueprintInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::create_project, &org).await?;

    let staging_data = if input.staging_data.is_null() {
        json!({ "tasks": [], "links": [], "roles": [] })
    } else {
        input.staging_data
    };

    let bp = create!(ProjectBlueprint {
        organization_id: org.id,
        name: input.name.trim(),
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        template: input.template,
        status: input.status,
        staging_data,
        created_by: Some(user.id),
    })
    .await?;

    Ok(Created(json!({ "blueprint": bp })))
}

pub async fn update_blueprint(
    Authenticated(mut user): Authenticated<User>,
    mut blueprint: ProjectBlueprint,
    Valid(input): Valid<UpdateBlueprintInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(blueprint.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::create_project, &org).await?;

    if let Sometimes::Present(name) = input.name {
        update!(blueprint { name: name.trim() }).await?;
    }
    if let Sometimes::Present(description) = input.description {
        update!(blueprint { description }).await?;
    }
    if let Sometimes::Present(template) = input.template {
        update!(blueprint { template }).await?;
    }
    if let Sometimes::Present(status) = input.status {
        update!(blueprint { status }).await?;
    }
    if let Sometimes::Present(staging_data) = input.staging_data {
        update!(blueprint { staging_data }).await?;
    }

    Ok(Json(json!({ "blueprint": blueprint })))
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    blueprint: ProjectBlueprint,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(blueprint.organization_id == org.id, 404)?;
    user.authorize(OrganizationPolicy::create_project, &org).await?;
    blueprint.delete().await?;
    Ok(Json(json!({ "deleted": true })))
}

/// Launches an isolated staging blueprint into a brand-new or existing live project:
/// computes dates relative to `launch_date`, maps placeholder roles to real users,
/// sets parent hierarchy, creates checklists, and wires staged dependencies.
pub async fn launch(
    Authenticated(mut user): Authenticated<User>,
    blueprint: ProjectBlueprint,
    Valid(input): Valid<LaunchBlueprintInput>,
) -> laravel::Result<Created<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    laravel::abort_unless(blueprint.organization_id == org.id, 404)?;

    let project = if let Some(pid) = input.target_project_id {
        let p = Project::find_or_fail(pid).await?;
        laravel::abort_unless(p.organization_id == org.id, 404)?;
        user.authorize(ProjectPolicy::create_issues, &p).await?;
        p
    } else {
        user.authorize(OrganizationPolicy::create_project, &org).await?;
        let key = input
            .key
            .as_deref()
            .map(str::trim)
            .filter(|s| s.len() >= 2)
            .unwrap_or("BP");
        let name = input
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&blueprint.name);
        create_project(CreateProjectParams {
            organization: &org,
            creator: &user,
            key,
            name,
            description: blueprint.description.as_deref(),
            template: blueprint.template,
            lead_id: Some(user.id),
            default_assignee: DefaultAssignee::Unassigned,
            avatar_color: None,
            permission_scheme_id: None,
            category_id: None,
            notification_scheme_id: None,
        })
        .await?
    };

    let spec: StagingDataSpec = serde_json::from_value(blueprint.staging_data.clone()).unwrap_or_default();
    let launch_date = input.launch_date.unwrap_or_else(|| laravel::now().date());

    let issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(org.id))
        .order_by(IssueType::id.asc())
        .get()
        .await?;
    let default_type_id = issue_types
        .iter()
        .find(|t| !t.is_subtask)
        .or_else(|| issue_types.first())
        .map(|t| t.id)
        .or_abort(404)?;

    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(org.id))
        .get()
        .await?;

    let mut ref_to_issue: HashMap<String, Issue> = HashMap::new();
    let mut created_issues: Vec<Issue> = Vec::new();

    for task in &spec.tasks {
        let issue_type_id = task
            .issue_type_slug
            .as_deref()
            .and_then(|slug| {
                issue_types
                    .iter()
                    .find(|t| t.slug.eq_ignore_ascii_case(slug))
                    .map(|t| t.id)
            })
            .unwrap_or(default_type_id);
        let priority_id = task.priority_slug.as_deref().and_then(|slug| {
            priorities
                .iter()
                .find(|p| p.slug.eq_ignore_ascii_case(slug))
                .map(|p| p.id)
        });
        let start_date = launch_date.checked_add(task.offset_days.days()).ok();
        let due_date = match (start_date, task.duration_days) {
            (Some(s), Some(dur)) if dur >= 0 => s.checked_add(dur.days()).ok(),
            (Some(s), None) => Some(s),
            _ => None,
        };
        let assignee_id = task
            .role_placeholder
            .as_deref()
            .and_then(|role| input.role_mappings.get(role).copied());
        let parent_id = task
            .parent_ref
            .as_deref()
            .and_then(|pref| ref_to_issue.get(pref).map(|i| i.id));
        let description_json = task
            .description
            .as_deref()
            .map(crate::services::tiptap::plain_text_to_doc);

        let created = create_issue(CreateIssueParams {
            project: project.clone(),
            reporter: user.clone(),
            issue_type_id,
            status_id: None,
            priority_id,
            summary: task.summary.clone(),
            description_json,
            assignee_id,
            team_id: None,
            parent_id,
            epic_id: None,
            story_points: None,
            original_estimate_minutes: None,
            start_date,
            due_date,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        })
        .await?;

        for (pos, step_title) in task.checklist.iter().enumerate() {
            let trimmed = step_title.trim();
            if !trimmed.is_empty() {
                let _ = create!(IssueChecklistItem {
                    issue_id: created.id,
                    title: trimmed,
                    is_completed: false,
                    position: pos as i32,
                    created_by: Some(user.id),
                })
                .await;
            }
        }

        ref_to_issue.insert(task.ref_id.clone(), created.clone());
        created_issues.push(created);
    }

    let mut created_links = 0_usize;
    for link in &spec.links {
        if let (Some(src), Some(dst)) = (ref_to_issue.get(&link.from_ref), ref_to_issue.get(&link.to_ref)) {
            let link_type = match link.link_type.as_deref().unwrap_or("blocks") {
                "precedes" => IssueLinkType::Precedes,
                "relates_to" => IssueLinkType::RelatesTo,
                "duplicates" => IssueLinkType::Duplicates,
                "causes" => IssueLinkType::Causes,
                _ => IssueLinkType::Blocks,
            };
            let _ = create!(IssueLink {
                source_issue_id: src.id,
                target_issue_id: dst.id,
                link_type,
                created_by: user.id,
                created_at: laravel::now(),
            })
            .await;
            created_links += 1;
        }
    }

    let issue_keys: Vec<String> = created_issues.iter().map(|i| i.key.clone()).collect();
    Ok(Created(json!({
        "project": project,
        "created_issues_count": created_issues.len(),
        "created_issue_keys": issue_keys,
        "created_links_count": created_links,
    })))
}

/// Helper reused by Form → Blueprint Launch and CRM Deal Handoff to deploy a staging blueprint's
/// tasks, relative dates, checklists, and links into an existing project.
pub async fn deploy_blueprint_into_project(
    blueprint: &ProjectBlueprint,
    project: &Project,
    reporter: &User,
    launch_date: Date,
    role_mappings: &HashMap<String, u64>,
) -> laravel::Result<Vec<String>> {
    let spec: StagingDataSpec = serde_json::from_value(blueprint.staging_data.clone()).unwrap_or_default();
    let issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id))
        .order_by(IssueType::id.asc())
        .get()
        .await?;
    let default_type_id = issue_types
        .iter()
        .find(|t| !t.is_subtask)
        .or_else(|| issue_types.first())
        .map(|t| t.id)
        .or_abort(404)?;
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .get()
        .await?;

    let mut ref_to_issue: HashMap<String, Issue> = HashMap::new();
    let mut keys: Vec<String> = Vec::new();

    for task in &spec.tasks {
        let issue_type_id = task
            .issue_type_slug
            .as_deref()
            .and_then(|slug| {
                issue_types
                    .iter()
                    .find(|t| t.slug.eq_ignore_ascii_case(slug))
                    .map(|t| t.id)
            })
            .unwrap_or(default_type_id);
        let priority_id = task.priority_slug.as_deref().and_then(|slug| {
            priorities
                .iter()
                .find(|p| p.slug.eq_ignore_ascii_case(slug))
                .map(|p| p.id)
        });
        let start_date = launch_date.checked_add(task.offset_days.days()).ok();
        let due_date = match (start_date, task.duration_days) {
            (Some(s), Some(dur)) if dur >= 0 => s.checked_add(dur.days()).ok(),
            (Some(s), None) => Some(s),
            _ => None,
        };
        let assignee_id = task
            .role_placeholder
            .as_deref()
            .and_then(|role| role_mappings.get(role).copied());
        let parent_id = task
            .parent_ref
            .as_deref()
            .and_then(|pref| ref_to_issue.get(pref).map(|i| i.id));
        let description_json = task
            .description
            .as_deref()
            .map(crate::services::tiptap::plain_text_to_doc);

        let created = create_issue(CreateIssueParams {
            project: project.clone(),
            reporter: reporter.clone(),
            issue_type_id,
            status_id: None,
            priority_id,
            summary: task.summary.clone(),
            description_json,
            assignee_id,
            team_id: None,
            parent_id,
            epic_id: None,
            story_points: None,
            original_estimate_minutes: None,
            start_date,
            due_date,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        })
        .await?;

        for (pos, step_title) in task.checklist.iter().enumerate() {
            let trimmed = step_title.trim();
            if !trimmed.is_empty() {
                let _ = create!(IssueChecklistItem {
                    issue_id: created.id,
                    title: trimmed,
                    is_completed: false,
                    position: pos as i32,
                    created_by: Some(reporter.id),
                })
                .await;
            }
        }
        keys.push(created.key.clone());
        ref_to_issue.insert(task.ref_id.clone(), created);
    }

    for link in &spec.links {
        if let (Some(src), Some(dst)) = (ref_to_issue.get(&link.from_ref), ref_to_issue.get(&link.to_ref)) {
            let link_type = match link.link_type.as_deref().unwrap_or("blocks") {
                "precedes" => IssueLinkType::Precedes,
                "relates_to" => IssueLinkType::RelatesTo,
                "duplicates" => IssueLinkType::Duplicates,
                "causes" => IssueLinkType::Causes,
                _ => IssueLinkType::Blocks,
            };
            let _ = create!(IssueLink {
                source_issue_id: src.id,
                target_issue_id: dst.id,
                link_type,
                created_by: reporter.id,
                created_at: laravel::now(),
            })
            .await;
        }
    }

    Ok(keys)
}
