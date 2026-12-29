use laravel::http::Response;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::config::services::decrypt_enterprise_secret;
use crate::models::{GitSyncProvider, PageSpace, SpaceGitSyncConfig, SpaceGitSyncPolicy, SpaceGitSyncRun, User};
use crate::services::docs_git_sync::{self, UpsertGitSyncParams};
use crate::services::docs_spaces;
use crate::support::provenance::{self, ActorType};
use crate::support::webhook_signatures;
use compasify_core::services::org_context::ensure_user_has_organization;
use compasify_core::services::organization_lifecycle;

#[laravel::input]
#[validate(authenticated)]
pub struct UpsertSpaceGitSyncInput {
    #[validate(required, max_length(16))]
    pub provider: String,
    #[validate(required, max_length(500))]
    pub repo_url: String,
    #[validate(max_length(120))]
    pub branch: Option<String>,
    #[validate(max_length(200))]
    pub docs_root: Option<String>,
    pub is_enabled: Option<bool>,
    pub auto_push: Option<bool>,
    pub auto_pull: Option<bool>,
    #[validate(max_length(500))]
    pub access_token: Option<String>,
    pub clear_access_token: Option<bool>,
    #[validate(max_length(500))]
    pub webhook_secret: Option<String>,
    pub clear_webhook_secret: Option<bool>,
    pub ssrf_allowlist: Option<Vec<String>>,
}

fn unauthorized_json(msg: &str) -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({ "message": msg }))).into_response()
}

pub async fn show(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(SpaceGitSyncPolicy::view, &space).await?;

    let config = SpaceGitSyncConfig::first_where(SpaceGitSyncConfig::space_id.eq(space.id)).await?;
    let runs = SpaceGitSyncRun::query()
        .filter(SpaceGitSyncRun::space_id.eq(space.id))
        .order_by(SpaceGitSyncRun::created_at.desc())
        .order_by(SpaceGitSyncRun::id.desc())
        .limit(25)
        .get()
        .await?;

    Ok(Json(json!({
        "config": config.as_ref().map(docs_git_sync::config_to_dto),
        "runs": runs.iter().map(docs_git_sync::run_to_dto).collect::<Vec<_>>(),
    })))
}

pub async fn upsert(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    input: ValidRequest<UpsertSpaceGitSyncInput>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(SpaceGitSyncPolicy::manage, &space).await?;

    let (form, request) = input.into_parts();
    let config = docs_git_sync::upsert_config(
        &user,
        &space,
        UpsertGitSyncParams {
            provider: form.provider,
            repo_url: form.repo_url,
            branch: form.branch,
            docs_root: form.docs_root,
            is_enabled: form.is_enabled,
            auto_push: form.auto_push,
            auto_pull: form.auto_pull,
            access_token: form.access_token,
            clear_access_token: form.clear_access_token,
            webhook_secret: form.webhook_secret,
            clear_webhook_secret: form.clear_webhook_secret,
            ssrf_allowlist: form.ssrf_allowlist,
        },
        Some(&request),
    )
    .await?;

    Ok(Json(json!({
        "config": docs_git_sync::config_to_dto(&config),
    })))
}

pub async fn destroy(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(SpaceGitSyncPolicy::manage, &space).await?;

    let config = SpaceGitSyncConfig::first_where(SpaceGitSyncConfig::space_id.eq(space.id))
        .await?
        .or_abort(404)?;

    docs_git_sync::delete_config(&user, &space, config, Some(&request)).await?;

    Ok(Json(json!({ "deleted": true })))
}

pub async fn pull(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(SpaceGitSyncPolicy::manage, &space).await?;
    if space.is_archived() {
        return Err(laravel::abort(422));
    }

    let mut config = SpaceGitSyncConfig::first_where(SpaceGitSyncConfig::space_id.eq(space.id))
        .await?
        .or_abort(404)?;

    let run = docs_git_sync::pull_sync(&mut config, &space, &user, None, Some(&request)).await?;

    Ok(Json(json!({
        "config": docs_git_sync::config_to_dto(&config),
        "run": docs_git_sync::run_to_dto(&run),
    })))
}

pub async fn push(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(SpaceGitSyncPolicy::manage, &space).await?;
    if space.is_archived() {
        return Err(laravel::abort(422));
    }

    let mut config = SpaceGitSyncConfig::first_where(SpaceGitSyncConfig::space_id.eq(space.id))
        .await?
        .or_abort(404)?;

    let run = docs_git_sync::push_sync(&mut config, &space, &user, Some(&request)).await?;

    Ok(Json(json!({
        "config": docs_git_sync::config_to_dto(&config),
        "run": docs_git_sync::run_to_dto(&run),
    })))
}

pub async fn runs(
    Authenticated(mut user): Authenticated<User>,
    Params(space_param): Params<String>,
) -> laravel::Result<Json<Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let space = docs_spaces::resolve_space(org.id, &space_param).await?.or_abort(404)?;
    user.authorize(SpaceGitSyncPolicy::view, &space).await?;

    let items = SpaceGitSyncRun::query()
        .filter(SpaceGitSyncRun::space_id.eq(space.id))
        .order_by(SpaceGitSyncRun::created_at.desc())
        .order_by(SpaceGitSyncRun::id.desc())
        .limit(50)
        .get()
        .await?;

    Ok(Json(json!({
        "runs": items.iter().map(docs_git_sync::run_to_dto).collect::<Vec<_>>(),
    })))
}

pub async fn webhook(Params(config_id): Params<u64>, request: Request) -> laravel::Result<Response> {
    let mut config = SpaceGitSyncConfig::find(config_id).await?.or_abort(404)?;
    organization_lifecycle::abort_unless_active(config.organization_id).await?;

    let Some(secret) = decrypt_enterprise_secret(
        config.organization_id,
        "git_sync_webhook_secret",
        config.webhook_secret_ciphertext.as_deref(),
    )?
    .filter(|s| !s.is_empty()) else {
        return Ok(unauthorized_json("Git sync webhook secret is not configured."));
    };

    let github_event = request.header("x-github-event").map(str::to_owned);
    let github_sig = request.header("x-hub-signature-256").map(str::to_owned);
    let gitlab_token = request.header("x-gitlab-token").map(str::to_owned);
    let raw_body = request.content().or_abort(400)?.to_vec();

    let sig_valid = match config.provider {
        GitSyncProvider::Github => {
            webhook_signatures::verify_github_signature(&secret, &raw_body, github_sig.as_deref())
        }
        GitSyncProvider::Gitlab => webhook_signatures::verify_gitlab_token(&secret, gitlab_token.as_deref()),
    };
    if !sig_valid {
        return Ok(unauthorized_json("Invalid Git sync webhook signature or token."));
    }

    if github_event
        .as_deref()
        .is_some_and(|ev| ev.eq_ignore_ascii_case("ping"))
    {
        return Ok(Json(json!({ "ok": true, "pong": true })).into_response());
    }

    if !config.is_enabled || !config.auto_pull {
        return Ok(Json(json!({ "skipped": true, "reason": "auto_pull_disabled" })).into_response());
    }

    let space = PageSpace::find(config.space_id).await?.or_abort(404)?;
    if space.is_archived() {
        return Ok(Json(json!({ "skipped": true, "reason": "space_archived" })).into_response());
    }

    let payload: Value = serde_json::from_slice(&raw_body).map_err(|_| laravel::abort(400))?;
    let expected_ref = format!("refs/heads/{}", config.branch);
    if let Some(push_ref) = payload.get("ref").and_then(Value::as_str)
        && push_ref != expected_ref
    {
        return Ok(Json(json!({ "skipped": true, "reason": "branch_mismatch" })).into_response());
    }

    if payload.get("deleted").and_then(Value::as_bool).unwrap_or(false) {
        return Ok(Json(json!({ "skipped": true, "reason": "branch_deleted" })).into_response());
    }

    if let Some(after) = payload.get("after").and_then(Value::as_str)
        && after.chars().all(|c| c == '0')
    {
        return Ok(Json(json!({ "skipped": true, "reason": "branch_deleted" })).into_response());
    }

    let head_commit_sync = payload
        .get("head_commit")
        .and_then(|hc| hc.get("message"))
        .and_then(Value::as_str)
        .is_some_and(docs_git_sync::is_compasify_sync_commit);
    let commits_all_sync = payload
        .get("commits")
        .and_then(Value::as_array)
        .filter(|arr| !arr.is_empty())
        .is_some_and(|arr| {
            arr.iter().all(|c| {
                c.get("message")
                    .and_then(Value::as_str)
                    .is_some_and(docs_git_sync::is_compasify_sync_commit)
            })
        });
    if head_commit_sync || commits_all_sync {
        return Ok(Json(json!({ "skipped": true, "reason": "anti_loop_marker" })).into_response());
    }

    let expected_head_sha = payload
        .get("after")
        .and_then(Value::as_str)
        .or_else(|| payload.get("checkout_sha").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.chars().all(|c| c == '0'))
        .map(str::to_owned);

    let actor_id = config.updated_by_id.unwrap_or(config.created_by_id);
    let Some(actor) = User::find(actor_id).await? else {
        return Err(laravel::abort(422));
    };

    let run = provenance::with_provenance(
        ActorType::Sync,
        None,
        None,
        docs_git_sync::pull_sync(&mut config, &space, &actor, expected_head_sha.as_deref(), None),
    )
    .await?;

    Ok(Json(json!({
        "config": docs_git_sync::config_to_dto(&config),
        "run": docs_git_sync::run_to_dto(&run),
    }))
    .into_response())
}
