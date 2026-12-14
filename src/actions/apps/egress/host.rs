//! No database transaction or actor cookies are passed through to HTTP.
//! One bounded channel per invocation; a separate DB-only WIT world cannot
//! call this dispatcher or carry a transaction handle across it.
use super::super::{Caller, catalog, current_actor};
use super::*;
use crate::models::{Organization, OrganizationPolicy};
use app_runtime_wasm::egress as guest;
use integration_sdk::{
    app_egress as http,
    app_grants::{Invocation, Permit, Resource, Scope, Source},
    app_manifest::{Capability, HostSupport, Runtime, valid_digest},
};
use serde::Deserialize;
use serde_json::json;
use tokio::{
    sync::mpsc,
    time::{Duration, timeout},
};

const RUN_MS: i64 = 6000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    organization_id: u64,
    project_id: Option<u64>,
    installation: u64,
    generation: u64,
    operation_key: String,
}

struct Run<'a> {
    caller: Caller<'a>,
    id: i64,
    permit: Permit,
}

fn now() -> u64 {
    laravel::now().timestamp().as_millisecond() as u64
}

fn support() -> HostSupport {
    HostSupport {
        runtimes: [Runtime::Wasm].into(),
        capabilities: [Capability::HttpOutbound].into(),
        issue_panel: false,
    }
}

fn reason(err: http::Error) -> &'static str {
    match err {
        http::Error::Denied => "denied",
        http::Error::Limit => "limited",
        http::Error::Timeout => "timeout",
        http::Error::Transport => "transport",
        http::Error::Redacted => "redacted",
        http::Error::Redirect => "redirect",
    }
}

async fn authorize(user: &User, org: u64) -> laravel::Result<()> {
    abort_unless(supported(), 403)?;
    let actor = current_actor(user.id).await?;
    abort_unless(actor.active_organization_id == Some(org), 403)?;
    let organization = Organization::find_or_fail(org).await?;
    actor
        .authorize(OrganizationPolicy::manage_schemes, &organization)
        .await?;
    Ok(())
}

async fn begin(user: &User, input: Input) -> laravel::Result<(Run<'_>, Vec<u8>)> {
    let app = APP;
    let id = i64::try_from(input.installation).ok().or_abort(422)?;
    let org = i64::try_from(input.organization_id).ok().or_abort(422)?;
    abort_unless(
        org > 0
            && id > 0
            && input.generation > 0
            && input.project_id.is_none_or(|id| id > 0 && id <= i64::MAX as u64)
            && valid_digest(&input.operation_key),
        422,
    )?;
    catalog::lock(app).await?;
    authorize(user, input.organization_id).await?;
    let digest = db::query!(
        "SELECT r.digest FROM app_releases r JOIN app_bindings b ON b.release=r.id
        WHERE b.org={org} AND b.installation={id} AND b.app={app}"
    )
    .scalar::<String>()
    .await?
    .or_abort(404)?;
    let caller = Caller {
        user,
        source: Source::Session,
        token_id: None,
    };
    let q = Invocation {
        actor_id: user.id,
        token_id: None,
        source: Source::Session,
        scope: Scope {
            organization_id: input.organization_id,
            project_id: input.project_id,
        },
        resource: input.project_id.map_or(Resource::Organization, Resource::Project),
        app_id: app.into(),
        installation_id: input.installation,
        generation: input.generation,
        digest,
        operation_id: input.operation_key,
        deadline_ms: now() + RUN_MS as u64,
        required: [Capability::HttpOutbound].into(),
    };
    let support = support();
    let limits = catalog::Reservation {
        bytes: 0,
        milliseconds: RUN_MS,
    };
    let run = Box::pin(catalog::reserve(&caller, &q, &support, limits)).await?;
    let permit = Box::pin(catalog::begin(&caller, &q, &support, run)).await?;
    let pkg = Box::pin(packages::material_for(APP, &q.digest)).await?;
    abort_unless(
        available(&pkg.manifest)
            && !pkg.empty_component
            && pkg.panel.is_none()
            && pkg.migrations.is_empty()
            && std::env::var("COMPASIFY_WASM_HTTP_COMPONENT_SHA256").as_deref()
                == Ok(cpk::digest(&pkg.component).as_str()),
        409,
    )?;
    Ok((
        Run {
            caller,
            id: run,
            permit,
        },
        pkg.component,
    ))
}

impl Run<'_> {
    // Called inside each short transaction, including after DNS, before
    // disclosing even a status to the guest and before returning to the user.
    async fn check(&self, decrypt: bool) -> laravel::Result<Binding> {
        let q = self.permit.request();
        let id = self.id;
        catalog::lock(APP).await?;
        authorize(self.caller.user, q.scope.organization_id).await?;
        let current = Box::pin(catalog::refresh(&self.caller, q, &support())).await?;
        abort_unless(current == self.permit, 403)?;
        db::query!(
            "SELECT id FROM app_runs WHERE id={id} AND status='running' AND deadline>clock_timestamp() FOR UPDATE"
        )
        .scalar::<i64>()
        .await?
        .or_abort(409)?;
        Box::pin(catalog::network_config(&current, decrypt)).await
    }

    async fn exchange(&self, ordinal: i32, request: http::Request) -> Result<http::Response, &'static str> {
        let expected = db::transaction(async |_| {
            let bound = Box::pin(self.check(false)).await?;
            let allowed = Box::pin(ledger::reserve(self.id, ordinal, &bound.origin, &request)).await?;
            Ok(allowed.then_some(bound))
        })
        .await
        .map_err(|_| "denied")?
        .ok_or("limited")?;
        let prepared = http::prepare(&expected.policy, &expected.manifest, &expected.config, request)
            .await
            .map_err(reason)?;
        let fresh = db::transaction(async |_| {
            let bound = Box::pin(self.check(true)).await?;
            abort_unless(
                bound.origin == expected.origin
                    && bound.config == expected.config
                    && bound.manifest == expected.manifest
                    && bound.policy.allowlist == expected.policy.allowlist
                    && bound.policy.ca_pem == expected.policy.ca_pem,
                403,
            )?;
            Box::pin(ledger::launch(self.id, ordinal)).await?;
            Ok(bound)
        })
        .await
        .map_err(|_| "revoked")?;
        // Dispatch only after the durable send-intent commits. Neither the
        // guest nor the requesting user can choose an Authorization header.
        let token = fresh.token.as_deref().ok_or("denied")?;
        let response = prepared
            .send(Some(("token", fresh.origin.as_str(), token)))
            .await
            .map_err(reason)?;
        db::transaction(async |_| {
            Box::pin(self.check(false)).await?;
            Box::pin(ledger::delivered(self.id, ordinal, &response)).await
        })
        .await
        .map_err(|_| "revoked")?;
        Ok(response)
    }

    async fn request(&self, ordinal: i32, call: guest::Request) -> laravel::Result<u16> {
        let guest::Request {
            destination,
            method,
            path,
            secret_ref,
            body,
            mut reply,
        } = call;
        // This signed example is read-only. Future mutating profiles must
        // also own explicit reconciliation of the durable send-intent.
        abort_unless(
            destination == 0
                && method == "GET"
                && path == "/status"
                && secret_ref.as_deref() == Some("token")
                && body.is_empty(),
            403,
        )?;
        let request = http::Request {
            destination,
            method,
            path,
            secret_ref,
            body,
        };
        let exchange = timeout(Duration::from_millis(1450), Box::pin(self.exchange(ordinal, request)));
        let outcome = tokio::select! {
            biased;
            _=reply.closed()=>Err("timeout"),
            done=exchange=>done.unwrap_or(Err("timeout")),
        };
        match outcome {
            Ok(response) => {
                let status = response.status;
                reply
                    .send(Ok((status, response.body)))
                    .map_err(|_| laravel::abort(409))?;
                Ok(status)
            }
            Err(reason) => {
                let _ = reply.send(Err(()));
                Box::pin(ledger::failed(self.id, ordinal, reason)).await?;
                Err(laravel::abort(if reason == "limited" { 429 } else { 409 }))
            }
        }
    }

    async fn invoke(&self, component: &[u8]) -> laravel::Result<Value> {
        let (sender, mut rx) = mpsc::channel::<guest::Request>(1);
        let hash = cpk::digest(component);
        let future = guest::invoke(component, &hash, sender);
        tokio::pin!(future);
        let mut ordinal = 0;
        let mut last = None;
        let status = loop {
            tokio::select! {
                result=&mut future=>break result,
                next=rx.recv()=>{
                    let Some(call)=next else{break future.await;};
                    ordinal+=1;
                    abort_unless(ordinal<=4,429)?;
                    last=Some(Box::pin(self.request(ordinal,call)).await?);
                }
            }
        }
        .map_err(|_| laravel::abort(409))?;
        abort_unless(last == Some(status), 409)?;
        db::transaction(async |_| {
            Box::pin(self.check(false)).await?;
            Box::pin(catalog::finish(
                &self.caller,
                self.permit.request(),
                &support(),
                self.id,
                true,
                0,
                0,
            ))
            .await?;
            Ok(json!({"run_id":self.id,"status":status}))
        })
        .await
    }
}

pub(super) async fn execute(user: &User, input: Value) -> laravel::Result<Value> {
    let input = serde_json::from_value::<Input>(input).map_err(|_| laravel::abort(422))?;
    let (run, component) = db::transaction(async |_| Box::pin(begin(user, input)).await).await?;
    let remaining = run
        .permit
        .request()
        .deadline_ms
        .saturating_sub(now())
        .min(RUN_MS as u64);
    let result = timeout(Duration::from_millis(remaining), Box::pin(run.invoke(&component)))
        .await
        .unwrap_or_else(|_| Err(laravel::abort(504)));
    if result.is_err() {
        ledger::cancel(run.id).await?;
    }
    result
}
