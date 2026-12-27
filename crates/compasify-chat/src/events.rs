use laravel::broadcast::{Broadcast, Channel};
use laravel::event::Event;
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatChange {
    /// A new message.
    Sent,
    /// A message was edited, deleted, pinned or reacted to.
    Message,
    /// The conversation itself: its name, its people, or whether the receiver is still in it.
    Conversation,
    /// The receiver read it in another tab.
    Read,
}

/// Tells people that a conversation changed, never what was written: browsers fetch that themselves,
/// where access is checked again. It goes to each person's own channel because a channel per
/// conversation would keep reaching someone who was removed while their tab stayed open.
#[derive(Clone, Debug, Event)]
#[event(broadcast(immediately))]
pub struct ChatChanged {
    pub conversation_id: u64,
    pub what: ChatChange,
    pub change: i64,
    pub seq: i64,
    pub parent_id: Option<u64>,
    pub author_id: Option<u64>,
    pub mentioned_user_ids: Vec<u64>,
    pub(crate) to: Vec<u64>,
}

impl Broadcast for ChatChanged {
    fn broadcast_on(&self) -> laravel::Result<Vec<Channel>> {
        self.to
            .iter()
            .map(|id| Channel::private(format!("users.{id}")))
            .collect()
    }

    fn broadcast_with(&self) -> laravel::Result<Value> {
        Ok(json!({
            "conversation_id": self.conversation_id,
            "what": self.what,
            "change": self.change,
            "seq": self.seq,
            "parent_id": self.parent_id,
            "author_id": self.author_id,
            "mentioned_user_ids": self.mentioned_user_ids,
        }))
    }
}
