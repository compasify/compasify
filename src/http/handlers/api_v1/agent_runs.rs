use laravel::prelude::*;
use pm_agent_runtime::CommandInput;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::work_leases::lease_credential_digest;
use crate::actions::agent_runs::{self, CommandResult, ContextReference, DeliveryClaim, Principal, RunView};
use crate::http::guards::{TokenScopeContext, VerifiedAgent};
use crate::models::User;

fn principal(user: &User, request: &Request) -> laravel::Result<Principal> {
    let account = request
        .extension::<VerifiedAgent>()
        .and_then(VerifiedAgent::account)
        .filter(|a| user.is_agent() && a.user_id == user.id)
        .or_abort(403)?;
    let scope = request.extension::<TokenScopeContext>().or_abort(403)?;
    let credential_id = scope.token_id.or_abort(403)?;
    laravel::abort_unless(
        account.token_id == Some(credential_id)
            && scope.project_ids.as_deref() == Some(&[account.project_id][..])
            && ["work:runs", "read:issues"]
                .iter()
                .all(|name| scope.scopes.iter().any(|s| s == *name)),
        403,
    )?;
    Ok(Principal {
        account_id: account.id,
        credential_id,
        user_id: user.id,
    })
}

const MAX_INPUT_BYTES: usize = 64 * 1024;

async fn input<T: DeserializeOwned>(request: &mut Request) -> laravel::Result<T> {
    let json_content = request.header("content-type").is_some_and(|raw| {
        raw.split(';')
            .next()
            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
    });
    laravel::abort_unless(json_content, 415)?;
    request.load_input().await?;
    let raw = request.content().or_abort(400)?;
    laravel::abort_unless(raw.len() <= MAX_INPUT_BYTES, 413)?;
    serde_json::from_slice(raw).map_err(|_| laravel::abort(422))
}

fn run_id(raw: &str) -> laravel::Result<i64> {
    raw.parse::<i64>().ok().filter(|id| *id > 0).or_abort(404)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartInput {
    issue_id: u64,
    lease_id: i64,
    delivery: Option<StartDelivery>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartDelivery {
    id: i64,
    receipt: String,
}

pub(crate) async fn store(
    Authenticated(user): Authenticated<User>,
    mut request: Request,
) -> laravel::Result<Json<RunView>> {
    let principal = principal(&user, &request)?;
    let input: StartInput = input(&mut request).await?;
    laravel::abort_unless(input.issue_id > 0 && input.lease_id > 0, 422)?;
    let digest = lease_credential_digest(request.bearer_token().or_abort(401)?);
    let claim = if let Some(delivery) = &input.delivery {
        laravel::abort_unless(
            delivery.id > 0 && delivery.receipt.starts_with("jcr_") && delivery.receipt.len() == 52,
            422,
        )?;
        Some(DeliveryClaim {
            id: delivery.id,
            receipt: &delivery.receipt,
        })
    } else {
        None
    };
    Ok(Json(
        agent_runs::start(principal, input.issue_id, input.lease_id, &digest, claim).await?,
    ))
}

pub(crate) async fn show(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Json<RunView>> {
    let principal = principal(&user, &request)?;
    Ok(Json(agent_runs::show(principal, run_id(&id)?).await?))
}

pub(crate) async fn command(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<String>,
    mut request: Request,
) -> laravel::Result<(StatusCode, Json<Value>)> {
    let principal = principal(&user, &request)?;
    let mut input: CommandInput = input(&mut request).await?;
    laravel::abort_unless(input.normalize_and_validate(), 422)?;
    let digest = lease_credential_digest(request.bearer_token().or_abort(401)?);
    let result = agent_runs::submit_command(
        principal,
        run_id(&id)?,
        &input.operation_key,
        &input.expected_revision,
        &digest,
        &input.action,
    )
    .await?;
    Ok(match result {
        CommandResult::Disabled => (StatusCode::LOCKED, Json(json!({"code":"execution_disabled"}))),
        CommandResult::Applied => (StatusCode::OK, Json(json!({"code":"applied"}))),
        CommandResult::Preview(preview) => (StatusCode::OK, Json(json!({"code":"preview","preview":preview}))),
        CommandResult::Approval { id, state } => (
            StatusCode::ACCEPTED,
            Json(json!({
                "code":"approval_required","approval_id":id,"state":state
            })),
        ),
    })
}

pub(crate) async fn read_doc(
    Authenticated(user): Authenticated<User>,
    Params((id, doc_id)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let principal = principal(&user, &request)?;
    let digest = lease_credential_digest(request.bearer_token().or_abort(401)?);
    let doc_id = run_id(&doc_id)? as u64;
    Ok(Json(
        agent_runs::read_context(principal, run_id(&id)?, &digest, ContextReference::Doc(doc_id)).await?,
    ))
}

pub(crate) async fn read_memory(
    Authenticated(user): Authenticated<User>,
    Params((id, memory_id)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let principal = principal(&user, &request)?;
    let digest = lease_credential_digest(request.bearer_token().or_abort(401)?);
    let memory_id = run_id(&memory_id)? as u64;
    Ok(Json(
        agent_runs::read_context(principal, run_id(&id)?, &digest, ContextReference::Memory(memory_id)).await?,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClaimContinuation {
    lease_id: i64,
    observed_claims: i32,
}

pub(crate) async fn continuations(
    Authenticated(user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let principal = principal(&user, &request)?;
    Ok(Json(
        json!({"data":crate::actions::agent_continuations::ready(principal).await?}),
    ))
}

pub(crate) async fn claim_continuation(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<String>,
    mut request: Request,
) -> laravel::Result<Json<Value>> {
    let principal = principal(&user, &request)?;
    let form: ClaimContinuation = input(&mut request).await?;
    laravel::abort_unless(form.lease_id > 0 && (0..=5).contains(&form.observed_claims), 422)?;
    let digest = lease_credential_digest(request.bearer_token().or_abort(401)?);
    Ok(Json(
        crate::actions::agent_continuations::claim(
            principal,
            run_id(&id)?,
            form.lease_id,
            form.observed_claims,
            &digest,
        )
        .await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_contract_rejects_extra_fields_and_bulk_actions() {
        for action in [
            json!({"kind":"summary","summary":"new","assignee_id":2}),
            json!({"kind":"transition","transition_id":4,"fields":{"status_id":2}}),
            json!({"kind":"comment","body":"text","body_json":{}}),
            json!({"kind":"bulk","actions":[]}),
        ] {
            let shape = json!({"operation_key":"op.1","expected_revision":"a".repeat(64),"action":action});
            assert!(serde_json::from_value::<CommandInput>(shape).is_err());
        }
    }

    #[test]
    fn command_contract_applies_content_and_key_bounds() {
        for (key, body, allowed) in [
            ("safe.1", "Hello".to_owned(), true),
            ("not safe", "Hello".to_owned(), false),
            ("safe.2", "    ".to_owned(), false),
            ("safe.3", "x".repeat(8_001), false),
        ] {
            let mut parsed: CommandInput = serde_json::from_value(json!({
                "operation_key":key,
                "expected_revision":"a".repeat(64),
                "action":{"kind":"comment","body":body},
            }))
            .unwrap();
            assert_eq!(parsed.normalize_and_validate(), allowed);
        }
    }
}
