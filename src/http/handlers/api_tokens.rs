use std::collections::BTreeSet;

use laravel::http::{Created, NoContent};
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::validation::invalid;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::models::{PersonalApiToken, Project, ProjectPolicy, User};

pub const AVAILABLE_TOKEN_SCOPES: &[&str] = &[
    "read:user",
    "read:projects",
    "write:projects",
    "read:issues",
    "write:issues",
    "read:comments",
    "write:comments",
    "read:sprints",
    "write:sprints",
    "read:webhooks",
    "write:webhooks",
    "read:docs",
    "write:docs",
    "read:goals",
    "write:goals",
];

fn is_valid_token_scope(scope: &str) -> bool {
    matches!(scope, "*" | "read" | "write") || AVAILABLE_TOKEN_SCOPES.contains(&scope)
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateApiTokenInput {
    #[validate(required, max_length(100))]
    pub name: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub project_ids: Option<Vec<u64>>,
    #[validate(min_value(1), max_value(3650))]
    pub expires_in_days: Option<i64>,
}

pub async fn index(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let tokens = PersonalApiToken::query()
        .filter(PersonalApiToken::user_id.eq(user.id))
        .order_by(PersonalApiToken::created_at.desc())
        .get()
        .await?;

    if request.wants_json() {
        return Ok(Json(json!({ "tokens": tokens })).into_response());
    }

    Ok(Redirect::to("/profile").into_response())
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: laravel::validation::ValidRequest<CreateApiTokenInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();

    let scopes = if form.scopes.is_empty() {
        vec!["read".to_owned(), "write".to_owned()]
    } else {
        let mut normalized = Vec::with_capacity(form.scopes.len());
        let mut seen = BTreeSet::new();
        for raw in form.scopes {
            let trimmed = raw.trim().to_owned();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed == "system:apps" {
                laravel::abort_unless(
                    user.is_super_admin
                        && !user.is_agent()
                        && user.suspended_at.is_none()
                        && form.project_ids.as_ref().is_none_or(Vec::is_empty),
                    403,
                )?;
            } else if !is_valid_token_scope(&trimmed) {
                invalid!(scopes => format!("Unsupported API token scope '{trimmed}'."));
            }
            if seen.insert(trimmed.clone()) {
                normalized.push(trimmed);
            }
        }
        if normalized.is_empty() {
            vec!["read".to_owned(), "write".to_owned()]
        } else {
            normalized
        }
    };

    let project_ids: Option<laravel::db::Json<Vec<u64>>> = match form.project_ids {
        Some(raw_ids) if !raw_ids.is_empty() => {
            let unique_ids: Vec<u64> = raw_ids.into_iter().collect::<BTreeSet<_>>().into_iter().collect();
            for &pid in &unique_ids {
                let Some(project) = Project::find(pid).await? else {
                    invalid!(project_ids => format!("Project {pid} does not exist or is inaccessible."));
                };
                if !user.can(ProjectPolicy::browse, &project).await? {
                    invalid!(project_ids => format!("You do not have access to project {pid}."));
                }
            }
            Some(laravel::db::Json(unique_ids))
        }
        _ => None,
    };

    let plaintext = format!("jc_{}", laravel::str::random(40));
    let prefix: String = plaintext.chars().take(12).collect();
    let hash = hex::encode(Sha256::digest(plaintext.as_bytes()));
    let expires_at = form
        .expires_in_days
        .map(|days| laravel::now().plus(days.days()).timestamp());

    let token = create!(PersonalApiToken {
        user_id: user.id,
        name: form.name.trim(),
        token_prefix: prefix,
        token_hash: hash,
        scopes: laravel::db::Json(scopes),
        project_ids,
        expires_at,
    })
    .await?;

    if request.wants_json() {
        return Ok(Created(json!({
            "plaintext_token": plaintext,
            "token": token,
        }))
        .into_response());
    }

    inertia::flash("new_api_token", plaintext)?;
    inertia::flash("toast", "API token created.")?;
    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(token_id): Params<u64>,
    request: Request,
) -> laravel::Result<Response> {
    let token = PersonalApiToken::find_or_fail(token_id).await?;
    laravel::abort_unless(token.user_id == user.id, 404)?;

    token.delete().await?;

    if request.wants_json() {
        return Ok(NoContent.into_response());
    }

    inertia::flash("toast", "API token revoked.")?;
    Ok(Redirect::back().into_response())
}
