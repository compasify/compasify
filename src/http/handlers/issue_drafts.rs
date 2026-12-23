use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::http::Response;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::models::{Issue, IssuePolicy, Page, PagePolicy, Project, ProjectPermission, ProjectPolicy, User};
use crate::services::issue_draft::{self, MAX_SOURCE_CHARS};
use crate::services::page_ai::PromptImage;
use crate::services::permissions::PermissionService;
use compasify_docs::http::handlers::page_ai::map_ai_error;
use compasify_docs::http::handlers::page_synced_blocks::hydrate_synced_blocks_for_viewer;

/// Leaves room for the text within the 2 MB a JSON request may carry.
const MAX_IMAGE_BASE64_CHARS: usize = 1_800_000;

#[laravel::input]
#[validate(authenticated)]
pub struct IssueDraftInput {
    pub text: Option<String>,
    /// A PNG, JPEG or WebP picture as a data URL.
    pub image: Option<String>,
}

/// Suggests an issue from pasted text or a screenshot; the person still has to create it.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(form): Valid<IssueDraftInput>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    if !PermissionService::can_project(&user, &project, ProjectPermission::CreateIssues).await? {
        return Err(laravel::abort(403));
    }

    let text = form.text.as_deref().unwrap_or_default().trim();
    let image = form.image.as_deref().filter(|s| !s.is_empty());
    if text.is_empty() && image.is_none() {
        invalid!(text => "Describe the problem, or add a screenshot.");
    }
    // Cutting a longer text could drop the part that matters without anyone noticing.
    if text.chars().count() > MAX_SOURCE_CHARS {
        invalid!(text => "This text is too long. Keep the part that shows the problem.");
    }
    let image = match image {
        Some(url) => {
            let Some(image) = read_image(url) else {
                invalid!(image => "Use a PNG, JPEG or WebP picture of a smaller size.");
            };
            Some(image)
        }
        None => None,
    };

    match issue_draft::draft_issue(&project, text, image, user.locale.starts_with("vi")).await {
        Ok(draft) => Ok(Json(draft)
            .into_response()
            .with_header("cache-control", "private, no-store")),
        Err(err) => map_ai_error(err),
    }
}

#[laravel::input]
#[validate(authenticated)]
pub struct PageIssueDraftsInput {
    pub project_id: u64,
}

/// Suggests the issues a page calls for; the person picks which ones to create.
pub async fn from_page(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(form): Valid<PageIssueDraftsInput>,
) -> laravel::Result<Response> {
    if page.is_deleted() || page.moved_to_page_id.is_some() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::update, &page).await?;
    let project = Project::find(form.project_id).await?.or_abort(422)?;
    if project.organization_id != page.organization_id {
        invalid!(project_id => "The selected project does not exist.");
    }
    user.authorize(ProjectPolicy::create_issues, &project).await?;

    let content = hydrate_synced_blocks_for_viewer(&user, &page.content_json).await?;
    match issue_draft::draft_issues_from_page(&project, &page.title, &content, user.locale.starts_with("vi")).await {
        Ok(drafts) => Ok(Json(drafts)
            .into_response()
            .with_header("cache-control", "private, no-store")),
        Err(err) => map_ai_error(err),
    }
}

/// Writes up an issue as a page draft; nothing is saved until the person creates the page.
pub async fn doc_from_issue(Authenticated(user): Authenticated<User>, issue: Issue) -> laravel::Result<Response> {
    user.authorize(IssuePolicy::view, &issue).await?;
    match issue_draft::draft_doc_from_issue(&issue, user.locale.starts_with("vi")).await {
        Ok(draft) => Ok(Json(draft)
            .into_response()
            .with_header("cache-control", "private, no-store")),
        Err(err) => map_ai_error(err),
    }
}

fn read_image(data_url: &str) -> Option<PromptImage<'_>> {
    let (media_type, base64) = data_url.strip_prefix("data:")?.split_once(";base64,")?;
    if base64.len() > MAX_IMAGE_BASE64_CHARS {
        return None;
    }
    let bytes = STANDARD.decode(base64).ok()?;
    let is_expected = match media_type {
        "image/png" => bytes.starts_with(b"\x89PNG"),
        "image/jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "image/webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()),
        _ => false,
    };
    is_expected.then_some(PromptImage { media_type, base64 })
}
