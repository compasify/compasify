use laravel::broadcast::{Channels, Member};
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::whiteboards::can_view_room;
use crate::models::{User, WhiteboardRoom};

pub fn routes(channel: &mut Channels) {
    compasify_work::http::channels::channels(channel);
    compasify_docs::http::channels::channels(channel);
    compasify_integrations::http::channels::channels(channel);
    compasify_chat::http::channels::channels(channel);
    channel.private("users.{user}", user_private);
    channel.presence("whiteboard-rooms.{whiteboard_room}", room_presence);
    channel.private("whiteboard-rooms.{whiteboard_room}", room_private);
}

async fn room_presence(room: WhiteboardRoom, user: Authenticated<User>) -> laravel::Result<Option<Member>> {
    if !can_view_room(&user, &room).await? {
        return Ok(None);
    }
    Ok(Some(Member::new(
        user.id.to_string(),
        json!({ "id": user.id, "name": user.name, "avatar_url": user.avatar_url() }),
    )?))
}

async fn room_private(room: WhiteboardRoom, user: Authenticated<User>) -> laravel::Result<bool> {
    can_view_room(&user, &room).await
}

async fn user_private(Params(target_user_id): Params<u64>, user: Authenticated<User>) -> bool {
    user.id == target_user_id
}
