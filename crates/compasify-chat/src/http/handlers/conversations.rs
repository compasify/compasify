use std::collections::HashSet;

use compasify_core::models::User;
use laravel::db;
use laravel::http::{Created, Response};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use super::organization;
use crate::access::{Access, active_people, audience};
use crate::events::ChatChange;
use crate::models::{ChatConversation, ChatMember, ChatRole, ConversationKind};
use crate::services::delivery::{about_conversation, announce};
use crate::services::{conversations, messages};

/// People in one direct conversation, the author included.
const MAX_GROUP: usize = 9;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreChannelInput {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(max_length(250))]
    pub topic: Option<String>,
    #[serde(default)]
    pub is_private: bool,
    #[serde(default)]
    pub user_ids: Vec<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreDirectInput {
    pub user_ids: Vec<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateConversationInput {
    #[validate(max_length(80))]
    pub name: Option<String>,
    #[validate(max_length(250))]
    pub topic: Option<String>,
    pub archived: Option<bool>,
}

fn page(conversation_id: Option<u64>) -> Response {
    inertia::render("Chat/Index", props! { "conversationId" => conversation_id }).into_response()
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    organization(&mut user).await?;
    Ok(page(None))
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
) -> laravel::Result<Response> {
    Access::of(&user, &conversation).await?;
    Ok(page(Some(conversation.id)))
}

pub async fn list(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = organization(&mut user).await?;
    Ok(Json(
        json!({ "conversations": conversations::joined(&user, org.id).await? }),
    ))
}

pub async fn details(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
) -> laravel::Result<Json<Value>> {
    let access = Access::of(&user, &conversation).await?;
    let audience = audience(&conversation).await?;
    let owners: HashSet<u64> = ChatMember::query()
        .filter(ChatMember::conversation_id.eq(conversation.id) & ChatMember::role.eq(ChatRole::Owner))
        .pluck(ChatMember::user_id)
        .await?
        .into_iter()
        .collect();
    // A direct conversation keeps the people who left, or it would look like one with fewer people.
    let shown: HashSet<u64> = if conversation.kind.is_channel() {
        audience.clone()
    } else {
        ChatMember::query()
            .filter(ChatMember::conversation_id.eq(conversation.id))
            .pluck(ChatMember::user_id)
            .await?
            .into_iter()
            .collect()
    };
    let mut members: Vec<User> = messages::people(shown).await?.into_values().collect();
    members.sort_by_key(|member| member.name.to_lowercase());
    let members: Vec<Value> = members
        .iter()
        .map(|member| {
            let mut person = messages::person(member);
            person["is_owner"] = json!(owners.contains(&member.id));
            person["is_active"] = json!(audience.contains(&member.id));
            person
        })
        .collect();
    Ok(Json(json!({
        "id": conversation.id,
        "kind": conversation.kind,
        "name": conversation.name,
        "topic": conversation.topic,
        "project_id": conversation.project_id,
        "archived": conversation.archived_at.is_some(),
        "members": members,
        "is_member": access.member.is_some(),
        "last_read_seq": access.member.as_ref().map(|member| member.last_read_seq),
        "notify": access.member.as_ref().map(|member| member.notify),
        "is_starred": access.member.as_ref().is_some_and(|member| member.is_starred),
        "can_post": access.can_post,
        "can_manage": access.can_manage,
    })))
}

/// Channels to browse, with whether the person is in them already.
pub async fn channels(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    let org = organization(&mut user).await?;
    let mine: HashSet<u64> = ChatMember::query()
        .filter(ChatMember::user_id.eq(user.id))
        .pluck(ChatMember::conversation_id)
        .await?
        .into_iter()
        .collect();
    let channels: Vec<Value> = conversations::open_channels(&user, org.id)
        .await?
        .iter()
        .map(|channel| {
            json!({
                "id": channel.id,
                "kind": channel.kind,
                "name": channel.name,
                "topic": channel.topic,
                "archived": channel.archived_at.is_some(),
                "is_member": mine.contains(&channel.id),
            })
        })
        .collect();
    Ok(Json(json!({ "channels": channels })))
}

async fn refuse_taken_name(organization_id: u64, name: &str, except: Option<u64>) -> laravel::Result<()> {
    let organization = organization_id as i64;
    let except = except.map_or(0, |id| id as i64);
    let taken = db::query!(
        "SELECT count(*) FROM chat_conversations
         WHERE organization_id = {organization} AND kind = 'public' AND lower(name) = lower({name}::text)
           AND id <> {except}"
    )
    .scalar::<i64>()
    .await?
    .unwrap_or(0);
    if taken > 0 {
        invalid!(name => "A public channel already has this name.");
    }
    Ok(())
}

pub async fn store_channel(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreChannelInput>,
) -> laravel::Result<Created<Value>> {
    let org = organization(&mut user).await?;
    let name = input.name.trim().trim_start_matches('#').trim().to_owned();
    if name.is_empty() {
        invalid!(name => "Give the channel a name.");
    }
    if !input.is_private {
        refuse_taken_name(org.id, &name, None).await?;
    }
    let active: HashSet<u64> = active_people(org.id).await?.into_iter().collect();
    let kind = if input.is_private {
        ConversationKind::Private
    } else {
        ConversationKind::Public
    };
    let topic = input.topic.unwrap_or_default().trim().to_owned();
    let channel = db::transaction(async |_| {
        let channel = create!(ChatConversation {
            organization_id: org.id,
            kind,
            name: &name,
            topic: &topic,
            created_by_id: Some(user.id),
        })
        .await?;
        conversations::add(&channel, user.id, ChatRole::Owner).await?;
        for id in input.user_ids.iter().filter(|id| active.contains(id)) {
            conversations::add(&channel, *id, ChatRole::Member).await?;
        }
        Ok(channel)
    })
    .await?;
    let audience = audience(&channel).await?;
    announce(about_conversation(ChatChange::Conversation, &channel), audience).await;
    Ok(Created(json!({ "id": channel.id })))
}

pub async fn store_direct(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<StoreDirectInput>,
) -> laravel::Result<Json<Value>> {
    let org = organization(&mut user).await?;
    let others: HashSet<u64> = input.user_ids.iter().copied().filter(|id| *id != user.id).collect();
    if others.len() >= MAX_GROUP {
        invalid!(user_ids => "A direct conversation has at most 9 people. Make a private channel instead.");
    }
    let active: HashSet<u64> = active_people(org.id).await?.into_iter().collect();
    if input.user_ids.is_empty() || !others.is_subset(&active) {
        invalid!(user_ids => "Choose people who are in this organization.");
    }
    let others: Vec<u64> = others.into_iter().collect();
    let conversation = conversations::between(&user, org.id, &others).await?;
    Ok(Json(json!({ "id": conversation.id })))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut conversation: ChatConversation,
    Valid(input): Valid<UpdateConversationInput>,
) -> laravel::Result<Json<Value>> {
    Access::managing(&user, &conversation).await?;
    let name = match input
        .name
        .as_deref()
        .map(|name| name.trim().trim_start_matches('#').trim())
    {
        Some("") => invalid!(name => "Give the channel a name."),
        Some(name) => name.to_owned(),
        None => conversation.name.clone(),
    };
    if conversation.kind == ConversationKind::Public {
        refuse_taken_name(conversation.organization_id, &name, Some(conversation.id)).await?;
    }
    let topic = input
        .topic
        .map_or_else(|| conversation.topic.clone(), |topic| topic.trim().to_owned());
    let archived_at = match input.archived {
        Some(true) => conversation.archived_at.or_else(|| Some(laravel::now().into())),
        Some(false) => None,
        None => conversation.archived_at,
    };
    update!(conversation {
        name,
        topic,
        archived_at
    })
    .await?;
    let audience = audience(&conversation).await?;
    announce(about_conversation(ChatChange::Conversation, &conversation), audience).await;
    Ok(Json(json!({ "id": conversation.id })))
}
