use laravel::prelude::*;
use serde_json::json;

use crate::actions::organizations::bootstrap::ensure_user_has_organization;
use crate::models::User;
use crate::services::jql_executor::JqlExecutor;

#[laravel::query]
pub struct AutocompleteQuery {
    #[default]
    pub q: String,
    pub cursor: Option<usize>,
    #[default = false]
    pub include_schema: bool,
    #[default = false]
    pub validate: bool,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<AutocompleteQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    let org = ensure_user_has_organization(&mut user).await?;
    let schema = JqlExecutor::build_autocomplete_schema(&user, org.id).await?;
    let cursor = query.cursor.unwrap_or(query.q.len()).min(query.q.len());
    let suggestions = jql::suggest(&query.q, cursor, &schema);

    let validation = if query.validate && !query.q.trim().is_empty() {
        match JqlExecutor::validate_jql(&user, org.id, &query.q).await {
            Ok(()) => Some(json!({ "valid": true, "error": null })),
            Err(crate::services::jql_executor::JqlExecError::Jql(err)) => {
                Some(json!({ "valid": false, "error": err.to_string() }))
            }
            Err(crate::services::jql_executor::JqlExecError::Framework(e)) => return Err(e),
        }
    } else {
        None
    };

    let mut payload = json!({
        "suggestions": suggestions,
        "validation": validation,
    });
    if query.include_schema
        && let Some(obj) = payload.as_object_mut()
    {
        obj.insert("schema".to_owned(), serde_json::to_value(schema)?);
    }

    Ok(Json(payload))
}
