use laravel::db;
use laravel::http::{Next, middleware};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use sha2::{Digest, Sha256};

use compasify_core::services::org_context::ensure_user_has_organization;
use crate::http::guards::token_allowed_project_ids;
use crate::models::{Issue, IssueKeyRedirect, IssuePolicy, User, WorkLease};
use crate::services::audit_logger::AuditLogger;

#[middleware]
pub async fn authorize_work(
    Authenticated(mut user): Authenticated<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let issue = resolve_issue_param(&mut user, request.route("key").or_abort(404)?).await?;
    if token_allowed_project_ids(&request).is_some_and(|ids| !ids.contains(&issue.project_id)) {
        return Err(laravel::abort(403));
    }
    user.authorize(IssuePolicy::view, &issue).await?;
    user.authorize(IssuePolicy::work, &issue).await?;
    Ok(next.run(request).await)
}

#[laravel::input]
#[validate(authenticated)]
pub struct LeaseInput {
    pub lease_ttl: i32,
    pub lease_id: Option<u64>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(key): Params<String>,
    form: ValidRequest<LeaseInput>,
) -> laravel::Result<Json<WorkLease>> {
    let (input, request) = form.into_parts();
    if input.lease_id.is_some() {
        invalid!(lease_id => "Omit lease_id when claiming work.");
    }
    change(user, key, &request, input).await
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(key): Params<String>,
    form: ValidRequest<LeaseInput>,
) -> laravel::Result<Json<WorkLease>> {
    let (input, request) = form.into_parts();
    if input.lease_id.is_none() {
        invalid!(lease_id => "A heartbeat or release requires the current lease ID.");
    }
    change(user, key, &request, input).await
}

async fn change(mut user: User, key: String, request: &Request, input: LeaseInput) -> laravel::Result<Json<WorkLease>> {
    if !(1..=3600).contains(&input.lease_ttl) && !(input.lease_id.is_some() && input.lease_ttl == 0) {
        invalid!(lease_ttl => "Use 1–3600 seconds, or zero to release an existing lease.");
    }
    let id = resolve_issue_param(&mut user, &key).await?.id as i64;
    // Keep lease fingerprints distinct from the token hashes used for authentication.
    let credential_digest = lease_credential_digest(request.bearer_token().or_abort(401)?);
    db::transaction(async |_| {
        // Lock the parent even on the first claim, when no lease row exists yet.
        let issue = db::query!("SELECT * FROM issues WHERE id = {id} AND deleted_at IS NULL FOR UPDATE")
            .select_one_as::<Issue>()
            .await?
            .or_abort(404)?;
        if token_allowed_project_ids(request).is_some_and(|ids| !ids.contains(&issue.project_id)) {
            return Err(laravel::abort(403));
        }
        user.authorize(IssuePolicy::view, &issue).await?;
        user.authorize(IssuePolicy::work, &issue).await?;
        let latest = WorkLease::query()
            .filter(WorkLease::issue_id.eq(issue.id))
            .order_by(WorkLease::id.desc())
            .first()
            .await?;
        let now: laravel::time::Timestamp = laravel::now().into();
        let expires_at = now + input.lease_ttl.seconds();
        let (lease, action) = match (latest.filter(|lease| lease.expires_at > now), input.lease_id) {
            (None, None) => (
                create!(WorkLease {
                    issue_id: issue.id,
                    user_id: user.id,
                    credential_digest: &credential_digest,
                    expires_at
                })
                .await?,
                "lease.claimed",
            ),
            (Some(mut lease), Some(id))
                if lease.id == id && lease.user_id == user.id && lease.credential_digest == credential_digest =>
            {
                update!(lease { expires_at }).await?;
                (
                    lease,
                    if input.lease_ttl == 0 {
                        "lease.released"
                    } else {
                        "lease.renewed"
                    },
                )
            }
            _ => return Err(laravel::abort(409)),
        };
        if user.is_agent() {
            AuditLogger::record(
                issue.organization_id,
                Some(user.id),
                "agents",
                action,
                Some("work_lease"),
                Some(lease.id),
                "Agent changed an advisory lease",
                serde_json::json!({
                    "project_id":issue.project_id, "issue_id":issue.id, "expires_at":lease.expires_at
                }),
                None,
            )
            .await?;
        }
        Ok(Json(lease))
    })
    .await
}

async fn resolve_issue_param(user: &mut User, raw_key: &str) -> laravel::Result<Issue> {
    let trimmed = raw_key.trim();
    if let Ok(id) = trimmed.parse::<u64>() {
        let issue = Issue::find_or_fail(id).await?;
        if issue.deleted_at.is_some() {
            return Err(laravel::abort(404));
        }
        return Ok(issue);
    }

    let upper = trimmed.to_ascii_uppercase();
    let org = ensure_user_has_organization(user).await?;

    if let Some(issue) =
        Issue::first_where(Issue::organization_id.eq(org.id) & Issue::key.eq(&upper) & Issue::deleted_at.is_null())
            .await?
    {
        return Ok(issue);
    }

    if let Some(redir) = IssueKeyRedirect::first_where(
        IssueKeyRedirect::organization_id.eq(org.id) & IssueKeyRedirect::old_key.eq(&upper),
    )
    .await?
    {
        let issue = Issue::find_or_fail(redir.issue_id).await?;
        if issue.deleted_at.is_some() {
            return Err(laravel::abort(404));
        }
        return Ok(issue);
    }

    Err(laravel::abort(404))
}

pub fn lease_credential_digest(bearer: &str) -> String {
    hex::encode(
        Sha256::new()
            .chain_update(b"compasify:work-lease:v1\0")
            .chain_update(bearer.as_bytes())
            .finalize(),
    )
}
