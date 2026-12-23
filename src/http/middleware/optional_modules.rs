use laravel::http::{Next, Request, Response, middleware};

use crate::config::modules::{ModulesConfig, optional_module};

/// Answers "not found" for modules this installation has not turned on, as if they were not there.
#[middleware]
pub async fn hide_disabled_modules(request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(module) = optional_module(request.path())
        && !laravel::config().section::<ModulesConfig>().is_enabled(module)
    {
        return Err(laravel::abort(404));
    }
    Ok(next.run(request).await)
}
