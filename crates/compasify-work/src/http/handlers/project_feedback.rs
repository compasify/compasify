use laravel::http::Created;
use laravel::inertia;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::json;

use crate::models::{Project, ProjectFeedback, ProjectPolicy, User};
use crate::services::audit_logger::AuditLogger;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreProjectFeedbackInput {
    #[validate(max_length(32))]
    pub category: Option<String>,
    pub rating: Option<i32>,
    #[validate(required, max_length(2000))]
    pub message: String,
    #[validate(max_length(500))]
    pub page_url: Option<String>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    input: ValidRequest<StoreProjectFeedbackInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let (form, request) = input.into_parts();

    let category = match form
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("improvement")
    {
        "bug" => "bug",
        "improvement" => "improvement",
        "other" => "other",
        _ => invalid!(category => "Feedback category must be bug, improvement, or other."),
    };

    if let Some(rating) = form.rating
        && !(1..=5).contains(&rating)
    {
        invalid!(rating => "Rating must be between 1 and 5.");
    }

    let message = form.message.trim().to_owned();
    if message.is_empty() {
        invalid!(message => "Feedback message is required.");
    }

    let page_url = form
        .page_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(500).collect::<String>());

    let feedback = create!(ProjectFeedback {
        organization_id: project.organization_id,
        project_id: project.id,
        user_id: user.id,
        category,
        rating: form.rating,
        message: &message,
        page_url: page_url.as_deref(),
    })
    .await?;

    let _ = AuditLogger::record_from_request(
        &request,
        project.organization_id,
        user.id,
        "projects",
        "project.feedback_submitted",
        Some("ProjectFeedback"),
        Some(feedback.id),
        format!("Submitted feedback for project {}", project.key),
        json!({
            "project_id": project.id,
            "category": category,
            "rating": form.rating,
        }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Created(feedback).into_response());
    }

    inertia::flash("toast", "Thank you for your feedback!")?;
    Ok(Redirect::back().into_response())
}
