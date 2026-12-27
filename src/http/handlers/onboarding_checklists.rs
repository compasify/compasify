use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateOnboardingChecklistInput {
    pub dismissed: Option<bool>,
    #[validate(one_of(["create_org", "create_project", "create_issue", "invite_teammate", "customize_board"]))]
    pub toggle_step: Option<String>,
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    input: ValidRequest<UpdateOnboardingChecklistInput>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();

    let mut dismissed = user
        .onboarding_state
        .get("dismissed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut completed_steps: Vec<String> = user
        .onboarding_state
        .get("completed_steps")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();

    if let Some(next_dismissed) = form.dismissed {
        dismissed = next_dismissed;
    }

    if let Some(step) = form.toggle_step {
        if let Some(pos) = completed_steps.iter().position(|s| s == &step) {
            completed_steps.remove(pos);
        } else {
            completed_steps.push(step);
        }
    }

    let next_state = json!({
        "dismissed": dismissed,
        "completed_steps": completed_steps,
    });

    update!(user {
        onboarding_state: next_state.clone(),
    })
    .await?;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({ "onboarding": next_state })).into_response());
    }

    Ok(Redirect::back().into_response())
}
