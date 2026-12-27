//! Telling people that something happened in a conversation.

use std::collections::HashSet;

use compasify_core::events::UserNotificationCreated;
use compasify_core::models::{Notification, NotificationPreference, User};
use laravel::broadcast;
use laravel::model::create;

use crate::events::{ChatChange, ChatChanged};
use crate::models::{ChatConversation, ChatMember, ChatMessage, NotifyLevel};

const CHANNELS_PER_BROADCAST: usize = 100;

/// Sends the signal straight away instead of through the queue, where a long import would hold it up.
/// Browsers also ask for changes when they reconnect or return, so a lost signal only means a delay.
pub async fn announce(signal: ChatChanged, to: impl IntoIterator<Item = u64>) {
    let to: Vec<u64> = to.into_iter().collect();
    for people in to.chunks(CHANNELS_PER_BROADCAST) {
        let part = ChatChanged {
            to: people.to_vec(),
            ..signal.clone()
        };
        if let Err(error) = part.dispatch().await {
            tracing::warn!(conversation_id = signal.conversation_id, %error, "Failed to announce a chat change");
            return;
        }
    }
}

pub fn about_message(what: ChatChange, message: &ChatMessage, mentioned: &[u64]) -> ChatChanged {
    ChatChanged {
        conversation_id: message.conversation_id,
        what,
        change: message.change,
        seq: message.seq,
        parent_id: message.parent_id,
        author_id: message.author_id,
        mentioned_user_ids: mentioned.to_vec(),
        to: Vec::new(),
    }
}

pub fn about_conversation(what: ChatChange, conversation: &ChatConversation) -> ChatChanged {
    ChatChanged {
        conversation_id: conversation.id,
        what,
        change: conversation.last_change,
        seq: conversation.last_seq,
        parent_id: None,
        author_id: None,
        mentioned_user_ids: Vec::new(),
        to: Vec::new(),
    }
}

/// The address of a message, also used to find its notifications again.
pub fn message_url(message: &ChatMessage) -> String {
    match message.parent_id {
        Some(parent) => format!(
            "/chat/{}?thread={parent}&message={}",
            message.conversation_id, message.id
        ),
        None => format!("/chat/{}?message={}", message.conversation_id, message.id),
    }
}

/// Puts mentions and thread replies in the notification bell. The text of the message is left out,
/// because a notification outlives a deleted message and a lost membership.
pub async fn notify(
    conversation: &ChatConversation,
    message: &ChatMessage,
    author: &User,
    mentioned: &[u64],
    thread_people: &[u64],
) {
    let mentioned_set: HashSet<u64> = mentioned.iter().copied().collect();
    let recipients = mentioned.iter().map(|id| (*id, true)).chain(
        thread_people
            .iter()
            .filter(|id| !mentioned_set.contains(id))
            .map(|id| (*id, false)),
    );
    for (user_id, is_mention) in recipients.filter(|(id, _)| *id != author.id) {
        if let Err(error) = notify_one(conversation, message, author, user_id, is_mention).await {
            tracing::warn!(message_id = message.id, user_id, %error, "Failed to deliver a chat notification");
        }
    }
}

async fn notify_one(
    conversation: &ChatConversation,
    message: &ChatMessage,
    author: &User,
    user_id: u64,
    is_mention: bool,
) -> laravel::Result<()> {
    let level =
        ChatMember::first_where(ChatMember::conversation_id.eq(conversation.id) & ChatMember::user_id.eq(user_id))
            .await?
            .map(|member| member.notify);
    if level == Some(NotifyLevel::None)
        || !NotificationPreference::for_user_in_org(user_id, conversation.organization_id)
            .await?
            .channel_in_app
    {
        return Ok(());
    }
    let Some(recipient) = User::find(user_id).await? else {
        return Ok(());
    };
    let event_type = if is_mention { "chat_mentioned" } else { "chat_replied" };
    let url = message_url(message);

    // Sending again after a lost answer comes here twice.
    if Notification::query()
        .filter(
            Notification::user_id.eq(user_id) & Notification::event_type.eq(event_type) & Notification::url.eq(&url),
        )
        .exists()
        .await?
    {
        return Ok(());
    }
    // A lively thread gives one unread notification, not one for every reply.
    if !is_mention && let Some(parent) = message.parent_id {
        let same_thread = format!("/chat/{}?thread={parent}&%", conversation.id);
        if Notification::query()
            .filter(
                Notification::user_id.eq(user_id)
                    & Notification::event_type.eq(event_type)
                    & Notification::read_at.is_null()
                    & Notification::url.like(&same_thread),
            )
            .exists()
            .await?
        {
            return Ok(());
        }
    }

    let vietnamese = recipient.locale.starts_with("vi");
    let name = &author.name;
    let title = match (is_mention, vietnamese) {
        (true, true) => format!("{name} nhắc đến bạn trong trò chuyện"),
        (true, false) => format!("{name} mentioned you in chat"),
        (false, true) => format!("{name} trả lời trong một chuỗi bạn tham gia"),
        (false, false) => format!("{name} replied in a thread you are in"),
    };
    let body = match (conversation.kind.is_channel(), vietnamese) {
        (true, _) => format!("#{}", conversation.name),
        (false, true) => "Tin nhắn riêng".to_owned(),
        (false, false) => "Direct message".to_owned(),
    };
    let notification = create!(Notification {
        organization_id: conversation.organization_id,
        user_id,
        issue_id: None::<u64>,
        actor_id: Some(author.id),
        event_type,
        title: &title,
        body: &body,
        url: &url,
        created_at: laravel::now(),
    })
    .await?;
    let unread_count = Notification::query()
        .filter(Notification::user_id.eq(user_id) & Notification::read_at.is_null())
        .count()
        .await?;
    broadcast::event(UserNotificationCreated {
        user_id,
        notification_id: notification.id,
        issue_id: None,
        event_type: event_type.to_owned(),
        title,
        body,
        url,
        unread_count: unread_count as i64,
    })
    .await
}
