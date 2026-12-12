use laravel::db;
use laravel::http::Response;
use laravel::inertia;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, ValidRequest, invalid};
use serde_json::{Value, json};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{Issue, IssuePolicy, NotificationEmailMode, NotificationMute, NotificationPreference, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateNotificationPreferenceInput {
    pub channel_in_app: Sometimes<bool>,
    pub email_mode: Sometimes<NotificationEmailMode>,
    pub digest_hour_utc: Sometimes<i32>,
}

pub fn preference_dto(pref: &NotificationPreference) -> Value {
    json!({
        "channel_in_app": pref.channel_in_app,
        "email_mode": pref.email_mode,
        "digest_hour_utc": pref.digest_hour_utc,
    })
}

pub async fn show(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let pref = NotificationPreference::for_user_in_org(user.id, org.id).await?;
    let muted_issue_ids = NotificationMute::muted_issue_ids(user.id, Some(org.id)).await?;

    Ok(Json(json!({
        "preferences": preference_dto(&pref),
        "muted_issue_ids": muted_issue_ids,
    }))
    .into_response())
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<UpdateNotificationPreferenceInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, request) = input.into_parts();

    let mut pref = NotificationPreference::for_user_in_org(user.id, org.id).await?;

    if let Sometimes::Present(hour) = form.digest_hour_utc {
        if !(0..=23).contains(&hour) {
            invalid!(digest_hour_utc => "Digest hour must be between 0 and 23 UTC.");
        }
        update!(pref { digest_hour_utc: hour }).await?;
    }
    if let Sometimes::Present(in_app) = form.channel_in_app {
        update!(pref { channel_in_app: in_app }).await?;
    }
    if let Sometimes::Present(email_mode) = form.email_mode {
        update!(pref { email_mode }).await?;
    }

    if wants_json(&request) {
        return Ok(Json(json!({
            "preferences": preference_dto(&pref),
        }))
        .into_response());
    }

    inertia::flash("toast", "Notification preferences updated.")?;
    Ok(Redirect::back().into_response())
}

pub async fn mute_issue(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;

    let uid = user.id as i64;
    let oid = issue.organization_id as i64;
    let iid = issue.id as i64;
    let now = laravel::now();
    db::query!(
        "INSERT INTO notification_mutes (user_id, organization_id, issue_id, created_at)
         VALUES ({uid}, {oid}, {iid}, {now})
         ON CONFLICT (user_id, issue_id) DO NOTHING"
    )
    .insert()
    .await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "muted": true,
            "issue_id": issue.id,
        }))
        .into_response());
    }

    inertia::flash("toast", format!("Muted notifications for {}.", issue.key))?;
    Ok(Redirect::back().into_response())
}

pub async fn unmute_issue(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;

    let uid = user.id as i64;
    let iid = issue.id as i64;
    db::query!("DELETE FROM notification_mutes WHERE user_id = {uid} AND issue_id = {iid}")
        .delete()
        .await?;

    if wants_json(&request) {
        return Ok(Json(json!({
            "muted": false,
            "issue_id": issue.id,
        }))
        .into_response());
    }

    inertia::flash("toast", format!("Unmuted notifications for {}.", issue.key))?;
    Ok(Redirect::back().into_response())
}

fn wants_json(request: &Request) -> bool {
    request.wants_json() && request.header("x-inertia").is_none()
}
