use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::find_user_active_organization;
use crate::actions::sync::wizard::{self, Actor};
use crate::jobs::sync_wizard::AdvanceSyncWizard;
use crate::models::{OrganizationPolicy, User};

pub(super) async fn actor(user: &User) -> laravel::Result<Actor> {
    let org = find_user_active_organization(user).await?.or_abort(403)?;
    user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    Ok(Actor {
        user: user.id as i64,
        org: org.id as i64,
    })
}

pub async fn sources(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    Ok(Json(
        crate::actions::sync::apps::wizard_sources(actor(&user).await?).await?,
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ConnectionInput {
    pub provider: String,
}

pub async fn connection(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<ConnectionInput>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(wizard::connection(actor(&user).await?, &input.provider).await?))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ProjectInput {
    pub connection_id: i64,
    pub key: String,
    pub name: String,
}

pub async fn project(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<ProjectInput>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        wizard::provision(actor(&user).await?, input.connection_id, &input.key, &input.name).await?,
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct MappingInput {
    pub mapping: Value,
}

pub async fn revision(
    Authenticated(user): Authenticated<User>,
    Params(connection): Params<i64>,
    input: ValidRequest<MappingInput>,
) -> laravel::Result<Json<Value>> {
    let rules = serde_json::from_value(input.mapping.clone()).map_err(|_| laravel::abort(422))?;
    let revision_id = wizard::save(actor(&user).await?, connection, rules).await?;
    Ok(Json(json!({"revision_id":revision_id})))
}

pub async fn preview(
    Authenticated(user): Authenticated<User>,
    Params(revision): Params<i64>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(wizard::preview(actor(&user).await?, revision).await?))
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApprovalInput {
    pub revision_id: i64,
    #[validate(max_length(64))]
    pub seal: String,
}

pub async fn confirm(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<ApprovalInput>,
) -> laravel::Result<Json<Value>> {
    let actor = actor(&user).await?;
    let id = wizard::confirm(actor, input.revision_id, &input.seal).await?;
    Ok(Json(wizard::report(actor, id).await?))
}

#[laravel::input]
#[validate(authenticated)]
pub struct StepInput {
    pub active_run_id: i64,
    pub index: i32,
}

pub async fn advance(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<StepInput>,
) -> laravel::Result<Json<Value>> {
    let actor = actor(&user).await?;
    // Same authorization at the HTTP boundary and in the worker. A stale browser
    // cannot obtain the active lease for another actor or advance the next item.
    let current = wizard::report(actor, id).await?;
    laravel::abort_unless(
        current["active_run_id"] == input.active_run_id && current["processed"] == input.index,
        409,
    )?;
    AdvanceSyncWizard {
        actor_id: actor.user,
        organization_id: actor.org,
        wizard_id: id,
        active_run_id: input.active_run_id,
        index: input.index,
    }
    .dispatch_sync()
    .await?;
    Ok(Json(wizard::report(actor, id).await?))
}

pub async fn control(
    Authenticated(user): Authenticated<User>,
    Params((id, action)): Params<(i64, String)>,
) -> laravel::Result<Json<Value>> {
    let actor = actor(&user).await?;
    wizard::control(actor, id, &action).await?;
    Ok(Json(wizard::report(actor, id).await?))
}

pub async fn report(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    Ok(Json(wizard::report(actor(&user).await?, id).await?))
}
