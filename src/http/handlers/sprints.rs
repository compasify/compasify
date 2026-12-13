use laravel::broadcast;
use laravel::db;
use laravel::http::Created;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::json;

use crate::actions::sprints::create::{create_sprint, validate_sprint_dates};
use crate::events::SprintUpdated;
use crate::models::{
    ConfluenceInstance, ConfluenceSpaceMapping, Issue, Project, ProjectPolicy, Sprint, SprintPolicy, SprintState, User,
};
use crate::services::enterprise_integrations::ConfluenceService;
use crate::services::issue_security::IssueSecurityService;

#[laravel::input]
#[validate(authenticated)]
pub struct PublishConfluenceRetroInput {
    pub confluence_instance_id: Option<u64>,
    #[validate(max_length(64))]
    pub space_key: Option<String>,
    #[validate(max_length(64))]
    pub parent_id: Option<String>,
    #[validate(max_length(255))]
    pub title: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSprintInput {
    #[validate(max_length(120))]
    pub name: Option<String>,
    #[validate(max_length(1000))]
    pub goal: Option<String>,
    pub start_date: Option<Timestamp>,
    pub end_date: Option<Timestamp>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateSprintInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub goal: Sometimes<Option<String>>,
    pub start_date: Sometimes<Option<Timestamp>>,
    pub end_date: Sometimes<Option<Timestamp>>,
    pub position: Sometimes<i32>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreSprintInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::manage_sprints, &project).await?;
    let (form, request) = input.into_parts();

    let sprint = create_sprint(
        project.id,
        &user,
        form.name.as_deref(),
        form.goal.as_deref(),
        form.start_date,
        form.end_date,
    )
    .await?;

    let _ = broadcast::event(SprintUpdated {
        project_id: project.id,
        sprint_id: sprint.id,
        state: "future".to_owned(),
        action: "created".to_owned(),
        actor_id: user.id,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(sprint).into_response());
    }

    inertia::flash("toast", format!("Sprint '{}' created.", sprint.name))?;
    Ok(Redirect::back().into_response())
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    sprint: Sprint,
    input: ValidRequest<UpdateSprintInput>,
) -> laravel::Result<Response> {
    user.authorize(SprintPolicy::manage, &sprint).await?;
    let (form, request) = input.into_parts();

    let sprint = db::transaction(async |_| {
        crate::actions::sprints::lock_project(sprint.project_id).await?;
        let mut sprint = Sprint::find_or_fail(sprint.id).await?;
        user.authorize(SprintPolicy::manage, &sprint).await?;
        if form.start_date.present().is_some() || form.end_date.present().is_some() {
            let start = form.start_date.present().copied().unwrap_or(sprint.start_date);
            let end = form.end_date.present().copied().unwrap_or(sprint.end_date);
            validate_sprint_dates(start, end)?;
        }
        if let Sometimes::Present(ref name) = form.name {
            update!(sprint { name: name.trim() }).await?;
        }
        if let Sometimes::Present(ref goal) = form.goal {
            update!(sprint {
                goal: goal.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            })
            .await?;
        }
        if let Sometimes::Present(sd) = form.start_date {
            update!(sprint { start_date: sd }).await?;
        }
        if let Sometimes::Present(ed) = form.end_date {
            update!(sprint { end_date: ed }).await?;
        }
        if let Sometimes::Present(pos) = form.position {
            update!(sprint { position: pos }).await?;
        }
        Ok(sprint)
    })
    .await?;

    let _ = broadcast::event(SprintUpdated {
        project_id: sprint.project_id,
        sprint_id: sprint.id,
        state: match sprint.state {
            SprintState::Future => "future",
            SprintState::Active => "active",
            SprintState::Closed => "closed",
        }
        .to_owned(),
        action: "updated".to_owned(),
        actor_id: user.id,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(sprint).into_response());
    }

    inertia::flash("toast", "Sprint updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    sprint: Sprint,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(SprintPolicy::manage, &sprint).await?;

    let sid = sprint.id as i64;
    let project_id = sprint.project_id;
    let sprint_id = sprint.id;
    db::transaction(async |_| {
        crate::actions::sprints::lock_project(project_id).await?;
        let sprint = Sprint::find_or_fail(sprint_id).await?;
        user.authorize(SprintPolicy::manage, &sprint).await?;
        if sprint.state == SprintState::Active {
            invalid!(sprint => "Active sprints cannot be deleted. Complete the sprint first.");
        }
        let _: Vec<i64> = db::table("issues")
            .filter(db::col("sprint_id").eq(sid))
            .order_by(db::col("id").asc())
            .lock_for_update()
            .pluck("id")
            .await?;
        db::query!("UPDATE issues SET sprint_id = NULL WHERE sprint_id = {sid}")
            .update()
            .await?;
        sprint.delete().await?;
        Ok(())
    })
    .await?;

    let _ = broadcast::event(SprintUpdated {
        project_id,
        sprint_id,
        state: "deleted".to_owned(),
        action: "deleted".to_owned(),
        actor_id: user.id,
    })
    .to_others()
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", "Sprint deleted.")?;
    Ok(Redirect::back().into_response())
}

pub async fn create_confluence_retro_page(
    Authenticated(user): Authenticated<User>,
    sprint: Sprint,
    input: ValidRequest<PublishConfluenceRetroInput>,
) -> laravel::Result<Response> {
    let project = Project::find(sprint.project_id).await?.or_abort(404)?;
    user.authorize(ProjectPolicy::manage_sprints, &project).await?;
    let (form, request) = input.into_parts();

    let space_mapping = ConfluenceSpaceMapping::query()
        .filter(ConfluenceSpaceMapping::project_id.eq(project.id))
        .order_by(ConfluenceSpaceMapping::id.asc())
        .first()
        .await?;

    let inst_id = form
        .confluence_instance_id
        .or_else(|| space_mapping.as_ref().map(|m| m.confluence_instance_id));

    let instance = if let Some(id) = inst_id {
        ConfluenceInstance::first_where(
            ConfluenceInstance::id.eq(id)
                & ConfluenceInstance::organization_id.eq(project.organization_id)
                & ConfluenceInstance::is_active.eq(true),
        )
        .await?
        .or_abort(404)?
    } else {
        ConfluenceInstance::query()
            .filter(
                ConfluenceInstance::organization_id.eq(project.organization_id)
                    & ConfluenceInstance::is_active.eq(true),
            )
            .order_by(ConfluenceInstance::id.asc())
            .first()
            .await?
            .or_abort(422)?
    };

    let Some(space_key) = form
        .space_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| space_mapping.map(|m| m.space_key))
    else {
        invalid!(space_key => "Confluence space_key is required.");
    };

    let title = form
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{} — {} Retrospective", project.key, sprint.name));

    let raw_issues = Issue::query()
        .filter(Issue::project_id.eq(project.id) & Issue::sprint_id.eq(Some(sprint.id)))
        .with(Issue::status)
        .order_by(Issue::id.asc())
        .get()
        .await?;
    let visible_issues =
        IssueSecurityService::filter_visible_issues(&user, project.organization_id, raw_issues).await?;

    let storage_xhtml = ConfluenceService::build_sprint_retro_xhtml(&project, &sprint, &visible_issues);
    let fallback_md = format!(
        "# {title}\n\nSprint retrospective for {} ({}).",
        sprint.name, project.key
    );
    let page = ConfluenceService::create_page_from_storage(
        &instance,
        &space_key,
        &title,
        form.parent_id.as_deref(),
        &storage_xhtml,
        &fallback_md,
    )
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(json!({ "ok": true, "page": page })).into_response());
    }

    inertia::flash("toast", format!("Created Confluence retro page '{}'.", page.title))?;
    Ok(Redirect::back().into_response())
}
