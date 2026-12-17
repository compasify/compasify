use laravel::broadcast;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::events::IssueUpdated;
use crate::models::{ActivityAction, Issue, IssueActivity, IssuePolicy, IssueWebLink, User};

const MAX_URL_LEN: usize = 2048;
const MAX_TITLE_LEN: usize = 255;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreIssueWebLinkInput {
    #[validate(required, max_length(2048))]
    pub url: String,
    #[validate(max_length(255))]
    pub title: Option<String>,
}

fn normalize_web_url(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_URL_LEN {
        return Err("Please enter a valid URL (up to 2048 characters).");
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("URL must not contain spaces or control characters.");
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &trimmed[8..]
    } else if lower.starts_with("http://") {
        &trimmed[7..]
    } else {
        return Err("Only http:// and https:// links are allowed.");
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains('@') {
        return Err("Please enter a URL with a valid host.");
    }
    Ok(trimmed.to_owned())
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        input.to_owned()
    } else {
        input.chars().take(max_chars).collect()
    }
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    input: ValidRequest<StoreIssueWebLinkInput>,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::link, &issue).await?;
    let (form, request) = input.into_parts();

    let url = match normalize_web_url(&form.url) {
        Ok(url) => url,
        Err(msg) => invalid!(url => msg),
    };
    let title = form
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| truncate_chars(s, MAX_TITLE_LEN))
        .unwrap_or_else(|| truncate_chars(&url, MAX_TITLE_LEN));

    let web_link = db::transaction(async |_| {
        let created = create!(IssueWebLink {
            issue_id: issue.id,
            url: &url,
            title: &title,
            created_by: user.id,
            created_at: laravel::now(),
        })
        .await?;

        create!(IssueActivity {
            issue_id: issue.id,
            actor_id: Some(user.id),
            action: ActivityAction::Linked,
            field_name: Some("web_link"),
            new_value: Some(json!({ "url": url, "title": title })),
            new_display: Some(title.clone()),
            created_at: laravel::now(),
        })
        .await?;

        Ok(created)
    })
    .await?;

    broadcast_links_changed(&issue, user.id).await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(web_link).into_response());
    }

    Ok(Redirect::back().into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    issue: Issue,
    web_link: IssueWebLink,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::link, &issue).await?;
    if web_link.issue_id != issue.id {
        return Err(laravel::abort(404));
    }

    web_link.delete().await?;
    broadcast_links_changed(&issue, user.id).await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "deleted": true })).into_response());
    }

    Ok(Redirect::back().into_response())
}

async fn broadcast_links_changed(issue: &Issue, actor_id: u64) {
    let _ = broadcast::event(IssueUpdated {
        issue_id: issue.id,
        organization_id: issue.organization_id,
        project_id: issue.project_id,
        issue_key: issue.key.clone(),
        actor_id,
        updated_fields: vec!["links".into()],
        description_version: issue.description_version,
        assignee_changed: false,
        mentioned_user_ids: Vec::new(),
        mentioned_team_ids: Vec::new(),
        automation_depth: 0,
    })
    .to_others()
    .await;
}
