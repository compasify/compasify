//! How people edit one interface design together: a short queue of messages for each design. A live
//! event only says that there is something to read, so messages may be of any size and none is lost
//! when a connection drops for a moment.

use std::collections::BTreeMap;

use laravel::broadcast;
use laravel::db;
use laravel::model::create;
use laravel::time::ToSpan;
use serde::Serialize;

use crate::events::PageInterfaceRoomChanged;
use crate::models::{Page, PageInterfaceMessage};
use crate::services::docs_interfaces;

/// A tab that said nothing for this long is gone. Tabs say something every 20 seconds, but browsers
/// let a tab in the background speak only once a minute.
const PRESENT_SECONDS: i64 = 150;
const KEPT_MINUTES: i64 = 5;
const READ_AT_ONCE: usize = 500;
const LOCK_SPACE: i32 = 131_320;

const JOIN: &str = "join";
const ALIVE: &str = "alive";
const LEAVE: &str = "leave";
/// The design was replaced as a whole, and its people go on in another room.
const REPLACED: &str = "replaced";
/// Messages that change the design.
const EDITS: [&str; 2] = ["yjs-update", "sync-reply"];
const TALK: [&str; 4] = ["sync-step1", "awareness", ALIVE, LEAVE];
/// What a tab that may change the design says with `JOIN` and `ALIVE`.
const EDITOR: &str = "editor";

pub fn is_known(kind: &str) -> bool {
    EDITS.contains(&kind) || TALK.contains(&kind)
}

pub fn needs_editor(kind: &str) -> bool {
    EDITS.contains(&kind)
}

#[derive(Serialize)]
pub struct Joined {
    pub room: String,
    /// Read on from here.
    pub after: i64,
    /// The saved version, so a tab that opened an older one can tell.
    pub version: i32,
    /// Who was there already and may change the design, the longest first.
    pub editors: Vec<String>,
}

pub struct NewMessage {
    pub recipient: Option<String>,
    pub kind: String,
    pub body: String,
}

impl NewMessage {
    fn new(kind: &str, body: &str) -> Self {
        Self {
            recipient: None,
            kind: kind.to_owned(),
            body: body.to_owned(),
        }
    }
}

#[derive(Serialize)]
pub struct Heard {
    /// Some of what was said is gone already, so the reader has to join again.
    pub is_behind: bool,
    pub after: i64,
    pub messages: Vec<Received>,
}

#[derive(Serialize, db::FromRow)]
pub struct Received {
    pub id: i64,
    pub sender: String,
    pub kind: String,
    pub body: String,
}

/// Messages of a design are written one after another, so a reader never passes one that is still
/// being written.
async fn take_turn(page_id: u64) -> laravel::Result<()> {
    let page_id = page_id as i32;
    db::query!("SELECT pg_advisory_xact_lock({LOCK_SPACE}, {page_id})")
        .statement()
        .await?;
    Ok(())
}

async fn announce(page_id: u64, room: &str, sender: &str) {
    let _ = broadcast::event(PageInterfaceRoomChanged {
        page_id,
        room: room.to_owned(),
        sender: sender.to_owned(),
    })
    .await;
}

#[derive(db::FromRow)]
struct RoomRow {
    room: String,
}

/// The room people are in now, if there is one.
async fn current_room(page_id: u64) -> laravel::Result<Option<String>> {
    let page_id = page_id as i64;
    let rows = db::query!(
        "SELECT said.room FROM page_interface_messages said
         WHERE said.page_id = {page_id} AND said.kind IN ({JOIN}, {ALIVE})
           AND NOT EXISTS (
               SELECT 1 FROM page_interface_messages closed
               WHERE closed.page_id = said.page_id AND closed.room = said.room AND closed.kind = {REPLACED}
           )
         ORDER BY said.id DESC LIMIT 1"
    )
    .select_as::<RoomRow>()
    .await?;
    Ok(rows.into_iter().next().map(|row| row.room))
}

/// Enters the room of a design. With `fresh` it starts a new one, as after the design was replaced.
pub async fn join(page: &Page, sender: &str, may_edit: bool, fresh: bool) -> laravel::Result<Joined> {
    let (joined, left) = db::transaction(async |_| {
        take_turn(page.id).await?;
        PageInterfaceMessage::query()
            .filter(
                PageInterfaceMessage::page_id.eq(page.id)
                    & PageInterfaceMessage::created_at.lt(laravel::now() - KEPT_MINUTES.minutes()),
            )
            .delete()
            .await?;

        let mut room = None;
        let mut left = None;
        let mut editors = Vec::new();
        if let Some(open) = current_room(page.id).await? {
            let (people, found) = present(page.id, &open).await?;
            // An editor with nobody to take the design over from opens it from the saved file.
            if fresh || (may_edit && people > 0 && found.iter().all(|editor| editor == sender)) {
                insert(page.id, &open, sender, &NewMessage::new(REPLACED, "")).await?;
                left = Some(open);
            } else if people > 0 {
                editors = found.into_iter().filter(|editor| editor != sender).collect();
                room = Some(open);
            }
        }
        let room = room.unwrap_or_else(|| laravel::str::random(24));
        let said = NewMessage::new(JOIN, if may_edit { EDITOR } else { "" });
        let after = insert(page.id, &room, sender, &said).await?;
        let version = docs_interfaces::of_page(page).await?.map_or(0, |state| state.version);
        let joined = Joined {
            room,
            after,
            version,
            editors,
        };
        Ok((joined, left))
    })
    .await?;
    if let Some(room) = left {
        announce(page.id, &room, sender).await;
    }
    announce(page.id, &joined.room, sender).await;
    Ok(joined)
}

async fn insert(page_id: u64, room: &str, sender: &str, message: &NewMessage) -> laravel::Result<i64> {
    let saved = create!(PageInterfaceMessage {
        page_id,
        room,
        sender,
        recipient: message.recipient.as_deref(),
        kind: &message.kind,
        body: &message.body,
    })
    .await?;
    Ok(saved.id as i64)
}

#[derive(db::FromRow)]
struct SeenRow {
    id: i64,
    sender: String,
    kind: String,
    is_editor: bool,
}

/// How many tabs are in a room, and those that may change the design, the longest there first.
async fn present(page_id: u64, room: &str) -> laravel::Result<(usize, Vec<String>)> {
    let page_id = page_id as i64;
    let since = laravel::now() - PRESENT_SECONDS.seconds();
    let rows = db::query!(
        "SELECT id, sender, kind, body = {EDITOR} AS is_editor FROM page_interface_messages
         WHERE page_id = {page_id} AND room = {room} AND created_at >= {since}
           AND kind IN ({JOIN}, {ALIVE}, {LEAVE})
         ORDER BY id"
    )
    .select_as::<SeenRow>()
    .await?;
    let mut people: BTreeMap<String, (i64, bool)> = BTreeMap::new();
    for row in rows {
        if row.kind == LEAVE {
            people.remove(&row.sender);
        } else {
            people.entry(row.sender).or_insert((row.id, row.is_editor));
        }
    }
    let count = people.len();
    let mut editors: Vec<(i64, String)> = people
        .into_iter()
        .filter(|(_, (_, is_editor))| *is_editor)
        .map(|(sender, (id, _))| (id, sender))
        .collect();
    editors.sort();
    Ok((count, editors.into_iter().map(|(_, sender)| sender).collect()))
}

pub async fn send(page: &Page, room: &str, sender: &str, messages: Vec<NewMessage>) -> laravel::Result<()> {
    db::transaction(async |_| {
        take_turn(page.id).await?;
        for message in &messages {
            insert(page.id, room, sender, message).await?;
        }
        Ok(())
    })
    .await?;
    announce(page.id, room, sender).await;
    Ok(())
}

#[derive(db::FromRow)]
struct RangeRow {
    first: Option<i64>,
    last: Option<i64>,
}

/// What others said after the message `after`.
pub async fn read(page: &Page, room: &str, reader: &str, after: i64) -> laravel::Result<Heard> {
    let page_id = page.id as i64;
    let range = db::query!(
        "SELECT MIN(id) AS first, MAX(id) AS last FROM page_interface_messages
         WHERE page_id = {page_id} AND room = {room}"
    )
    .select_as::<RangeRow>()
    .await?;
    let (first, last) = range
        .into_iter()
        .next()
        .map_or((None, None), |row| (row.first, row.last));
    let (Some(first), Some(last)) = (first, last) else {
        return Ok(Heard {
            is_behind: true,
            after,
            messages: Vec::new(),
        });
    };
    let limit = READ_AT_ONCE as i64;
    let messages = db::query!(
        "SELECT id, sender, kind, body FROM page_interface_messages
         WHERE page_id = {page_id} AND room = {room} AND id > {after} AND id <= {last} AND sender <> {reader}
           AND (recipient IS NULL OR recipient = {reader})
         ORDER BY id LIMIT {limit}"
    )
    .select_as::<Received>()
    .await?;
    let after_these = match messages.last() {
        Some(message) if messages.len() == READ_AT_ONCE => message.id,
        _ => last.max(after),
    };
    Ok(Heard {
        is_behind: first > after,
        after: after_these,
        messages,
    })
}
