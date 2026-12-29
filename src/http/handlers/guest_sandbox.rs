use compasify_core::services::organization_lifecycle;
use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{Comment, Issue, OrganizationMember, Project, ProjectPolicy, User, WorkItemShare};
use crate::services::issue_security::IssueSecurityService;
use crate::services::tiptap;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreGuestShareInput {
    pub guest_user_id: u64,
    pub issue_id: Option<u64>,
    #[validate(max_length(16))]
    pub access_level: Option<String>, // view | comment | edit
    pub expires_at: Option<Timestamp>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ToggleClientVisibilityInput {
    pub client_visible: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct GuestCommentInput {
    #[validate(required, max_length(4000))]
    pub body: String,
}

pub async fn store_share(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreGuestShareInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let level = match input.access_level.as_deref() {
        Some("comment") => "comment",
        Some("edit") => "edit",
        _ => "view",
    };

    let guest_in_org = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(project.organization_id)
            & OrganizationMember::user_id.eq(input.guest_user_id),
    )
    .await?
    .is_some();
    laravel::abort_unless(guest_in_org, 422)?;

    if let Some(iid) = input.issue_id {
        let iss = Issue::find_or_fail(iid).await?;
        laravel::abort_unless(iss.project_id == project.id, 404)?;
    }

    let share = create!(WorkItemShare {
        organization_id: project.organization_id,
        project_id: project.id,
        issue_id: input.issue_id,
        guest_user_id: input.guest_user_id,
        access_level: level,
        expires_at: input.expires_at,
        granted_by: Some(user.id),
    })
    .await?;

    Ok(Created(json!({ "share": share })))
}

pub async fn revoke_share(
    Authenticated(user): Authenticated<User>,
    share: WorkItemShare,
) -> laravel::Result<Json<Value>> {
    let project = Project::find_or_fail(share.project_id).await?;
    user.authorize(ProjectPolicy::administer, &project).await?;
    share.delete().await?;
    Ok(Json(json!({ "revoked": true })))
}

pub async fn toggle_client_visibility(
    Authenticated(user): Authenticated<User>,
    mut issue: Issue,
    Valid(input): Valid<ToggleClientVisibilityInput>,
) -> laravel::Result<Json<Value>> {
    let project = Project::find_or_fail(issue.project_id).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    laravel::abort_unless(IssueSecurityService::can_view(&user, &issue).await?, 404)?;
    update!(issue {
        client_visible: input.client_visible,
    })
    .await?;
    Ok(Json(json!({
        "issue_id": issue.id,
        "client_visible": issue.client_visible,
    })))
}

async fn resolve_active_guest_share(guest_user_id: u64, issue: &Issue) -> laravel::Result<Option<WorkItemShare>> {
    let now_sec = laravel::now().timestamp().as_second();
    let shares = WorkItemShare::query()
        .filter(
            WorkItemShare::guest_user_id.eq(guest_user_id)
                & WorkItemShare::project_id.eq(issue.project_id)
                & WorkItemShare::organization_id.is_not_in(organization_lifecycle::disabled_ids().await?),
        )
        .get()
        .await?;

    let rank = |lvl: &str| match lvl {
        "edit" => 3,
        "comment" => 2,
        _ => 1,
    };
    let mut best: Option<WorkItemShare> = None;
    for s in shares {
        if let Some(exp) = s.expires_at
            && exp.as_second() <= now_sec
        {
            continue;
        }
        if s.issue_id == Some(issue.id) || s.issue_id.is_none() {
            let replace = match &best {
                None => true,
                Some(cur) => rank(&s.access_level) > rank(&cur.access_level),
            };
            if replace {
                best = Some(s);
            }
        }
    }
    Ok(best)
}

/// Sandboxed Guest Home: returns ONLY active, non-expired shared client-visible work items!
/// Strictly hides internal org members, non-client-visible items, cost rates, and internal notes.
pub async fn list_shared_work(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let now_sec = laravel::now().timestamp().as_second();
    let shares = WorkItemShare::query()
        .filter(
            WorkItemShare::guest_user_id.eq(user.id)
                & WorkItemShare::organization_id.is_not_in(organization_lifecycle::disabled_ids().await?),
        )
        .get()
        .await?;

    let mut visible_items = Vec::new();
    for s in shares {
        if let Some(exp) = s.expires_at
            && exp.as_second() <= now_sec
        {
            continue;
        }
        if let Some(iid) = s.issue_id {
            if let Some(iss) = Issue::find(iid).await?
                && iss.client_visible
                && iss.deleted_at.is_none()
                && iss.security_level_id.is_none()
            {
                visible_items.push(json!({
                    "id": iss.id,
                    "key": iss.key,
                    "summary": iss.summary,
                    "access_level": s.access_level,
                    "expires_at": s.expires_at,
                }));
            }
        } else {
            let project_issues = Issue::query()
                .filter(
                    Issue::project_id.eq(s.project_id)
                        & Issue::client_visible.eq(true)
                        & Issue::deleted_at.is_null()
                        & Issue::security_level_id.is_null(),
                )
                .get()
                .await?;
            for iss in project_issues {
                visible_items.push(json!({
                    "id": iss.id,
                    "key": iss.key,
                    "summary": iss.summary,
                    "access_level": s.access_level,
                    "expires_at": s.expires_at,
                }));
            }
        }
    }

    Ok(Json(json!({ "shared_items": visible_items })))
}

/// Sandboxed Guest Issue View: enforces active share + `client_visible = true`,
/// strips 100% of Internal Notes (`is_internal = true`), internal costs, and security-restricted items.
pub async fn show_shared_issue(Authenticated(user): Authenticated<User>, issue: Issue) -> laravel::Result<Json<Value>> {
    if !issue.client_visible || issue.deleted_at.is_some() || issue.security_level_id.is_some() {
        return Err(laravel::abort(403));
    }
    let Some(share) = resolve_active_guest_share(user.id, &issue).await? else {
        return Err(laravel::abort(403));
    };

    // STRICT SECURITY ISOLATION: NEVER return comments with `is_internal = true`!
    let public_comments: Vec<Value> = Comment::query()
        .filter(Comment::issue_id.eq(issue.id) & Comment::is_internal.eq(false))
        .order_by(Comment::id.asc())
        .get()
        .await?
        .into_iter()
        .map(|c| {
            json!({
                "id": c.id,
                "body_text": c.body_text,
                "created_at": c.created_at,
            })
        })
        .collect();

    Ok(Json(json!({
        "issue": {
            "id": issue.id,
            "key": issue.key,
            "summary": issue.summary,
            "due_date": issue.due_date,
            "client_visible": issue.client_visible,
        },
        "access_level": share.access_level,
        "comments": public_comments,
    })))
}

pub async fn comment_shared_issue(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    Valid(input): Valid<GuestCommentInput>,
) -> laravel::Result<Created<Value>> {
    if !issue.client_visible || issue.deleted_at.is_some() || issue.security_level_id.is_some() {
        return Err(laravel::abort(403));
    }
    let Some(share) = resolve_active_guest_share(user.id, &issue).await? else {
        return Err(laravel::abort(403));
    };
    if share.access_level != "comment" && share.access_level != "edit" {
        return Err(laravel::abort(403));
    }

    let body = input.body.trim();
    let comment = create!(Comment {
        issue_id: issue.id,
        author_id: user.id,
        is_internal: false,
        body_json: tiptap::plain_text_to_doc(body),
        body_text: body,
    })
    .await?;

    Ok(Created(json!({
        "comment": { "id": comment.id, "body_text": comment.body_text, "is_internal": false }
    })))
}
