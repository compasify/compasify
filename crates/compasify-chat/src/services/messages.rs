//! Writing messages and turning them into what a browser shows.

use std::collections::{BTreeMap, HashMap, HashSet};

use compasify_core::models::User;
use compasify_richtext::tiptap;
use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::body;
use crate::models::{ChatAttachment, ChatConversation, ChatMessage};

const MAX_CHARS: usize = 10_000;
pub const MAX_FILES: usize = 10;

pub struct Draft {
    pub body: Value,
    pub text: String,
    pub mentioned: Vec<u64>,
}

impl Draft {
    pub fn parse(raw: &Value, has_files: bool) -> laravel::Result<Self> {
        let body = body::clean(raw);
        let text = tiptap::extract_text(&body);
        if text.trim().is_empty() && !has_files {
            invalid!(body => "Write a message first.");
        }
        if text.chars().count() > MAX_CHARS {
            invalid!(body => "This message is too long. Send it in parts or as a file.");
        }
        let mentioned = tiptap::extract_mentions(&body).user_ids;
        Ok(Self { body, text, mentioned })
    }
}

pub struct NewMessage<'a> {
    pub draft: &'a Draft,
    pub client_id: &'a str,
    pub parent_id: Option<u64>,
    pub attachment_ids: &'a [u64],
    /// The mentioned people who can read the conversation.
    pub mentioned: &'a [u64],
}

#[derive(db::FromRow)]
struct Numbers {
    last_seq: i64,
    last_change: i64,
}

async fn sent_before(conversation: u64, author: u64, client_id: &str) -> laravel::Result<Option<ChatMessage>> {
    ChatMessage::first_where(
        ChatMessage::conversation_id.eq(conversation)
            & ChatMessage::author_id.eq(author)
            & ChatMessage::client_id.eq(client_id),
    )
    .await
}

/// Stores the message, or finds it when the same browser already sent it. The flag says it is new.
pub async fn send(
    conversation: &ChatConversation,
    author: &User,
    new: NewMessage<'_>,
) -> laravel::Result<(ChatMessage, bool)> {
    if let Some(message) = sent_before(conversation.id, author.id, new.client_id).await? {
        return Ok((message, false));
    }
    db::transaction(async |_| {
        let (id, author_id) = (conversation.id as i64, author.id as i64);
        let changes = if new.parent_id.is_some() { 2_i64 } else { 1 };
        let now = laravel::now();
        // Locks the conversation until the message is in, so numbers become visible in order.
        let numbers = db::query!(
            "UPDATE chat_conversations
             SET last_seq = last_seq + 1, last_change = last_change + {changes},
                 last_message_at = {now}, updated_at = {now}
             WHERE id = {id} RETURNING last_seq, last_change"
        )
        .select_one_as::<Numbers>()
        .await?
        .or_abort(404)?;
        if let Some(message) = sent_before(conversation.id, author.id, new.client_id).await? {
            return Ok((message, false));
        }

        if let Some(parent_id) = new.parent_id {
            let (parent, change) = (parent_id as i64, numbers.last_change - 1);
            let found = db::query!(
                "UPDATE chat_messages
                 SET reply_count = reply_count + 1, last_reply_at = {now}, change = {change}
                 WHERE id = {parent} AND conversation_id = {id} AND parent_id IS NULL AND deleted_at IS NULL"
            )
            .update()
            .await?;
            if found == 0 {
                return Err(laravel::abort_with(422, "The message you are replying to is gone."));
            }
        }

        let message = create!(ChatMessage {
            conversation_id: conversation.id,
            author_id: Some(author.id),
            parent_id: new.parent_id,
            seq: numbers.last_seq,
            change: numbers.last_change,
            client_id: new.client_id,
            body: new.draft.body.clone(),
            plain_text: &new.draft.text,
        })
        .await?;

        if !new.attachment_ids.is_empty() {
            let files: Vec<i64> = new.attachment_ids.iter().map(|id| *id as i64).collect();
            let message_id = message.id as i64;
            let attached = db::query!(
                "UPDATE chat_attachments SET message_id = {message_id}, updated_at = {now}
                 WHERE id IN ({...files}) AND conversation_id = {id} AND uploader_id = {author_id}
                   AND message_id IS NULL"
            )
            .update()
            .await?;
            if attached as usize != files.len() {
                return Err(laravel::abort_with(
                    422,
                    "One of the files is no longer available. Add it again.",
                ));
            }
        }
        add_mentions(message.id, new.mentioned).await?;

        if new.parent_id.is_none() {
            let seq = numbers.last_seq;
            db::query!(
                "UPDATE chat_members SET last_read_seq = {seq}
                 WHERE conversation_id = {id} AND user_id = {author_id}"
            )
            .update()
            .await?;
        }
        Ok((message, true))
    })
    .await
}

async fn add_mentions(message_id: u64, people: &[u64]) -> laravel::Result<()> {
    let message = message_id as i64;
    for user in people.iter().map(|id| *id as i64) {
        db::query!("INSERT INTO chat_mentions (message_id, user_id) VALUES ({message}, {user}) ON CONFLICT DO NOTHING")
            .statement()
            .await?;
    }
    Ok(())
}

/// The next change number. Keeps the conversation locked for the rest of the transaction.
async fn next_change(conversation_id: u64) -> laravel::Result<i64> {
    let id = conversation_id as i64;
    db::query!("UPDATE chat_conversations SET last_change = last_change + 1 WHERE id = {id} RETURNING last_change")
        .select_as::<i64>()
        .await?
        .into_iter()
        .next()
        .or_abort(404)
}

/// Locks the conversation and reads the message again, so two changes at once do not undo each other.
async fn claim(message: &ChatMessage) -> laravel::Result<(ChatMessage, i64)> {
    let change = next_change(message.conversation_id).await?;
    let message = ChatMessage::find_or_fail(message.id).await?;
    if message.deleted_at.is_some() {
        return Err(laravel::abort(404));
    }
    Ok((message, change))
}

pub async fn edit(message: &ChatMessage, draft: &Draft, mentioned: &[u64]) -> laravel::Result<(ChatMessage, Vec<u64>)> {
    db::transaction(async |_| {
        let (message, change) = claim(message).await?;
        let id = message.id as i64;
        let before: HashSet<i64> = db::query!("SELECT user_id FROM chat_mentions WHERE message_id = {id}")
            .select_as::<i64>()
            .await?
            .into_iter()
            .collect();
        db::query!("DELETE FROM chat_mentions WHERE message_id = {id}")
            .delete()
            .await?;
        add_mentions(message.id, mentioned).await?;
        let (now, body, text) = (laravel::now(), &draft.body, &draft.text);
        db::query!(
            "UPDATE chat_messages SET body = {body}, plain_text = {text}, edited_at = {now}, updated_at = {now},
                    change = {change} WHERE id = {id}"
        )
        .update()
        .await?;
        let added = mentioned
            .iter()
            .copied()
            .filter(|id| !before.contains(&(*id as i64)))
            .collect();
        Ok((ChatMessage::find_or_fail(message.id).await?, added))
    })
    .await
}

/// Leaves the place of the message; what it said and its files are no longer given to anyone.
pub async fn delete(message: &ChatMessage) -> laravel::Result<ChatMessage> {
    db::transaction(async |_| {
        let (message, change) = claim(message).await?;
        let (id, now) = (message.id as i64, laravel::now());
        db::query!(
            "UPDATE chat_messages SET deleted_at = {now}, pinned_at = NULL, pinned_by_id = NULL, change = {change}
             WHERE id = {id}"
        )
        .update()
        .await?;
        if let Some(parent) = message.parent_id.map(|id| id as i64) {
            let change = next_change(message.conversation_id).await?;
            db::query!(
                "UPDATE chat_messages SET reply_count = greatest(reply_count - 1, 0), change = {change}
                 WHERE id = {parent}"
            )
            .update()
            .await?;
        }
        ChatMessage::find_or_fail(message.id).await
    })
    .await
}

pub async fn react(message: &ChatMessage, user: &User, emoji: &str, on: bool) -> laravel::Result<ChatMessage> {
    db::transaction(async |_| {
        let (message, change) = claim(message).await?;
        let (id, user) = (message.id as i64, user.id as i64);
        if on {
            db::query!(
                "INSERT INTO chat_reactions (message_id, user_id, emoji) VALUES ({id}, {user}, {emoji})
                 ON CONFLICT DO NOTHING"
            )
            .statement()
            .await?;
        } else {
            db::query!("DELETE FROM chat_reactions WHERE message_id = {id} AND user_id = {user} AND emoji = {emoji}")
                .delete()
                .await?;
        }
        touch(id, change).await
    })
    .await
}

pub async fn pin(message: &ChatMessage, user: &User, pinned: bool) -> laravel::Result<ChatMessage> {
    db::transaction(async |_| {
        let (message, change) = claim(message).await?;
        let id = message.id as i64;
        let at = pinned.then(laravel::now);
        let by = pinned.then_some(user.id as i64);
        db::query!("UPDATE chat_messages SET pinned_at = {at}, pinned_by_id = {by} WHERE id = {id}")
            .update()
            .await?;
        touch(id, change).await
    })
    .await
}

pub async fn link_issue(message: &ChatMessage, user: &User, issue_id: u64) -> laravel::Result<ChatMessage> {
    db::transaction(async |_| {
        let (message, change) = claim(message).await?;
        let (id, user, issue) = (message.id as i64, user.id as i64, issue_id as i64);
        db::query!(
            "INSERT INTO chat_message_issues (message_id, issue_id, created_by_id) VALUES ({id}, {issue}, {user})
             ON CONFLICT DO NOTHING"
        )
        .statement()
        .await?;
        touch(id, change).await
    })
    .await
}

async fn touch(id: i64, change: i64) -> laravel::Result<ChatMessage> {
    db::query!("UPDATE chat_messages SET change = {change} WHERE id = {id}")
        .update()
        .await?;
    ChatMessage::find_or_fail(id as u64).await
}

/// Everyone who wrote in the thread, its first message included.
pub async fn thread_people(parent_id: u64) -> laravel::Result<Vec<u64>> {
    let parent = parent_id as i64;
    let ids = db::query!(
        "SELECT DISTINCT author_id FROM chat_messages
         WHERE (id = {parent} OR parent_id = {parent}) AND deleted_at IS NULL AND author_id IS NOT NULL"
    )
    .select_as::<i64>()
    .await?;
    Ok(ids.into_iter().map(|id| id as u64).collect())
}

pub fn person(user: &User) -> Value {
    json!({ "id": user.id, "name": user.name, "avatar_url": user.avatar_url(), "job_title": user.job_title })
}

pub async fn people(ids: impl IntoIterator<Item = u64>) -> laravel::Result<HashMap<u64, User>> {
    let ids: HashSet<u64> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let users = User::query()
        .filter(User::id.is_in(ids.into_iter().collect::<Vec<_>>()))
        .get()
        .await?;
    Ok(users.into_iter().map(|user| (user.id, user)).collect())
}

#[derive(db::FromRow)]
struct ReactionRow {
    message_id: i64,
    user_id: i64,
    emoji: String,
}

#[derive(db::FromRow)]
struct IssueRow {
    message_id: i64,
    issue_id: i64,
}

pub fn attachment(file: &ChatAttachment) -> Value {
    json!({
        "id": file.id,
        "filename": file.filename,
        "mime_type": file.mime_type,
        "size_bytes": file.size_bytes,
        "url": format!("/chat/attachments/{}", file.id),
    })
}

/// Messages as browsers receive them, in the order given.
pub async fn present(messages: &[ChatMessage]) -> laravel::Result<Vec<Value>> {
    let shown: Vec<i64> = messages
        .iter()
        .filter(|message| message.deleted_at.is_none())
        .map(|message| message.id as i64)
        .collect();
    let authors = people(messages.iter().filter_map(|message| message.author_id)).await?;
    let mut files: HashMap<u64, Vec<Value>> = HashMap::new();
    let mut reactions: HashMap<i64, BTreeMap<String, Vec<i64>>> = HashMap::new();
    let mut issues: HashMap<i64, Vec<i64>> = HashMap::new();
    if !shown.is_empty() {
        let ids: Vec<u64> = shown.iter().map(|id| *id as u64).collect();
        for file in ChatAttachment::query()
            .filter(ChatAttachment::message_id.is_in(ids))
            .order_by(ChatAttachment::id)
            .get()
            .await?
        {
            files
                .entry(file.message_id.unwrap_or_default())
                .or_default()
                .push(attachment(&file));
        }
        for row in db::query!(
            "SELECT message_id, user_id, emoji FROM chat_reactions WHERE message_id IN ({...shown}) ORDER BY created_at"
        )
        .select_as::<ReactionRow>()
        .await?
        {
            reactions
                .entry(row.message_id)
                .or_default()
                .entry(row.emoji)
                .or_default()
                .push(row.user_id);
        }
        for row in db::query!(
            "SELECT message_id, issue_id FROM chat_message_issues WHERE message_id IN ({...shown}) ORDER BY issue_id"
        )
        .select_as::<IssueRow>()
        .await?
        {
            issues.entry(row.message_id).or_default().push(row.issue_id);
        }
    }

    Ok(messages
        .iter()
        .map(|message| {
            let id = message.id as i64;
            let deleted = message.deleted_at.is_some();
            let reactions: Vec<Value> = reactions
                .remove(&id)
                .unwrap_or_default()
                .into_iter()
                .map(|(emoji, user_ids)| json!({ "emoji": emoji, "user_ids": user_ids }))
                .collect();
            json!({
                "id": message.id,
                "conversation_id": message.conversation_id,
                "parent_id": message.parent_id,
                "seq": message.seq,
                "change": message.change,
                "client_id": message.client_id,
                "author": message.author_id.and_then(|id| authors.get(&id)).map(person),
                "body": if deleted { Value::Null } else { message.body.clone() },
                "attachments": files.remove(&message.id).unwrap_or_default(),
                "reactions": reactions,
                "issue_ids": issues.remove(&id).unwrap_or_default(),
                "reply_count": message.reply_count,
                "last_reply_at": message.last_reply_at,
                "edited": message.edited_at.is_some(),
                "deleted": deleted,
                "pinned": message.pinned_at.is_some(),
                "created_at": message.created_at,
            })
        })
        .collect())
}
