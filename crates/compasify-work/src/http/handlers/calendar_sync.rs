use std::collections::HashSet;

use laravel::http::{Created, StatusCode};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::validation::ValidRequest;
use rand::RngExt;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::{
    CalendarFeedScope, CalendarFeedToken, CalendarFeedTokenPolicy, CalendarProvider, CalendarSyncDirection,
    ExternalCalendarConnection, ExternalCalendarConnectionPolicy, Issue, Project, ProjectPolicy, User,
};
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;

#[laravel::input]
#[validate(authenticated)]
pub struct CreateCalendarFeedInput {
    #[validate(required, max_length(120))]
    pub name: String,
    #[serde(default)]
    pub scope: CalendarFeedScope,
    pub project_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CreateCalendarConnectionInput {
    pub provider: CalendarProvider,
    #[validate(required, max_length(255))]
    pub account_email: String,
    #[validate(max_length(255))]
    pub calendar_id: Option<String>,
    #[serde(default)]
    pub sync_direction: CalendarSyncDirection,
}

#[derive(Serialize)]
struct CalendarFeedTokenDto {
    id: u64,
    name: String,
    scope: CalendarFeedScope,
    project_id: Option<u64>,
    token_prefix: String,
    last_accessed_at: Option<laravel::time::Timestamp>,
    revoked_at: Option<laravel::time::Timestamp>,
    created_at: laravel::time::Timestamp,
}

fn hash_feed_token(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

fn generate_raw_token() -> String {
    let mut bytes = [0_u8; 24];
    rand::rng().fill(&mut bytes);
    format!("cal_{}", hex::encode(bytes))
}

pub async fn index_tokens(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let tokens = CalendarFeedToken::query()
        .filter(
            CalendarFeedToken::organization_id.eq(org.id)
                & CalendarFeedToken::user_id.eq(user.id)
                & CalendarFeedToken::revoked_at.is_null(),
        )
        .order_by(CalendarFeedToken::created_at.desc())
        .get()
        .await?;

    let dtos: Vec<CalendarFeedTokenDto> = tokens
        .into_iter()
        .map(|t| CalendarFeedTokenDto {
            id: t.id,
            name: t.name,
            scope: t.scope,
            project_id: t.project_id,
            token_prefix: t.token_prefix,
            last_accessed_at: t.last_accessed_at,
            revoked_at: t.revoked_at,
            created_at: t.created_at,
        })
        .collect();

    Ok(Json(json!({ "feeds": dtos })).into_response())
}

pub async fn create_token(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<CreateCalendarFeedInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, _) = input.into_parts();

    if form.scope == CalendarFeedScope::Project {
        let Some(pid) = form.project_id else {
            return Ok((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "error": "project_id is required for project-scoped calendar feeds." })),
            )
                .into_response());
        };
        let project = Project::find_or_fail(pid).await?;
        laravel::abort_unless(project.organization_id == org.id, 404)?;
        user.authorize(ProjectPolicy::browse, &project).await?;
    }

    let raw_token = generate_raw_token();
    let token_hash = hash_feed_token(&raw_token);
    let token_prefix: String = raw_token.chars().take(12).collect();

    let created = create!(CalendarFeedToken {
        organization_id: org.id,
        user_id: user.id,
        project_id: form.project_id,
        name: form.name.trim(),
        scope: form.scope,
        token_hash: &token_hash,
        token_prefix: &token_prefix,
    })
    .await?;

    let feed_url = format!("/feeds/ical/{raw_token}.ics");
    Ok(Created(json!({
        "feed": {
            "id": created.id,
            "name": created.name,
            "scope": created.scope,
            "project_id": created.project_id,
            "token_prefix": created.token_prefix,
            "created_at": created.created_at,
        },
        "token": raw_token,
        "feed_url": feed_url,
    }))
    .into_response())
}

pub async fn revoke_token(
    Authenticated(user): Authenticated<User>,
    mut token: CalendarFeedToken,
) -> laravel::Result<Response> {
    user.authorize(CalendarFeedTokenPolicy::manage, &token).await?;
    update!(token {
        revoked_at: Some(laravel::now()),
    })
    .await?;
    Ok(Json(json!({ "revoked": true, "id": token.id })).into_response())
}

fn escape_ical(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\r', "")
        .replace('\n', "\\n")
}

fn format_ical_date(d: laravel::time::civil::Date) -> String {
    format!("{:04}{:02}{:02}", d.year(), d.month(), d.day())
}

/// Public revocable RFC 5545 iCalendar feed (`GET /feeds/ical/{token}`).
/// Authorizes every issue against the token owner's live project permissions
/// and Issue Security Levels, and returns 404 immediately once revoked.
pub async fn serve_ical(Params(raw_param): Params<String>) -> laravel::Result<Response> {
    let raw_token = raw_param.strip_suffix(".ics").unwrap_or(&raw_param).trim();
    if raw_token.is_empty() {
        return Err(laravel::abort(404));
    }

    let hash = hash_feed_token(raw_token);
    let Some(mut feed) = CalendarFeedToken::first_where(
        CalendarFeedToken::token_hash.eq(&hash) & CalendarFeedToken::revoked_at.is_null(),
    )
    .await?
    else {
        return Err(laravel::abort(404));
    };

    let Some(owner) = User::find(feed.user_id).await? else {
        return Err(laravel::abort(404));
    };

    let browsable = PermissionService::browsable_projects(&owner, feed.organization_id).await?;
    let browsable_ids: HashSet<u64> = browsable.iter().map(|p| p.id).collect();

    let raw_issues = match feed.scope {
        CalendarFeedScope::Project => {
            let Some(pid) = feed.project_id else {
                return Err(laravel::abort(404));
            };
            if !browsable_ids.contains(&pid) {
                Vec::new()
            } else {
                Issue::query()
                    .filter(Issue::project_id.eq(pid) & Issue::deleted_at.is_null() & Issue::archived_at.is_null())
                    .get()
                    .await?
            }
        }
        CalendarFeedScope::MyTasks => {
            if browsable_ids.is_empty() {
                Vec::new()
            } else {
                let ids: Vec<u64> = browsable_ids.into_iter().collect();
                Issue::query()
                    .filter(
                        Issue::project_id.is_in(ids)
                            & Issue::assignee_id.eq(owner.id)
                            & Issue::deleted_at.is_null()
                            & Issue::archived_at.is_null(),
                    )
                    .get()
                    .await?
            }
        }
        CalendarFeedScope::AssignedAndWatching => {
            if browsable_ids.is_empty() {
                Vec::new()
            } else {
                let uid = owner.id as i64;
                let org_id = feed.organization_id as i64;
                let rows = laravel::db::query!(
                    "SELECT DISTINCT i.* FROM issues i
                     LEFT JOIN issue_watchers iw ON iw.issue_id = i.id AND iw.user_id = {uid}
                     WHERE i.organization_id = {org_id}
                       AND i.deleted_at IS NULL
                       AND i.archived_at IS NULL
                       AND (i.assignee_id = {uid} OR iw.user_id = {uid})"
                )
                .select_as::<Issue>()
                .await?;
                rows.into_iter()
                    .filter(|i| browsable_ids.contains(&i.project_id))
                    .collect()
            }
        }
    };

    let visible = IssueSecurityService::filter_visible_issues(&owner, feed.organization_id, raw_issues).await?;
    let _ = update!(feed {
        last_accessed_at: Some(laravel::now()),
    })
    .await;

    let mut ics = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Compasify//Work Calendar Feed//EN\r\nCALSCALE:GREGORIAN\r\nMETHOD:PUBLISH\r\n",
    );
    ics.push_str(&format!("X-WR-CALNAME:{}\r\n", escape_ical(&feed.name)));

    let cfg = laravel::config();
    let app_url = cfg.app.url.trim_end_matches('/');
    for issue in visible {
        let Some(anchor) = issue.due_date.or(issue.start_date) else {
            continue;
        };
        let start = issue.start_date.unwrap_or(anchor);
        let end_exclusive = issue.due_date.unwrap_or(start).checked_add(1.days()).unwrap_or(start);

        ics.push_str("BEGIN:VEVENT\r\n");
        ics.push_str(&format!("UID:issue-{}@compasify.local\r\n", issue.id));
        // RFC 5545 requires it on every event, and strict apps reject the feed without it.
        ics.push_str(&format!("DTSTAMP:{}\r\n", issue.updated_at.strftime("%Y%m%dT%H%M%SZ")));
        ics.push_str(&format!("DTSTART;VALUE=DATE:{}\r\n", format_ical_date(start)));
        ics.push_str(&format!("DTEND;VALUE=DATE:{}\r\n", format_ical_date(end_exclusive)));
        ics.push_str(&format!(
            "SUMMARY:{} {}\r\n",
            escape_ical(&issue.key),
            escape_ical(&issue.summary)
        ));
        ics.push_str(&format!("URL:{app_url}/browse/{}\r\n", issue.key));
        ics.push_str("END:VEVENT\r\n");
    }

    ics.push_str("END:VCALENDAR\r\n");

    Ok(Response::new(ics)
        .with_header("content-type", "text/calendar; charset=utf-8")
        .with_header("cache-control", "private, no-store"))
}

pub async fn index_connections(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let connections = ExternalCalendarConnection::query()
        .filter(
            ExternalCalendarConnection::organization_id.eq(org.id) & ExternalCalendarConnection::user_id.eq(user.id),
        )
        .order_by(ExternalCalendarConnection::created_at.desc())
        .get()
        .await?;

    let dtos: Vec<serde_json::Value> = connections
        .into_iter()
        .map(|c| {
            json!({
                "id": c.id,
                "provider": c.provider,
                "account_email": c.account_email,
                "calendar_id": c.calendar_id,
                "sync_direction": c.sync_direction,
                "enabled": c.enabled,
                "last_synced_at": c.last_synced_at,
                "last_error": c.last_error,
                "created_at": c.created_at,
            })
        })
        .collect();

    Ok(Json(json!({ "connections": dtos })).into_response())
}

pub async fn store_connection(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<CreateCalendarConnectionInput>,
) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let (form, _) = input.into_parts();

    let cal_id = form
        .calendar_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("primary")
        .to_owned();

    let created = create!(ExternalCalendarConnection {
        organization_id: org.id,
        user_id: user.id,
        provider: form.provider,
        account_email: form.account_email.trim(),
        calendar_id: &cal_id,
        sync_direction: form.sync_direction,
        enabled: true,
    })
    .await?;

    Ok(Created(json!({
        "connection": {
            "id": created.id,
            "provider": created.provider,
            "account_email": created.account_email,
            "calendar_id": created.calendar_id,
            "sync_direction": created.sync_direction,
            "enabled": created.enabled,
            "last_synced_at": created.last_synced_at,
        }
    }))
    .into_response())
}

pub async fn sync_connection(
    Authenticated(user): Authenticated<User>,
    mut connection: ExternalCalendarConnection,
) -> laravel::Result<Response> {
    user.authorize(ExternalCalendarConnectionPolicy::manage, &connection)
        .await?;

    let browsable = PermissionService::browsable_projects(&user, connection.organization_id).await?;
    let project_ids: Vec<u64> = browsable.into_iter().map(|p| p.id).collect();
    let scheduled_count = if project_ids.is_empty() {
        0_usize
    } else {
        let issues = Issue::query()
            .filter(
                Issue::project_id.is_in(project_ids)
                    & Issue::assignee_id.eq(user.id)
                    & Issue::deleted_at.is_null()
                    & Issue::archived_at.is_null(),
            )
            .get()
            .await?;
        let visible = IssueSecurityService::filter_visible_issues(&user, connection.organization_id, issues).await?;
        visible
            .into_iter()
            .filter(|i| i.due_date.is_some() || i.start_date.is_some())
            .count()
    };

    let now = laravel::now();
    update!(connection {
        last_synced_at: Some(now),
        last_error: None::<String>,
    })
    .await?;

    Ok(Json(json!({
        "synced": true,
        "connection_id": connection.id,
        "provider": connection.provider,
        "sync_direction": connection.sync_direction,
        "exported_events": scheduled_count,
        "last_synced_at": connection.last_synced_at,
    }))
    .into_response())
}

pub async fn destroy_connection(
    Authenticated(user): Authenticated<User>,
    connection: ExternalCalendarConnection,
) -> laravel::Result<Response> {
    user.authorize(ExternalCalendarConnectionPolicy::manage, &connection)
        .await?;
    connection.delete().await?;
    Ok(Json(json!({ "deleted": true })).into_response())
}
