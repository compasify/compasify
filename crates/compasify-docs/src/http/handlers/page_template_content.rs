use std::collections::HashMap;

use laravel::http::Response;
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Page, PagePolicy, PageSpace, PageTemplate, PageTemplatePolicy, Project, User};
use crate::services::{docs_template_locale, docs_templates};

#[laravel::input]
#[validate(authenticated)]
pub struct PageTemplateContentInput {
    pub template_id: u64,
    pub template_inputs: Option<HashMap<String, String>>,
}

/// A template's body with its variables filled in for an existing page, so an empty page can
/// start from it instead of being replaced by a new one.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<PageTemplateContentInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    let template = PageTemplate::find(input.template_id).await?.or_abort(404)?;
    user.authorize(PageTemplatePolicy::view, &template).await?;
    if template.organization_id.is_some_and(|id| id != page.organization_id) {
        return Err(laravel::abort(404));
    }
    let template = docs_template_locale::localize(template, &user.locale);
    let space = match page.space_id {
        Some(id) => PageSpace::find(id).await?,
        None => None,
    };
    let project = match space.as_ref().and_then(|space| space.project_id) {
        Some(id) => Project::find(id).await?,
        None => None,
    };
    let resolver =
        docs_templates::TemplateVariableResolver::new(&user, space.as_ref(), project.as_ref(), input.template_inputs);
    Ok(Json(json!({ "content_json": resolver.resolve_doc(&template.content_json) })).into_response())
}
