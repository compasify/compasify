use std::collections::HashSet;

use laravel::auth::Auth;
use laravel::db::{self, col};
use laravel::hash::Password;
use laravel::http::NoContent;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::json;

use crate::models::{User, UserSession};

#[derive(Debug, Clone, Serialize)]
pub struct ActiveSessionDto {
    pub id: String,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub last_activity: Timestamp,
    pub is_current: bool,
}

#[derive(Debug, db::FromRow)]
struct DbSessionRow {
    id: String,
    ip_address: Option<String>,
    user_agent: Option<String>,
    last_activity: Timestamp,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LogoutOtherDevicesInput {
    #[validate(required, current_password)]
    pub password: Password,
}

pub async fn record_session(
    user_id: u64,
    session_id: &str,
    ip_address: Option<&str>,
    user_agent: Option<&str>,
) -> laravel::Result<()> {
    if session_id.trim().is_empty() {
        return Ok(());
    }

    let now = laravel::now();
    if let Some(mut existing) = UserSession::first_where(UserSession::session_id.eq(session_id)).await? {
        if existing.revoked_at.is_some() {
            return Ok(());
        }
        update!(existing {
            user_id,
            ip_address: ip_address.map(str::to_owned),
            user_agent: user_agent.map(str::to_owned),
            last_active_at: now,
        })
        .await?;
    } else {
        let _ = create!(UserSession {
            session_id,
            user_id,
            ip_address: ip_address.map(str::to_owned),
            user_agent: user_agent.map(str::to_owned),
            last_active_at: now,
        })
        .await;
    }

    Ok(())
}

pub async fn is_session_revoked(session_id: &str) -> laravel::Result<bool> {
    let Some(record) = UserSession::first_where(UserSession::session_id.eq(session_id)).await? else {
        return Ok(false);
    };
    Ok(record.revoked_at.is_some())
}

pub async fn list_active_sessions(
    user_id: u64,
    current_session_id: Option<&str>,
) -> laravel::Result<Vec<ActiveSessionDto>> {
    let tracked = UserSession::query()
        .filter(UserSession::user_id.eq(user_id) & UserSession::revoked_at.is_null())
        .order_by(UserSession::last_active_at.desc())
        .get()
        .await?;

    let mut seen = HashSet::with_capacity(tracked.len());
    let mut results = Vec::with_capacity(tracked.len());

    for row in tracked {
        let is_current = current_session_id.is_some_and(|cid| cid == row.session_id);
        seen.insert(row.session_id.clone());
        results.push(ActiveSessionDto {
            id: row.session_id,
            ip_address: row.ip_address,
            user_agent: row.user_agent,
            last_activity: row.last_active_at,
            is_current,
        });
    }

    // Merge any database session rows that were created outside middleware tracking.
    let db_rows: Vec<DbSessionRow> = db::table("sessions")
        .select(["id", "ip_address", "user_agent", "last_activity"])
        .filter(col("user_id").eq(user_id as i64))
        .order_by(col("last_activity").desc())
        .get()
        .await
        .unwrap_or_default();

    for row in db_rows {
        if !seen.contains(&row.id) {
            let is_current = current_session_id.is_some_and(|cid| cid == row.id);
            results.push(ActiveSessionDto {
                id: row.id,
                ip_address: row.ip_address,
                user_agent: row.user_agent,
                last_activity: row.last_activity,
                is_current,
            });
        }
    }

    Ok(results)
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let current_id = session.id();
    let sessions = list_active_sessions(user.id, Some(&current_id)).await?;

    if request.wants_json() {
        return Ok(Json(json!({ "sessions": sessions })).into_response());
    }

    Ok(Redirect::to("/profile").into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(session_id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let uid = user.id as i64;
    let now = laravel::now();

    db::table("sessions")
        .filter(col("id").eq(&session_id) & col("user_id").eq(uid))
        .delete()
        .await?;

    if let Some(mut tracked) =
        UserSession::first_where(UserSession::session_id.eq(&session_id) & UserSession::user_id.eq(user.id)).await?
    {
        update!(tracked {
            revoked_at: Some(now),
        })
        .await?;
    }

    if request.wants_json() {
        return Ok(NoContent.into_response());
    }

    inertia::flash("toast", "Session revoked.")?;
    Ok(Redirect::back().with("status", "Session revoked.").into_response())
}

pub async fn revoke_others(
    Authenticated(user): Authenticated<User>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let current_id = session.id();
    let revoked_count = revoke_other_sessions_for_user(user.id, &current_id).await?;

    if request.wants_json() {
        return Ok(Json(json!({ "revoked_count": revoked_count })).into_response());
    }

    inertia::flash("toast", "All other sessions revoked.")?;
    Ok(Redirect::back()
        .with("status", "All other sessions revoked.")
        .into_response())
}

pub async fn logout_other_devices(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    session: Session,
    Valid(input): Valid<LogoutOtherDevicesInput>,
) -> laravel::Result<Redirect> {
    auth.update_password(&input.password).await?;
    let current_id = session.id();
    let _ = revoke_other_sessions_for_user(user.id, &current_id).await;

    inertia::flash("toast", "Logged out of other devices.")?;
    Ok(Redirect::back().with("status", "Logged out of other devices."))
}

pub async fn revoke_other_sessions_for_user(user_id: u64, keep_session_id: &str) -> laravel::Result<u64> {
    let now = laravel::now();

    db::table("sessions")
        .filter(col("user_id").eq(user_id as i64) & col("id").ne(keep_session_id))
        .delete()
        .await?;

    let others = UserSession::query()
        .filter(
            UserSession::user_id.eq(user_id)
                & UserSession::session_id.ne(keep_session_id)
                & UserSession::revoked_at.is_null(),
        )
        .get()
        .await?;

    let count = others.len() as u64;
    for mut row in others {
        update!(row {
            revoked_at: Some(now.clone()),
        })
        .await?;
    }

    Ok(count)
}
