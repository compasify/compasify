//! Lists of conversations and opening new ones.

use std::collections::{HashMap, HashSet};

use compasify_core::models::{Project, User};
use compasify_core::services::permissions::PermissionService;
use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

use crate::models::{ChatAttachment, ChatConversation, ChatMember, ChatRole, ConversationKind};
use crate::services::messages::{people, person};

/// Counting stops here; the menu shows "99+".
const MAX_UNREAD: i64 = 100;

#[derive(db::FromRow)]
struct ListRow {
    id: i64,
    kind: String,
    name: String,
    topic: String,
    project_id: Option<i64>,
    last_seq: i64,
    last_message_at: Option<Timestamp>,
    last_read_seq: i64,
    notify: String,
    is_starred: bool,
    unread: i64,
    mentions: i64,
}

#[derive(db::FromRow)]
struct PersonRow {
    conversation_id: i64,
    user_id: i64,
}

/// The conversations this person is in, most recent first, with what they have not read.
pub async fn joined(user: &User, organization_id: u64) -> laravel::Result<Vec<Value>> {
    let (me, organization, limit) = (user.id as i64, organization_id as i64, MAX_UNREAD);
    let rows = db::query!(
        "SELECT c.id, c.kind, c.name, c.topic, c.project_id, c.last_seq, c.last_message_at,
                m.last_read_seq, m.notify, m.is_starred,
                (SELECT count(*) FROM (
                    SELECT 1 FROM chat_messages x
                    WHERE x.conversation_id = c.id AND x.seq > m.last_read_seq AND x.parent_id IS NULL
                      AND x.deleted_at IS NULL AND x.author_id IS DISTINCT FROM {me}
                    LIMIT {limit}) unread) AS unread,
                (SELECT count(*) FROM chat_mentions n JOIN chat_messages x ON x.id = n.message_id
                 WHERE n.user_id = {me} AND x.conversation_id = c.id AND x.seq > m.last_read_seq
                   AND x.parent_id IS NULL AND x.deleted_at IS NULL) AS mentions
         FROM chat_members m
         JOIN chat_conversations c ON c.id = m.conversation_id
         WHERE m.user_id = {me} AND c.organization_id = {organization} AND c.archived_at IS NULL
           AND (c.kind NOT IN ('direct', 'group') OR c.last_message_at IS NOT NULL OR c.created_by_id = {me})
         ORDER BY coalesce(c.last_message_at, c.created_at) DESC, c.id DESC"
    )
    .select_as::<ListRow>()
    .await?;

    let projects: HashMap<i64, Project> = if rows.iter().any(|row| row.project_id.is_some()) {
        PermissionService::browsable_projects(user, organization_id)
            .await?
            .into_iter()
            .map(|project| (project.id as i64, project))
            .collect()
    } else {
        HashMap::new()
    };
    let direct: Vec<i64> = rows
        .iter()
        .filter(|row| matches!(row.kind.as_str(), "direct" | "group"))
        .map(|row| row.id)
        .collect();
    let mut others: HashMap<i64, Vec<u64>> = HashMap::new();
    if !direct.is_empty() {
        for row in db::query!(
            "SELECT conversation_id, user_id FROM chat_members
             WHERE conversation_id IN ({...direct}) AND user_id <> {me} ORDER BY id"
        )
        .select_as::<PersonRow>()
        .await?
        {
            others.entry(row.conversation_id).or_default().push(row.user_id as u64);
        }
    }
    let users = people(others.values().flatten().copied()).await?;

    Ok(rows
        .into_iter()
        .filter(|row| row.project_id.is_none_or(|id| projects.contains_key(&id)))
        .map(|row| {
            let others: Vec<Value> = others
                .remove(&row.id)
                .unwrap_or_default()
                .iter()
                .filter_map(|id| users.get(id))
                .map(person)
                .collect();
            json!({
                "id": row.id,
                "kind": row.kind,
                "name": row.name,
                "topic": row.topic,
                "project_id": row.project_id,
                "people": others,
                "last_seq": row.last_seq,
                "last_message_at": row.last_message_at,
                "last_read_seq": row.last_read_seq,
                "notify": row.notify,
                "is_starred": row.is_starred,
                "unread": row.unread,
                "mentions": row.mentions,
            })
        })
        .collect())
}

/// Channels the person could open: public ones and those of projects they can see.
pub async fn open_channels(user: &User, organization_id: u64) -> laravel::Result<Vec<ChatConversation>> {
    let projects: HashSet<u64> = PermissionService::browsable_projects(user, organization_id)
        .await?
        .into_iter()
        .map(|project| project.id)
        .collect();
    Ok(ChatConversation::query()
        .filter(
            ChatConversation::organization_id.eq(organization_id)
                & ChatConversation::kind.is_in([ConversationKind::Public, ConversationKind::Project]),
        )
        .order_by(ChatConversation::name)
        .get()
        .await?
        .into_iter()
        .filter(|channel| channel.project_id.is_none_or(|id| projects.contains(&id)))
        .collect())
}

/// The conversation of exactly these people, made the first time they need it.
pub async fn between(author: &User, organization_id: u64, others: &[u64]) -> laravel::Result<ChatConversation> {
    let mut ids: Vec<u64> = others.iter().copied().chain([author.id]).collect();
    ids.sort_unstable();
    ids.dedup();
    let key = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    let kind = if ids.len() > 2 { "group" } else { "direct" };
    let (organization, creator) = (organization_id as i64, author.id as i64);
    db::transaction(async |_| {
        db::query!(
            "INSERT INTO chat_conversations (organization_id, kind, people_key, created_by_id)
             VALUES ({organization}, {kind}, {key}, {creator})
             ON CONFLICT (organization_id, people_key) DO NOTHING"
        )
        .statement()
        .await?;
        let conversation = ChatConversation::first_where(
            ChatConversation::organization_id.eq(organization_id) & ChatConversation::people_key.eq(&key),
        )
        .await?
        .or_abort(404)?;
        for id in &ids {
            add(&conversation, *id, ChatRole::Member).await?;
        }
        Ok(conversation)
    })
    .await
}

/// Adds one person, who starts with everything so far read. Says whether they were not there yet.
pub async fn add(conversation: &ChatConversation, user_id: u64, role: ChatRole) -> laravel::Result<bool> {
    let known = ChatMember::query()
        .filter(ChatMember::conversation_id.eq(conversation.id) & ChatMember::user_id.eq(user_id))
        .exists()
        .await?;
    if known {
        return Ok(false);
    }
    let (id, user) = (conversation.id as i64, user_id as i64);
    let role = if role == ChatRole::Owner { "owner" } else { "member" };
    db::query!(
        "INSERT INTO chat_members (conversation_id, user_id, role, last_read_seq)
         SELECT id, {user}, {role}, last_seq FROM chat_conversations WHERE id = {id}
         ON CONFLICT (conversation_id, user_id) DO NOTHING"
    )
    .statement()
    .await?;
    Ok(true)
}

/// The channel of a project, made by the first administrator who turns it on.
pub async fn of_project(project: &Project, creator: &User) -> laravel::Result<ChatConversation> {
    let find = || ChatConversation::first_where(ChatConversation::project_id.eq(project.id));
    if let Some(channel) = find().await? {
        return Ok(channel);
    }
    let name: String = project.name.chars().take(80).collect();
    let made = create!(ChatConversation {
        organization_id: project.organization_id,
        kind: ConversationKind::Project,
        name,
        project_id: Some(project.id),
        created_by_id: Some(creator.id),
    })
    .await;
    match made {
        Ok(channel) => Ok(channel),
        Err(error) => find().await?.ok_or(error),
    }
}

/// Everywhere the person can read, archived channels included.
pub async fn readable_ids(user: &User, organization_id: u64) -> laravel::Result<Vec<i64>> {
    let (me, organization) = (user.id as i64, organization_id as i64);
    let mut ids = db::query!(
        "SELECT c.id FROM chat_conversations c
         JOIN chat_members m ON m.conversation_id = c.id AND m.user_id = {me}
         WHERE c.organization_id = {organization} AND c.kind IN ('private', 'direct', 'group')"
    )
    .select_as::<i64>()
    .await?;
    ids.extend(
        open_channels(user, organization_id)
            .await?
            .iter()
            .map(|channel| channel.id as i64),
    );
    Ok(ids)
}

/// Where the files of a project channel are kept (disk and path), to delete them with the project.
pub async fn project_files(project_id: u64) -> laravel::Result<Vec<(String, String)>> {
    let conversations = ChatConversation::query()
        .filter(ChatConversation::project_id.eq(project_id))
        .pluck(ChatConversation::id)
        .await?;
    Ok(ChatAttachment::query()
        .filter(ChatAttachment::conversation_id.is_in(&conversations))
        .get()
        .await?
        .into_iter()
        .map(|file| (file.storage_disk, file.storage_path))
        .collect())
}
