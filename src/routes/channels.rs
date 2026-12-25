use laravel::broadcast::Channels;
use laravel::prelude::*;

use crate::models::User;

pub fn routes(channel: &mut Channels) {
    compasify_work::http::channels::channels(channel);
    compasify_docs::http::channels::channels(channel);
    compasify_enterprise::http::channels::channels(channel);
    channel.private("users.{user}", user_private);
}

async fn user_private(Params(target_user_id): Params<u64>, user: Authenticated<User>) -> bool {
    user.id == target_user_id
}
