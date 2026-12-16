use laravel::auth::Access;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::{Value, json};

use crate::models::{Page, PageAsset, PagePolicy, User};
use crate::services::docs_openapi::{self, MAX_OPENAPI_SPEC_BYTES, OpenApiError};
use crate::services::file_storage;

#[laravel::input]
#[validate(authenticated)]
pub struct InspectOpenApiInput {
    #[validate(required, max_length(16))]
    pub source_type: String,
    pub spec_text: Option<String>,
    pub asset_id: Option<u64>,
    #[validate(max_length(2000))]
    pub spec_url: Option<String>,
}

pub async fn inspect(
    Authenticated(user): Authenticated<User>,
    page: Page,
    input: ValidRequest<InspectOpenApiInput>,
) -> laravel::Result<Json<Value>> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    user.authorize(PagePolicy::view, &page).await?;
    let (form, _req) = input.into_parts();

    let raw_spec = match form.source_type.trim() {
        "inline" => {
            let text = form.spec_text.unwrap_or_default();
            if text.trim().is_empty() {
                invalid!(spec_text => "OpenAPI specification text is required.");
            }
            if text.len() > MAX_OPENAPI_SPEC_BYTES {
                invalid!(spec_text => format!("OpenAPI spec exceeds the {MAX_OPENAPI_SPEC_BYTES} byte limit."));
            }
            text
        }
        "asset" => {
            let Some(asset_id) = form.asset_id.filter(|&id| id > 0) else {
                invalid!(asset_id => "Please select an attached OpenAPI spec file.");
            };
            let asset = PageAsset::find(asset_id).await?.or_abort(404)?;
            if asset.organization_id != page.organization_id {
                return Err(laravel::abort(404));
            }
            if asset.page_id != page.id {
                let asset_page = Page::find(asset.page_id).await?.or_abort(404)?;
                if asset_page.is_deleted() || PagePolicy::view(&user, &asset_page).await? != Access::allow() {
                    return Err(laravel::abort(404));
                }
            }
            if asset.size_bytes < 0 || asset.size_bytes as usize > MAX_OPENAPI_SPEC_BYTES {
                invalid!(asset_id => format!("OpenAPI spec asset exceeds the {MAX_OPENAPI_SPEC_BYTES} byte limit."));
            }

            let bytes = if asset.storage_disk == file_storage::imported::DISK {
                file_storage::imported::page_bytes(&asset).await?
            } else {
                let disk = file_storage::disk_for_stored(&asset.storage_disk).await?;
                disk.get(&asset.storage_path).await?.to_vec()
            };

            if bytes.len() > MAX_OPENAPI_SPEC_BYTES {
                invalid!(asset_id => format!("OpenAPI spec asset exceeds the {MAX_OPENAPI_SPEC_BYTES} byte limit."));
            }
            match String::from_utf8(bytes) {
                Ok(s) => s,
                Err(_) => invalid!(asset_id => "Attached OpenAPI file must be valid UTF-8 text."),
            }
        }
        "url" => {
            let Some(spec_url) = form
                .spec_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
            else {
                invalid!(spec_url => "OpenAPI spec URL is required.");
            };

            // Viewer SSRF amplification guard: users without edit rights on this page may only inspect
            // URLs that are already persisted inside an openApiBlock on this page.
            if PagePolicy::update(&user, &page).await? != Access::allow()
                && !doc_contains_openapi_url(&page.content_json, &spec_url)
            {
                return Err(laravel::abort_with(
                    403,
                    "Inspecting an unsaved remote OpenAPI URL requires page edit permission.",
                ));
            }

            match docs_openapi::fetch_remote_spec(&spec_url).await {
                Ok(text) => text,
                Err(OpenApiError::SsrfBlocked(msg))
                | Err(OpenApiError::FetchFailed(msg))
                | Err(OpenApiError::InvalidSpec(msg)) => {
                    invalid!(spec_url => msg);
                }
            }
        }
        _ => invalid!(source_type => "Source type must be inline, asset, or url."),
    };

    let parsed = match docs_openapi::parse_openapi_spec(&raw_spec) {
        Ok(spec) => spec,
        Err(OpenApiError::InvalidSpec(msg) | OpenApiError::SsrfBlocked(msg) | OpenApiError::FetchFailed(msg)) => {
            invalid!(spec_text => msg);
        }
    };

    Ok(Json(json!(parsed)))
}

fn doc_contains_openapi_url(node: &Value, target_url: &str) -> bool {
    if node.get("type").and_then(Value::as_str) == Some("openApiBlock")
        && node
            .get("attrs")
            .and_then(|a| a.get("source_type"))
            .and_then(Value::as_str)
            == Some("url")
        && node
            .get("attrs")
            .and_then(|a| a.get("spec_url"))
            .and_then(Value::as_str)
            .is_some_and(|u| u.trim() == target_url)
    {
        return true;
    }
    if let Some(children) = node.get("content").and_then(Value::as_array) {
        for child in children {
            if doc_contains_openapi_url(child, target_url) {
                return true;
            }
        }
    }
    false
}
