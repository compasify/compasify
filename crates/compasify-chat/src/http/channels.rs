//! Broadcast channels owned by this crate and who may listen to them.

use laravel::broadcast::{Channels, Member};
use laravel::prelude::*;
use serde_json::json;

use crate::access::Access;
use crate::models::ChatConversation;
use compasify_core::models::User;

/// Who has a conversation open and who is typing. Messages never travel here: see `ChatChanged`.
pub fn channels(channel: &mut Channels) {
    channel.presence("chat.{chat_conversation}", presence);
}

async fn presence(conversation: ChatConversation, user: Authenticated<User>) -> laravel::Result<Option<Member>> {
    if Access::find(&user, &conversation).await?.is_none() {
        return Ok(None);
    }
    Ok(Some(Member::new(
        user.id.to_string(),
        json!({ "id": user.id, "name": user.name, "avatar_url": user.avatar_url() }),
    )?))
}
