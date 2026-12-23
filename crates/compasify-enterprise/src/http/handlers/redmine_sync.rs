use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::Value;
use sync_redmine::{Auth, Settings};

use super::sync_wizard::actor;
use crate::actions::sync::redmine;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct Connect {
    pub installation: i64,
    pub reauthenticate_id: Option<i64>,
    pub base_url: String,
    pub auth_type: String,
    pub username: Option<String>,
    pub password: Password,
    pub custom_ca_pem: Option<String>,
    pub acknowledge_http: bool,
}

pub async fn connect(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<Connect>,
) -> laravel::Result<Json<Value>> {
    let auth_type = match input.auth_type.as_str() {
        "api_key" => Auth::ApiKey,
        "basic" => Auth::Basic,
        _ => return Err(laravel::abort(422)),
    };
    let settings = Settings {
        base_url: input.base_url.clone(),
        auth_type,
        username: input.username.clone(),
        password: input.password.as_str().to_owned(),
        custom_ca_pem: input.custom_ca_pem.clone().filter(|p| !p.trim().is_empty()),
        acknowledge_http: input.acknowledge_http,
    };
    Ok(Json(
        Box::pin(redmine::connect(
            actor(&user).await?,
            settings,
            input.reauthenticate_id,
            input.installation,
        ))
        .await?,
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct Approve {
    pub project_ids: Vec<i64>,
    pub scheduled: bool,
    #[validate(max_length(64))]
    pub schedule_seal: Option<String>,
}

pub async fn approve(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<Approve>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        redmine::approve(
            actor(&user).await?,
            id,
            &input.project_ids,
            input.scheduled,
            input.schedule_seal.as_deref(),
        )
        .await?,
    ))
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateConnectionInput {
    pub auth_type: String,
    pub username: Option<String>,
    pub password: Option<Password>,
    pub custom_ca_pem: Option<String>,
    #[serde(default)]
    pub clear_custom_ca: bool,
    #[serde(default)]
    pub acknowledge_http: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProjectsInput {
    pub project_ids: Vec<i64>,
    pub scheduled: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProjectInput {
    pub enabled: bool,
}

#[laravel::query]
pub struct RemoveProjectQuery {
    pub purge_imported: Option<bool>,
}

pub async fn list(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    Ok(Json(redmine::list(actor(&user).await?).await?))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<UpdateConnectionInput>,
) -> laravel::Result<Json<Value>> {
    let auth_type = match input.auth_type.as_str() {
        "api_key" => Auth::ApiKey,
        "basic" => Auth::Basic,
        _ => return Err(laravel::abort(422)),
    };
    let payload = redmine::UpdateConnection {
        auth_type,
        username: input.username.clone(),
        password: input.password.as_ref().map(|p| p.as_str().to_owned()),
        custom_ca_pem: input.custom_ca_pem.clone(),
        clear_custom_ca: input.clear_custom_ca,
        acknowledge_http: input.acknowledge_http,
    };
    Ok(Json(Box::pin(redmine::update(actor(&user).await?, id, payload)).await?))
}

pub async fn update_projects(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<UpdateProjectsInput>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        redmine::update_projects(actor(&user).await?, id, &input.project_ids, input.scheduled).await?,
    ))
}

pub async fn update_project(
    Authenticated(user): Authenticated<User>,
    Params((id, project_id)): Params<(i64, i64)>,
    input: ValidRequest<UpdateProjectInput>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        redmine::set_project_enabled(actor(&user).await?, id, project_id, input.enabled).await?,
    ))
}

pub async fn remove_project(
    Authenticated(user): Authenticated<User>,
    Params((id, project_id)): Params<(i64, i64)>,
    Query(query): Query<RemoveProjectQuery>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        Box::pin(redmine::remove_project(
            actor(&user).await?,
            id,
            project_id,
            query.purge_imported.unwrap_or(false),
        ))
        .await?,
    ))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(redmine::destroy(actor(&user).await?, id).await?))
}

pub async fn discovery(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(redmine::discovery(actor(&user).await?, id).await?))
}

pub async fn status(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    Ok(Json(redmine::status(actor(&user).await?, id).await?))
}

pub async fn scan(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    let actor = actor(&user).await?;
    redmine::request_scan(actor, id, false).await?;
    Ok(Json(redmine::status(actor, id).await?))
}

pub async fn pause(Authenticated(user): Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Json<Value>> {
    Ok(Json(redmine::pause(actor(&user).await?, id).await?))
}

use crate::actions::sync::exchange;

#[laravel::input]
#[validate(authenticated)]
pub struct ExchangeMode {
    pub mode: String,
    pub strategy: String,
    pub generation: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Cycle {
    pub generation: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Resolve {
    pub id: String,
    pub seal: String,
    pub choice: String,
    pub generation: String,
}

fn number(input: &str) -> laravel::Result<i64> {
    input
        .parse::<i64>()
        .ok()
        .filter(|n| n.to_string() == input && *n >= 0)
        .or_abort(422)
}

pub async fn conflicts(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(Box::pin(exchange::status(actor(&user).await?, id)).await?))
}

pub async fn mode(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<ExchangeMode>,
) -> laravel::Result<Json<Value>> {
    let actor = actor(&user).await?;
    Box::pin(exchange::configure(
        actor,
        id,
        number(&input.generation)?,
        &input.mode,
        &input.strategy,
    ))
    .await?;
    Ok(Json(Box::pin(exchange::status(actor, id)).await?))
}

pub async fn cycle(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<Cycle>,
) -> laravel::Result<Json<Value>> {
    let actor = actor(&user).await?;
    Box::pin(exchange::cycle(actor, id, number(&input.generation)?)).await?;
    Ok(Json(Box::pin(exchange::status(actor, id)).await?))
}

pub async fn resolve(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<Resolve>,
) -> laravel::Result<Json<Value>> {
    let actor = actor(&user).await?;
    let generation = number(&input.generation)?;
    Box::pin(exchange::resolve(
        actor,
        id,
        generation,
        number(&input.id)?,
        &input.seal,
        &input.choice,
    ))
    .await?;
    Box::pin(exchange::cycle(actor, id, generation)).await?;
    Ok(Json(Box::pin(exchange::status(actor, id)).await?))
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateRedmineTargetProject {
    pub key: String,
    pub name: String,
    pub template: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateRedmineTargetIssueType {
    pub name: String,
    pub hierarchy_level: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateRedmineTargetStatus {
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub target_project_ids: Vec<i64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RedmineImportPreviewInput {
    pub mapping: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RedmineImportApplyInput {
    pub mapping: Value,
    pub seal: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RedmineImportReformatInput {
    #[serde(default)]
    pub project_ids: Vec<i64>,
    pub text_formatting: Option<String>,
    pub users: Option<Value>,
}

pub async fn import_options(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(Box::pin(redmine::import_options(actor(&user).await?, id)).await?))
}

pub async fn create_import_project(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<CreateRedmineTargetProject>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        Box::pin(redmine::create_target_project(
            actor(&user).await?,
            id,
            &input.key,
            &input.name,
            input.template.as_deref(),
        ))
        .await?,
    ))
}

pub async fn create_import_issue_type(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<CreateRedmineTargetIssueType>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        Box::pin(redmine::create_target_issue_type(
            actor(&user).await?,
            id,
            &input.name,
            input.hierarchy_level,
        ))
        .await?,
    ))
}

pub async fn create_import_status(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<CreateRedmineTargetStatus>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        Box::pin(redmine::create_target_status(
            actor(&user).await?,
            id,
            &input.name,
            &input.category,
            &input.target_project_ids,
        ))
        .await?,
    ))
}

pub async fn import_preview(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<RedmineImportPreviewInput>,
) -> laravel::Result<Json<Value>> {
    let mapping: redmine::ImportMapping =
        serde_json::from_value(input.mapping.clone()).map_err(|_| laravel::abort(422))?;
    Ok(Json(
        Box::pin(redmine::import_preview(actor(&user).await?, id, mapping)).await?,
    ))
}

pub async fn import_apply(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<RedmineImportApplyInput>,
) -> laravel::Result<Json<Value>> {
    let mapping: redmine::ImportMapping =
        serde_json::from_value(input.mapping.clone()).map_err(|_| laravel::abort(422))?;
    Ok(Json(
        Box::pin(redmine::import_apply(actor(&user).await?, id, mapping, &input.seal)).await?,
    ))
}

pub async fn import_extras(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<RedmineImportPreviewInput>,
) -> laravel::Result<Json<Value>> {
    let mapping: redmine::ImportMapping =
        serde_json::from_value(input.mapping.clone()).map_err(|_| laravel::abort(422))?;
    Ok(Json(
        Box::pin(redmine::import_extras(actor(&user).await?, id, mapping)).await?,
    ))
}

pub async fn import_run(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(redmine::import_status(actor(&user).await?, id).await?))
}

pub async fn import_resume(
    Authenticated(user): Authenticated<User>,
    Params((id, run)): Params<(i64, i64)>,
) -> laravel::Result<Json<Value>> {
    Ok(Json(
        Box::pin(redmine::import_resume(actor(&user).await?, id, run)).await?,
    ))
}

pub async fn import_reformat(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<i64>,
    input: ValidRequest<RedmineImportReformatInput>,
) -> laravel::Result<Json<Value>> {
    let format = match input.text_formatting.as_deref() {
        Some(raw) => redmine::TextFormatting::parse_str(raw).ok_or_else(|| laravel::abort(422))?,
        None => redmine::TextFormatting::Markdown,
    };
    let users: std::collections::BTreeMap<i64, i64> = match &input.users {
        Some(val) => serde_json::from_value(val.clone()).map_err(|_| laravel::abort(422))?,
        None => std::collections::BTreeMap::new(),
    };
    Ok(Json(
        Box::pin(redmine::import_reformat(
            actor(&user).await?,
            id,
            input.project_ids.clone(),
            format,
            users,
        ))
        .await?,
    ))
}
