use laravel::http::NoContent;
use laravel::prelude::*;
use serde_json::json;

use crate::services::dev_mailbox;

pub async fn index() -> Json<serde_json::Value> {
    Json(json!({
        "items": dev_mailbox::list(),
    }))
}

pub async fn clear() -> NoContent {
    dev_mailbox::clear();
    NoContent
}
