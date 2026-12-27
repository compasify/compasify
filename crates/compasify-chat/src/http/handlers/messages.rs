use std::collections::HashSet;

use compasify_core::models::User;
use laravel::db;
use laravel::http::{Created, NoContent, Response};
use laravel::prelude::*;
use laravel::task;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::access::{Access, audience, readers};
use crate::events::ChatChange;
use crate::host::{self, References};
use crate::models::{ChatConversation, ChatMessage};
use crate::services::delivery::{about_conversation, about_message, announce, notify};
use crate::services::messages::{self, Draft, MAX_FILES, NewMessage, present};

const PAGE: u64 = 50;
/// Further behind than this, a browser loads the newest messages again instead of catching up.
const MAX_CHANGES: u64 = 200;
const MAX_EMOJI_BYTES: usize = 32;

#[laravel::query]
pub struct TimelineQuery {
    /// Messages older than this number.
    pub before: Option<i64>,
    /// Messages newer than this number, following a page that did not reach the end.
    pub after: Option<i64>,
    /// The page that holds this message.
    pub around: Option<u64>,
}

#[laravel::query]
pub struct ChangesQuery {
    pub after: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreMessageInput {
    /// The `_json` ending keeps the spaces in it from being trimmed.
    pub body_json: Value,
    #[validate(required, max_length(64))]
    pub client_id: String,
    pub parent_id: Option<u64>,
    #[serde(default)]
    pub attachment_ids: Vec<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateMessageInput {
    pub body_json: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReactionInput {
    #[validate(required)]
    pub emoji: String,
    pub on: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PinInput {
    pub pinned: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct LinkIssueInput {
    pub issue_id: u64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReadInput {
    pub seq: Option<i64>,
    /// The thread that was opened, whose notifications are then read.
    pub thread_id: Option<u64>,
}

/// Finishes even when the browser goes away halfway, which would otherwise leave a saved change that
/// nobody is told about.
async fn finish<T: Send + 'static>(
    work: impl Future<Output = laravel::Result<T>> + Send + 'static,
) -> laravel::Result<T> {
    task::spawn(work).await?
}

async fn conversation_of(message: &ChatMessage) -> laravel::Result<ChatConversation> {
    ChatConversation::find_or_fail(message.conversation_id).await
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
    Query(query): Query<TimelineQuery>,
) -> laravel::Result<Json<Value>> {
    // Read together with the access check, before the messages: a change in between is asked for again
    // instead of missed.
    let access = Access::of(&user, &conversation).await?;
    let timeline = || {
        ChatMessage::query().filter(ChatMessage::conversation_id.eq(conversation.id) & ChatMessage::parent_id.is_null())
    };

    let mut has_newer = false;
    let mut found = if let Some(around) = query.around {
        let target = ChatMessage::find_or_fail(around).await?;
        if target.conversation_id != conversation.id {
            return Err(laravel::abort(404));
        }
        let middle = match target.parent_id {
            Some(parent) => ChatMessage::find_or_fail(parent).await?.seq,
            None => target.seq,
        };
        let mut newer = timeline()
            .filter(ChatMessage::seq.gt(middle))
            .order_by(ChatMessage::seq.asc())
            .limit(PAGE / 2 + 1)
            .get()
            .await?;
        has_newer = newer.len() as u64 > PAGE / 2;
        newer.truncate(PAGE as usize / 2);
        newer.reverse();
        newer.extend(
            timeline()
                .filter(ChatMessage::seq.le(middle))
                .order_by(ChatMessage::seq.desc())
                .limit(PAGE + 1)
                .get()
                .await?,
        );
        newer
    } else if let Some(after) = query.after {
        let mut newer = timeline()
            .filter(ChatMessage::seq.gt(after))
            .order_by(ChatMessage::seq.asc())
            .limit(PAGE + 1)
            .get()
            .await?;
        has_newer = newer.len() as u64 > PAGE;
        newer.truncate(PAGE as usize);
        newer.reverse();
        newer
    } else {
        timeline()
            .filter(ChatMessage::seq.lt(query.before.unwrap_or(i64::MAX)))
            .order_by(ChatMessage::seq.desc())
            .limit(PAGE + 1)
            .get()
            .await?
    };
    let size = PAGE as usize
        + if query.around.is_some() {
            found.len().saturating_sub(PAGE as usize + 1)
        } else {
            0
        };
    let has_older = found.len() > size;
    found.truncate(size);
    found.reverse();
    Ok(Json(json!({
        "messages": present(&found).await?,
        "has_older": has_older,
        "has_newer": has_newer,
        "change": conversation.last_change,
        "last_seq": conversation.last_seq,
        "last_read_seq": access.member.map(|member| member.last_read_seq),
    })))
}

/// Everything that changed after a number the browser already has. Used after each signal and after
/// a lost connection.
pub async fn changes(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
    Query(query): Query<ChangesQuery>,
) -> laravel::Result<Json<Value>> {
    Access::of(&user, &conversation).await?;
    let found = ChatMessage::query()
        .filter(ChatMessage::conversation_id.eq(conversation.id) & ChatMessage::change.gt(query.after))
        .order_by(ChatMessage::change.asc())
        .limit(MAX_CHANGES + 1)
        .get()
        .await?;
    if found.len() as u64 > MAX_CHANGES {
        return Ok(Json(json!({ "messages": [], "change": query.after, "reset": true })));
    }
    let change = found.last().map_or(query.after, |message| message.change);
    Ok(Json(
        json!({ "messages": present(&found).await?, "change": change, "reset": false }),
    ))
}

pub async fn replies(Authenticated(user): Authenticated<User>, message: ChatMessage) -> laravel::Result<Json<Value>> {
    let conversation = conversation_of(&message).await?;
    Access::of(&user, &conversation).await?;
    if message.parent_id.is_some() {
        return Err(laravel::abort(404));
    }
    let replies = ChatMessage::query()
        .filter(ChatMessage::parent_id.eq(message.id))
        .order_by(ChatMessage::seq.asc())
        .get()
        .await?;
    let parent = present(std::slice::from_ref(&message)).await?.pop();
    Ok(Json(json!({ "parent": parent,
        "replies": present(&replies).await?,
        "change": conversation.last_change,
    })))
}

pub async fn pins(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
) -> laravel::Result<Json<Value>> {
    Access::of(&user, &conversation).await?;
    let found = ChatMessage::query()
        .filter(ChatMessage::conversation_id.eq(conversation.id) & ChatMessage::pinned_at.is_not_null())
        .order_by(ChatMessage::pinned_at.desc())
        .limit(100)
        .get()
        .await?;
    Ok(Json(json!({ "messages": present(&found).await? })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
    Valid(input): Valid<StoreMessageInput>,
) -> laravel::Result<Response> {
    finish(async move {
        Access::posting(&user, &conversation).await?;
        let files: HashSet<u64> = input.attachment_ids.iter().copied().collect();
        let files: Vec<u64> = files.into_iter().collect();
        if files.len() > MAX_FILES {
            invalid!(attachment_ids => "A message can have at most 10 files.");
        }
        let draft = Draft::parse(&input.body_json, !files.is_empty())?;
        let mentioned = readable_mentions(&conversation, &draft).await?;
        let (message, is_new) = messages::send(
            &conversation,
            &user,
            NewMessage {
                draft: &draft,
                client_id: &input.client_id,
                parent_id: input.parent_id,
                attachment_ids: &files,
                mentioned: &mentioned,
            },
        )
        .await?;
        // Told again when the message was sent before: the first time may not have come this far.
        let audience = audience(&conversation).await?;
        let thread_people: Vec<u64> = match message.parent_id {
            Some(parent) => {
                let people = messages::thread_people(parent).await?;
                people.into_iter().filter(|id| audience.contains(id)).collect()
            }
            None => Vec::new(),
        };
        announce(about_message(ChatChange::Sent, &message, &mentioned), audience).await;
        notify(&conversation, &message, &user, &mentioned, &thread_people).await;
        let shown = json!({ "message": present(std::slice::from_ref(&message)).await?.pop() });
        Ok(if is_new {
            Created(shown).into_response()
        } else {
            Json(shown).into_response()
        })
    })
    .await
}

/// Mentioning someone who cannot read the conversation does not tell them it exists.
async fn readable_mentions(conversation: &ChatConversation, draft: &Draft) -> laravel::Result<Vec<u64>> {
    if draft.mentioned.is_empty() {
        return Ok(Vec::new());
    }
    let readers = readers(conversation).await?;
    Ok(draft
        .mentioned
        .iter()
        .copied()
        .filter(|id| readers.contains(id))
        .collect())
}

/// Tells everyone about a changed message and gives it back to the browser that changed it.
async fn changed(conversation: &ChatConversation, message: &ChatMessage) -> laravel::Result<Json<Value>> {
    let audience = audience(conversation).await?;
    announce(about_message(ChatChange::Message, message, &[]), audience).await;
    Ok(Json(
        json!({ "message": present(std::slice::from_ref(message)).await?.pop() }),
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    message: ChatMessage,
    Valid(input): Valid<UpdateMessageInput>,
) -> laravel::Result<Json<Value>> {
    finish(async move {
        let conversation = conversation_of(&message).await?;
        Access::posting(&user, &conversation).await?;
        if message.author_id != Some(user.id) {
            return Err(laravel::abort_with(403, "Only its author can edit a message."));
        }
        let id = message.id as i64;
        let files = db::query!("SELECT count(*) FROM chat_attachments WHERE message_id = {id}")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        let draft = Draft::parse(&input.body_json, files > 0)?;
        let mentioned = readable_mentions(&conversation, &draft).await?;
        let (message, added) = messages::edit(&message, &draft, &mentioned).await?;
        let answer = changed(&conversation, &message).await?;
        notify(&conversation, &message, &user, &added, &[]).await;
        Ok(answer)
    })
    .await
}

pub async fn destroy(Authenticated(user): Authenticated<User>, message: ChatMessage) -> laravel::Result<Json<Value>> {
    finish(async move {
        let conversation = conversation_of(&message).await?;
        let access = Access::of(&user, &conversation).await?;
        let is_author = message.author_id == Some(user.id) && access.member.is_some();
        if !is_author && !access.can_manage {
            return Err(laravel::abort_with(
                403,
                "Only its author or a channel owner can delete a message.",
            ));
        }
        let message = messages::delete(&message).await?;
        changed(&conversation, &message).await
    })
    .await
}

pub async fn react(
    Authenticated(user): Authenticated<User>,
    message: ChatMessage,
    Valid(input): Valid<ReactionInput>,
) -> laravel::Result<Json<Value>> {
    finish(async move {
        let conversation = conversation_of(&message).await?;
        Access::posting(&user, &conversation).await?;
        let emoji = input.emoji.trim();
        // Emoji only, so a reaction cannot be used to write.
        if emoji.is_ascii()
            || emoji.len() > MAX_EMOJI_BYTES
            || emoji.chars().any(|c| c.is_alphabetic() || c.is_whitespace())
        {
            invalid!(emoji => "Choose an emoji.");
        }
        let message = messages::react(&message, &user, emoji, input.on).await?;
        changed(&conversation, &message).await
    })
    .await
}

pub async fn pin(
    Authenticated(user): Authenticated<User>,
    message: ChatMessage,
    Valid(input): Valid<PinInput>,
) -> laravel::Result<Json<Value>> {
    finish(async move {
        let conversation = conversation_of(&message).await?;
        Access::posting(&user, &conversation).await?;
        let message = messages::pin(&message, &user, input.pinned).await?;
        changed(&conversation, &message).await
    })
    .await
}

/// Remembers the issue made from a message. Others see its card only if they may see the issue.
pub async fn link_issue(
    Authenticated(user): Authenticated<User>,
    message: ChatMessage,
    Valid(input): Valid<LinkIssueInput>,
) -> laravel::Result<Json<Value>> {
    finish(async move {
        let conversation = conversation_of(&message).await?;
        Access::posting(&user, &conversation).await?;
        let wanted = References {
            issue_ids: vec![input.issue_id],
            ..References::default()
        };
        let visible = host::current()
            .previews(&user, conversation.organization_id, &wanted)
            .await?;
        if visible.issues.is_empty() {
            return Err(laravel::abort(404));
        }
        let message = messages::link_issue(&message, &user, input.issue_id).await?;
        changed(&conversation, &message).await
    })
    .await
}

pub async fn read(
    Authenticated(user): Authenticated<User>,
    conversation: ChatConversation,
    Valid(input): Valid<ReadInput>,
) -> laravel::Result<NoContent> {
    let member = Access::of(&user, &conversation).await?.member;
    let (id, me, now) = (conversation.id as i64, user.id as i64, laravel::now());
    let address = match input.thread_id {
        Some(thread) => format!("/chat/{id}?thread={thread}&%"),
        None => format!("/chat/{id}?message=%"),
    };
    db::query!(
        "UPDATE notifications SET read_at = {now} WHERE user_id = {me} AND read_at IS NULL AND url LIKE {address}"
    )
    .update()
    .await?;
    if let (Some(member), Some(seq)) = (member, input.seq) {
        let seq = seq.min(conversation.last_seq);
        if seq > member.last_read_seq {
            db::query!(
                "UPDATE chat_members SET last_read_seq = greatest(last_read_seq, {seq})
                 WHERE conversation_id = {id} AND user_id = {me}"
            )
            .update()
            .await?;
            let mut signal = about_conversation(ChatChange::Read, &conversation);
            signal.seq = seq;
            announce(signal, [user.id]).await;
        }
    }
    Ok(NoContent)
}
