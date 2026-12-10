use laravel::db;
use laravel::http::Response;
use laravel::model::update;
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Notification, User};

pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let items = Notification::query()
        .filter(Notification::user_id.eq(user.id))
        .order_by(Notification::created_at.desc())
        .order_by(Notification::id.desc())
        .limit(40)
        .get()
        .await?;

    let unread_count = Notification::query()
        .filter(Notification::user_id.eq(user.id) & Notification::read_at.is_null())
        .count()
        .await?;

    Ok(Json(json!({
        "notifications": items,
        "unread_count": unread_count,
    }))
    .into_response())
}

pub async fn mark_read(
    Authenticated(user): Authenticated<User>,
    mut notification: Notification,
    request: Request,
) -> laravel::Result<Response> {
    if notification.user_id != user.id {
        return Err(laravel::abort(404));
    }

    if notification.read_at.is_none() {
        let now = laravel::now();
        update!(notification { read_at: Some(now) }).await?;
    }

    let unread_count = Notification::query()
        .filter(Notification::user_id.eq(user.id) & Notification::read_at.is_null())
        .count()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "ok": true,
            "unread_count": unread_count,
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn read_all(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let uid = user.id as i64;
    let now = laravel::now();
    db::query!("UPDATE notifications SET read_at = {now} WHERE user_id = {uid} AND read_at IS NULL")
        .update()
        .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "ok": true,
            "unread_count": 0,
        }))
        .into_response());
    }

    Ok(Redirect::back().into_response())
}
