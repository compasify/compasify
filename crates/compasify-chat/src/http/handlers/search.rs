use compasify_core::models::User;
use laravel::prelude::*;
use serde_json::{Map, Value, json};

use super::organization;
use crate::models::{ChatConversation, ConversationKind};
use crate::services::messages::present;
use crate::services::search;

#[laravel::query]
pub struct SearchQuery {
    #[default]
    pub q: String,
    pub conversation_id: Option<u64>,
}

pub async fn index(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<SearchQuery>,
) -> laravel::Result<Json<Value>> {
    let org = organization(&mut user).await?;
    let found = search::messages(&user, org.id, &query.q, query.conversation_id).await?;
    // Names of the channels, which the person may not have joined.
    let mut channels = Map::new();
    if !found.is_empty() {
        let ids: Vec<u64> = found.iter().map(|message| message.conversation_id).collect();
        for channel in ChatConversation::query()
            .filter(
                ChatConversation::id.is_in(ids)
                    & ChatConversation::kind.is_in([ConversationKind::Public, ConversationKind::Project]),
            )
            .get()
            .await?
        {
            channels.insert(channel.id.to_string(), json!(channel.name));
        }
    }
    Ok(Json(
        json!({ "messages": present(&found).await?, "channels": channels }),
    ))
}
