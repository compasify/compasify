use std::collections::HashSet;

use compasify_core::models::User;
use laravel::db;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use super::organization;
use crate::access::{Access, active_people, audience, readers};
use crate::events::ChatChange;
use crate::models::{ChatConversation, ChatMember, ChatRole, ConversationKind, NotifyLevel};
use crate::services::delivery::{about_conversation, announce};
use crate::services::{conversations, messages};

const MAX_FOUND: i64 = 20;

#[laravel::query]
pub struct PeopleQuery {
    #[default]
    pub q: String,
    /// Only people who can read this conversation, for mentions.
    pub conversation_id: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct AddMembersInput {
    pub user_ids: Vec<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct MembershipInput {
    pub notify: Option<NotifyLevel>,
    pub is_starred: Option<bool>,
}

pub async fn search(
    Authenticated(mut user): Authenticated<User>,
    Query(query): Query<PeopleQuery>,
) -> laravel::Result<Json<Value>> {
    let org = organization(&mut user).await?;
    let allowed: Vec<i64> = match query.conversation_id {
        Some(id) => {
            let conversation = ChatConversation::find_or_fail(id).await?;
            Access::of(&user, &conversation).await?;
            readers(&conversation).await?.into_iter().map(|id| id as i64).collect()
        }
        None => active_people(org.id).await?.into_iter().map(|id| id as i64).collect(),
    };
    if allowed.is_empty() {
        return Ok(Json(json!({ "people": [] })));
    }
    let term = query
        .q
        .trim()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    let term = format!("%{term}%");
    let ids = db::query!(
        "SELECT id FROM users
         WHERE id IN ({...allowed})
           AND (compasify_search_fold(name) LIKE compasify_search_fold({term}::text)
                OR lower(email) LIKE lower({term}::text))
         ORDER BY name, id LIMIT {MAX_FOUND}"
    )
    .select_as::<i64>()
    .await?;
    let users = messages::people(ids.iter().map(|id| *id as u64)).await?;
    let people: Vec<Value> = ids
        .iter()
        .filter_map(|id| users.get(&(*id as u64)))
        .map(messages::person)
        .collect();
    Ok(Json(json!({ "people": people })))
}

pub async fn join(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
) -> laravel::Result<NoContent> {
    Access::of(&user, &conversation).await?;
    if conversation.archived_at.is_some() {
        return Err(laravel::abort_with(422, "This channel is archived."));
    }
    if conversations::add(&conversation, user.id, ChatRole::Member).await? {
        announce(about_conversation(ChatChange::Conversation, &conversation), [user.id]).await;
    }
    Ok(NoContent)
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
    Valid(input): Valid<AddMembersInput>,
) -> laravel::Result<NoContent> {
    Access::posting(&user, &conversation).await?;
    if !conversation.kind.is_channel() {
        return Err(laravel::abort_with(
            422,
            "People cannot be added to a direct conversation. Start a new one with them.",
        ));
    }
    let allowed = match conversation.kind {
        ConversationKind::Private => active_people(conversation.organization_id).await?.into_iter().collect(),
        _ => readers(&conversation).await?,
    };
    let wanted: HashSet<u64> = input.user_ids.into_iter().collect();
    if wanted.is_empty() || !wanted.is_subset(&allowed) {
        invalid!(user_ids => "Some of these people cannot open this channel.");
    }
    for id in wanted {
        conversations::add(&conversation, id, ChatRole::Member).await?;
    }
    let audience = audience(&conversation).await?;
    announce(about_conversation(ChatChange::Conversation, &conversation), audience).await;
    Ok(NoContent)
}

/// Leaving, or removing someone else as an owner.
pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
    target: User,
) -> laravel::Result<NoContent> {
    if !conversation.kind.is_channel() {
        Access::of(&user, &conversation).await?;
        return Err(laravel::abort_with(422, "A direct conversation cannot be left."));
    }
    if target.id == user.id {
        Access::of(&user, &conversation).await?;
    } else {
        Access::managing(&user, &conversation).await?;
    }
    // Counted before the removal, so a member who is removed hears about it, and nobody else.
    let told = audience(&conversation).await?;
    ChatMember::query()
        .filter(ChatMember::conversation_id.eq(conversation.id) & ChatMember::user_id.eq(target.id))
        .delete()
        .await?;
    announce(about_conversation(ChatChange::Conversation, &conversation), told).await;
    Ok(NoContent)
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
    Valid(input): Valid<MembershipInput>,
) -> laravel::Result<NoContent> {
    let mut member = Access::of(&user, &conversation).await?.member.or_abort(404)?;
    let notify = input.notify.unwrap_or(member.notify);
    let is_starred = input.is_starred.unwrap_or(member.is_starred);
    update!(member { notify, is_starred }).await?;
    announce(about_conversation(ChatChange::Conversation, &conversation), [user.id]).await;
    Ok(NoContent)
}
