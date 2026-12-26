use std::collections::{BTreeMap, HashSet};

use laravel::broadcast;
use laravel::db;
use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Map, Value, json};

use super::whiteboards::Board;
use crate::events::WhiteboardChanged;
use crate::models::{
    Page, PageCommentPolicy, PagePolicy, Project, ProjectPolicy, User, Whiteboard, WhiteboardComment, WhiteboardRoom,
    WhiteboardVersion, WhiteboardVote, WhiteboardVoting,
};

const MAX_VERSIONS: u64 = 100;
/// Saves by the same person this close together make one version.
const VERSION_MINUTES: i64 = 10;
const MAX_TIMER_SECONDS: i32 = 24 * 60 * 60;

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCommentInput {
    #[validate(required, max_length(4000))]
    pub body: String,
    pub parent_id: Option<u64>,
    #[validate(max_length(80))]
    pub element_id: Option<String>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateCommentInput {
    #[validate(max_length(4000))]
    pub body: Option<String>,
    pub resolved: Option<bool>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreVotingInput {
    #[validate(required, max_length(160))]
    pub title: String,
    #[validate(min_value(1), max_value(20))]
    pub votes_each: i32,
    #[serde(default)]
    pub is_anonymous: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct VoteInput {
    #[validate(required, max_length(80))]
    pub element_id: String,
    #[validate(min_value(0), max_value(20))]
    pub count: i32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct TimerInput {
    /// How long the timer has left; none removes it.
    pub seconds: Option<i32>,
    #[serde(default)]
    pub running: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PrivateInput {
    pub is_private: bool,
}

/// What a person may do on a board, following the rules of the project or page it belongs to.
#[derive(Clone, Copy)]
pub(super) struct Rights {
    pub edit: bool,
    pub comment: bool,
    pub manage: bool,
}

impl Board {
    pub(super) async fn of_room(room: &WhiteboardRoom) -> laravel::Result<Self> {
        if let Some(id) = room.whiteboard_id {
            return Ok(Self::Project(Whiteboard::find_or_fail(id).await?));
        }
        Ok(Self::Page(Page::find_or_fail(room.page_id.or_abort(404)?).await?))
    }

    /// The room of this board, made the first time someone needs it.
    pub(super) async fn room(&self) -> laravel::Result<WhiteboardRoom> {
        if let Some(room) = self.find_room().await? {
            return Ok(room);
        }
        let organization = self.organization_id() as i64;
        let (board, page) = match self {
            Self::Project(board) => (Some(board.id as i64), None),
            Self::Page(page) => (None, Some(page.id as i64)),
        };
        db::query!(
            "INSERT INTO whiteboard_rooms (organization_id, whiteboard_id, page_id)
             VALUES ({organization}, {board}, {page}) ON CONFLICT DO NOTHING"
        )
        .statement()
        .await?;
        self.find_room().await?.or_abort(404)
    }

    async fn find_room(&self) -> laravel::Result<Option<WhiteboardRoom>> {
        let query = WhiteboardRoom::query();
        Ok(match self {
            Self::Project(board) => query.filter(WhiteboardRoom::whiteboard_id.eq(board.id)),
            Self::Page(page) => query.filter(WhiteboardRoom::page_id.eq(page.id)),
        }
        .first()
        .await?)
    }

    /// Refuses people who may not see the board, then says what else they may do.
    pub(super) async fn rights(&self, user: &User) -> laravel::Result<Rights> {
        Ok(match self {
            Self::Project(board) => {
                let project = Project::find_or_fail(board.project_id).await?;
                user.authorize(ProjectPolicy::browse, &project).await?;
                Rights {
                    edit: user.can(ProjectPolicy::edit_issues, &project).await?,
                    comment: user.can(ProjectPolicy::add_comments, &project).await?,
                    manage: user.can(ProjectPolicy::administer, &project).await?,
                }
            }
            Self::Page(page) => {
                if page.is_deleted() {
                    return Err(laravel::abort(404));
                }
                user.authorize(PagePolicy::view, page).await?;
                Rights {
                    edit: user.can(PagePolicy::update, page).await?,
                    comment: user.can(PageCommentPolicy::create, page).await?,
                    manage: user.can(PagePolicy::manage_access, page).await?,
                }
            }
        })
    }
}

fn is_private_item(el: &Value) -> bool {
    el.get("private").and_then(Value::as_bool).unwrap_or(false)
}

fn id_of(el: &Value) -> &str {
    el.get("id").and_then(Value::as_str).unwrap_or_default()
}

/// What others see of an item added during a private round: that it is there, and nothing it says.
fn outline(el: &Value) -> Value {
    let mut outline = Map::new();
    for key in [
        "id", "type", "x", "y", "w", "h", "z", "by", "from", "to", "start", "end", "group",
    ] {
        if let Some(value) = el.get(key) {
            outline.insert(key.to_owned(), value.clone());
        }
    }
    outline.insert("private".to_owned(), json!(true));
    Value::Object(outline)
}

/// The items as one person sees them.
pub(super) fn visible_elements(elements: &[Value], room: &WhiteboardRoom, user: &User) -> Vec<Value> {
    elements
        .iter()
        .map(|el| {
            if !is_private_item(el) {
                return el.clone();
            }
            match room.private_items.get(id_of(el)) {
                Some(full) if full["by"] == user.id => full.clone(),
                _ => {
                    let mut hidden = el.clone();
                    hidden["hidden"] = json!(true);
                    hidden
                }
            }
        })
        .collect()
}

/// Signs new items with who added them, and keeps what is private apart. Returns the items to store and
/// the private ones by id.
pub(super) fn incoming_elements(
    incoming: Vec<Value>,
    stored: &[Value],
    room: &WhiteboardRoom,
    user: &User,
) -> (Vec<Value>, Value) {
    let known: BTreeMap<&str, &Value> = stored.iter().map(|el| (id_of(el), el)).collect();
    let mut private = Map::new();
    let mut kept = HashSet::new();
    let mut elements: Vec<Value> = incoming
        .into_iter()
        .map(|mut el| {
            let before = known.get(id_of(&el)).copied();
            kept.insert(id_of(&el).to_owned());
            if let Some(fields) = el.as_object_mut() {
                fields.remove("hidden");
                fields.remove("private");
                fields.remove("by");
            }
            let Some(before) = before else {
                el["by"] = json!(user.id);
                if room.is_private {
                    el["private"] = json!(true);
                    private.insert(id_of(&el).to_owned(), el.clone());
                    return outline(&el);
                }
                return el;
            };
            if is_private_item(before) {
                // Nobody else can change what they cannot see.
                if before["by"] != user.id {
                    if let Some(full) = room.private_items.get(id_of(before)) {
                        private.insert(id_of(before).to_owned(), full.clone());
                    }
                    return before.clone();
                }
                el["by"] = before["by"].clone();
                el["private"] = json!(true);
                private.insert(id_of(&el).to_owned(), el.clone());
                return outline(&el);
            }
            if let Some(by) = before.get("by") {
                el["by"] = by.clone();
            }
            el
        })
        .collect();
    for el in stored {
        if is_private_item(el) && el["by"] != user.id && !kept.contains(id_of(el)) {
            elements.push(el.clone());
            if let Some(full) = room.private_items.get(id_of(el)) {
                private.insert(id_of(el).to_owned(), full.clone());
            }
        }
    }
    (elements, Value::Object(private))
}

/// Keeps what the board holds now as a version, together with the last one when that is recent.
pub(super) async fn keep_version(
    room: &WhiteboardRoom,
    before: &[Value],
    after: &[Value],
    user: &User,
) -> laravel::Result<()> {
    let latest = WhiteboardVersion::query()
        .filter(WhiteboardVersion::whiteboard_room_id.eq(room.id))
        .order_by(WhiteboardVersion::id.desc())
        .first()
        .await?;
    if latest.is_none() && !before.is_empty() {
        create!(WhiteboardVersion {
            whiteboard_room_id: room.id,
            saved_by_id: None,
            elements_json: json!(before),
        })
        .await?;
    }
    let since = laravel::now().timestamp() - VERSION_MINUTES.minutes();
    match latest {
        Some(mut latest) if latest.saved_by_id == Some(user.id) && latest.created_at > since => {
            update!(latest {
                elements_json: json!(after)
            })
            .await?;
        }
        _ => {
            create!(WhiteboardVersion {
                whiteboard_room_id: room.id,
                saved_by_id: Some(user.id),
                elements_json: json!(after),
            })
            .await?;
            let (room_id, keep) = (room.id as i64, MAX_VERSIONS as i64);
            db::query!(
                "DELETE FROM whiteboard_versions WHERE whiteboard_room_id = {room_id} AND id NOT IN (
                    SELECT id FROM whiteboard_versions WHERE whiteboard_room_id = {room_id}
                    ORDER BY id DESC LIMIT {keep})"
            )
            .statement()
            .await?;
        }
    }
    Ok(())
}

pub(super) async fn announce(room: &WhiteboardRoom, version: Option<i32>) {
    // Browsers also look again every few seconds, so a missed message only means a short delay.
    let _ = broadcast::event(WhiteboardChanged {
        room_id: room.id,
        version,
    })
    .to_others()
    .await;
}

fn person(user: &User) -> Value {
    json!({ "id": user.id, "name": user.name, "avatar_url": user.avatar_url() })
}

/// Everything shared on the board besides its items, as this person sees it.
pub(super) async fn room_payload(
    room: &WhiteboardRoom,
    board: &Board,
    user: &User,
    rights: Rights,
) -> laravel::Result<Value> {
    let comments = WhiteboardComment::query()
        .filter(WhiteboardComment::whiteboard_room_id.eq(room.id))
        .order_by(WhiteboardComment::id.asc())
        .with(WhiteboardComment::author)
        .get()
        .await?;
    let comments: Vec<Value> = comments
        .iter()
        .map(|comment| {
            json!({
                "id": comment.id,
                "parent_id": comment.parent_id,
                "element_id": comment.element_id,
                "x": comment.x,
                "y": comment.y,
                "body": comment.body,
                "resolved": comment.resolved_at.is_some(),
                "edited": comment.edited_at.is_some(),
                "created_at": comment.created_at,
                "author": person(&comment.author),
                "can_edit": comment.author_id == user.id,
                "can_delete": comment.author_id == user.id || rights.manage,
            })
        })
        .collect();

    let voting = WhiteboardVoting::query()
        .filter(WhiteboardVoting::whiteboard_room_id.eq(room.id))
        .order_by(WhiteboardVoting::id.desc())
        .first()
        .await?;
    let voting = match voting {
        Some(voting) => Some(voting_payload(&voting, user).await?),
        None => None,
    };

    let authors: Vec<u64> = board
        .elements()
        .iter()
        .filter_map(|el| el.get("by").and_then(Value::as_u64))
        .chain(room.private_by_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let people: Vec<Value> = if authors.is_empty() {
        Vec::new()
    } else {
        User::query()
            .filter(User::id.is_in(&authors))
            .get()
            .await?
            .iter()
            .map(person)
            .collect()
    };

    let running = room.timer_ends_at.map(|ends| {
        let left = laravel::now().timestamp().diff_in_seconds(&ends);
        json!({ "running": left > 0, "seconds": left.max(0) })
    });
    Ok(json!({
        "id": room.id,
        "me": user.id,
        "can_edit": rights.edit,
        "can_comment": rights.comment,
        "comments": comments,
        "voting": voting,
        "timer": running.or_else(|| {
            room.timer_left_seconds.map(|seconds| json!({ "running": false, "seconds": seconds }))
        }),
        "is_private": room.is_private,
        "private_by_id": room.private_by_id,
        "people": people,
    }))
}

/// Results stay closed until the voting ends, so that nobody follows the others.
async fn voting_payload(voting: &WhiteboardVoting, user: &User) -> laravel::Result<Value> {
    let votes = WhiteboardVote::query()
        .filter(WhiteboardVote::whiteboard_voting_id.eq(voting.id))
        .with(WhiteboardVote::user)
        .get()
        .await?;
    let mine: BTreeMap<&str, i32> = votes
        .iter()
        .filter(|vote| vote.user_id == user.id)
        .map(|vote| (vote.element_id.as_str(), vote.count))
        .collect();
    let voters: HashSet<u64> = votes.iter().map(|vote| vote.user_id).collect();
    let ended = voting.ended_at.is_some();
    let mut results: BTreeMap<&str, (i32, Vec<&str>)> = BTreeMap::new();
    if ended {
        for vote in &votes {
            let result = results.entry(&vote.element_id).or_default();
            result.0 += vote.count;
            if !voting.is_anonymous {
                result.1.push(&vote.user.name);
            }
        }
    }
    Ok(json!({
        "id": voting.id,
        "title": voting.title,
        "votes_each": voting.votes_each,
        "is_anonymous": voting.is_anonymous,
        "ended": ended,
        "voters": voters.len(),
        "mine": mine,
        "results": results
            .into_iter()
            .map(|(id, (count, names))| (id.to_owned(), json!({ "count": count, "names": names })))
            .collect::<Map<_, _>>(),
    }))
}

/// Loads the board of a room for someone who may see it.
async fn open(room: &WhiteboardRoom, user: &User) -> laravel::Result<(Board, Rights)> {
    let board = Board::of_room(room).await?;
    let rights = board.rights(user).await?;
    Ok((board, rights))
}

fn allow(allowed: bool) -> laravel::Result<()> {
    if allowed { Ok(()) } else { Err(laravel::abort(403)) }
}

async fn changed(room: WhiteboardRoom, board: Board, user: &User, rights: Rights) -> laravel::Result<Json<Value>> {
    announce(&room, None).await;
    Ok(Json(room_payload(&room, &board, user, rights).await?))
}

pub async fn show(Authenticated(user): Authenticated<User>, room: WhiteboardRoom) -> laravel::Result<Json<Value>> {
    let (board, rights) = open(&room, &user).await?;
    Ok(Json(room_payload(&room, &board, &user, rights).await?))
}

pub async fn store_comment(
    Authenticated(user): Authenticated<User>,
    room: WhiteboardRoom,
    Valid(input): Valid<StoreCommentInput>,
) -> laravel::Result<Created<Value>> {
    let (board, rights) = open(&room, &user).await?;
    allow(rights.comment)?;
    let body = input.body.trim();
    if body.is_empty() {
        invalid!(body => "Write a comment first.");
    }
    if let Some(parent_id) = input.parent_id {
        let parent = WhiteboardComment::find(parent_id).await?;
        if !parent.is_some_and(|parent| parent.whiteboard_room_id == room.id && parent.parent_id.is_none()) {
            invalid!(parent_id => "This comment no longer exists.");
        }
    }
    create!(WhiteboardComment {
        whiteboard_room_id: room.id,
        parent_id: input.parent_id,
        author_id: user.id,
        element_id: input.element_id,
        x: input.x,
        y: input.y,
        body,
        resolved_at: None,
        edited_at: None,
    })
    .await?;
    Ok(Created(changed(room, board, &user, rights).await?.0))
}

async fn comment_of(room: &WhiteboardRoom, id: u64) -> laravel::Result<WhiteboardComment> {
    WhiteboardComment::find(id)
        .await?
        .filter(|comment| comment.whiteboard_room_id == room.id)
        .or_abort(404)
}

pub async fn update_comment(
    Authenticated(user): Authenticated<User>,
    room: WhiteboardRoom,
    comment: WhiteboardComment,
    Valid(input): Valid<UpdateCommentInput>,
) -> laravel::Result<Json<Value>> {
    let (board, rights) = open(&room, &user).await?;
    allow(rights.comment)?;
    let mut comment = comment_of(&room, comment.id).await?;
    if let Some(body) = input.body.as_deref().map(str::trim) {
        allow(comment.author_id == user.id)?;
        if body.is_empty() {
            invalid!(body => "Write a comment first.");
        }
        update!(comment {
            body,
            edited_at: Some(laravel::now().timestamp())
        })
        .await?;
    }
    if let Some(resolved) = input.resolved {
        update!(comment {
            resolved_at: resolved.then(|| laravel::now().timestamp())
        })
        .await?;
    }
    changed(room, board, &user, rights).await
}

pub async fn destroy_comment(
    Authenticated(user): Authenticated<User>,
    room: WhiteboardRoom,
    comment: WhiteboardComment,
) -> laravel::Result<Json<Value>> {
    let (board, rights) = open(&room, &user).await?;
    let comment = comment_of(&room, comment.id).await?;
    allow(comment.author_id == user.id || rights.manage)?;
    comment.delete().await?;
    changed(room, board, &user, rights).await
}

pub async fn update_timer(
    Authenticated(user): Authenticated<User>,
    mut room: WhiteboardRoom,
    Valid(input): Valid<TimerInput>,
) -> laravel::Result<Json<Value>> {
    let (board, rights) = open(&room, &user).await?;
    allow(rights.edit)?;
    let seconds = input.seconds.map(|seconds| seconds.clamp(0, MAX_TIMER_SECONDS));
    let ends_at = seconds
        .filter(|_| input.running)
        .map(|seconds| laravel::now().timestamp() + i64::from(seconds).seconds());
    update!(room {
        timer_ends_at: ends_at,
        timer_left_seconds: seconds.filter(|_| !input.running),
    })
    .await?;
    changed(room, board, &user, rights).await
}

pub async fn store_voting(
    Authenticated(user): Authenticated<User>,
    room: WhiteboardRoom,
    Valid(input): Valid<StoreVotingInput>,
) -> laravel::Result<Created<Value>> {
    let (board, rights) = open(&room, &user).await?;
    allow(rights.edit)?;
    db::transaction(async |_| {
        WhiteboardRoom::query()
            .filter(WhiteboardRoom::id.eq(room.id))
            .lock_for_update()
            .first()
            .await?;
        let open = WhiteboardVoting::query()
            .filter(WhiteboardVoting::whiteboard_room_id.eq(room.id) & WhiteboardVoting::ended_at.is_null())
            .first()
            .await?;
        if open.is_some() {
            return Err(laravel::abort_with(
                409,
                "A vote is already running on this whiteboard.",
            ));
        }
        create!(WhiteboardVoting {
            whiteboard_room_id: room.id,
            title: input.title.trim(),
            votes_each: input.votes_each,
            is_anonymous: input.is_anonymous,
            created_by_id: Some(user.id),
            ended_at: None,
        })
        .await?;
        Ok(())
    })
    .await?;
    Ok(Created(changed(room, board, &user, rights).await?.0))
}

async fn open_voting(room: &WhiteboardRoom, id: u64) -> laravel::Result<WhiteboardVoting> {
    let voting = WhiteboardVoting::query()
        .filter(WhiteboardVoting::id.eq(id) & WhiteboardVoting::whiteboard_room_id.eq(room.id))
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)?;
    if voting.ended_at.is_some() {
        return Err(laravel::abort_with(409, "This vote has ended."));
    }
    Ok(voting)
}

pub async fn vote(
    Authenticated(user): Authenticated<User>,
    room: WhiteboardRoom,
    voting: WhiteboardVoting,
    Valid(input): Valid<VoteInput>,
) -> laravel::Result<Json<Value>> {
    let (board, rights) = open(&room, &user).await?;
    allow(rights.comment || rights.edit)?;
    if !board.elements().iter().any(|el| id_of(el) == input.element_id) {
        invalid!(element_id => "This item is no longer on the whiteboard.");
    }
    db::transaction(async |_| {
        let voting = open_voting(&room, voting.id).await?;
        let mine = WhiteboardVote::query()
            .filter(WhiteboardVote::whiteboard_voting_id.eq(voting.id) & WhiteboardVote::user_id.eq(user.id))
            .get()
            .await?;
        let elsewhere: i32 = mine
            .iter()
            .filter(|vote| vote.element_id != input.element_id)
            .map(|vote| vote.count)
            .sum();
        if elsewhere + input.count > voting.votes_each {
            invalid!(count => "You have no votes left.");
        }
        let here = mine.into_iter().find(|vote| vote.element_id == input.element_id);
        match here {
            Some(vote) if input.count == 0 => {
                vote.delete().await?;
            }
            Some(mut vote) => {
                update!(vote { count: input.count }).await?;
            }
            None if input.count > 0 => {
                create!(WhiteboardVote {
                    whiteboard_voting_id: voting.id,
                    user_id: user.id,
                    element_id: input.element_id.as_str(),
                    count: input.count,
                })
                .await?;
            }
            None => {}
        }
        Ok(())
    })
    .await?;
    changed(room, board, &user, rights).await
}

pub async fn end_voting(
    Authenticated(user): Authenticated<User>,
    room: WhiteboardRoom,
    voting: WhiteboardVoting,
) -> laravel::Result<Json<Value>> {
    let (board, rights) = open(&room, &user).await?;
    allow(rights.edit)?;
    db::transaction(async |_| {
        let mut voting = open_voting(&room, voting.id).await?;
        update!(voting {
            ended_at: Some(laravel::now().timestamp())
        })
        .await?;
        Ok(())
    })
    .await?;
    changed(room, board, &user, rights).await
}

/// Starts or ends a private round. Ending it shows everyone what was added during it.
pub async fn update_private(
    Authenticated(user): Authenticated<User>,
    room: WhiteboardRoom,
    Valid(input): Valid<PrivateInput>,
) -> laravel::Result<Json<Value>> {
    let (board, rights) = open(&room, &user).await?;
    allow(rights.edit)?;
    let board = board.set_private(&user, input.is_private).await?;
    let room = board.room().await?;
    announce(&room, Some(board.version())).await;
    Ok(Json(board.payload(&user).await?))
}

pub async fn versions(Authenticated(user): Authenticated<User>, room: WhiteboardRoom) -> laravel::Result<Json<Value>> {
    open(&room, &user).await?;
    let versions = WhiteboardVersion::query()
        .filter(WhiteboardVersion::whiteboard_room_id.eq(room.id))
        .order_by(WhiteboardVersion::id.desc())
        .with(WhiteboardVersion::saved_by)
        .get()
        .await?;
    let list: Vec<Value> = versions
        .iter()
        .map(|version| {
            json!({
                "id": version.id,
                "saved_at": version.updated_at,
                "saved_by": version.saved_by.as_ref().map(person),
                "items": version.elements_json.as_array().map_or(0, Vec::len),
            })
        })
        .collect();
    Ok(Json(json!({ "versions": list })))
}

async fn version_of(room: &WhiteboardRoom, id: u64) -> laravel::Result<WhiteboardVersion> {
    WhiteboardVersion::find(id)
        .await?
        .filter(|version| version.whiteboard_room_id == room.id)
        .or_abort(404)
}

pub async fn version(
    Authenticated(user): Authenticated<User>,
    room: WhiteboardRoom,
    version: WhiteboardVersion,
) -> laravel::Result<Json<Value>> {
    open(&room, &user).await?;
    let version = version_of(&room, version.id).await?;
    Ok(Json(json!({ "elements_json": version.elements_json })))
}

pub async fn restore_version(
    Authenticated(user): Authenticated<User>,
    room: WhiteboardRoom,
    version: WhiteboardVersion,
) -> laravel::Result<Json<Value>> {
    let (board, rights) = open(&room, &user).await?;
    allow(rights.edit)?;
    if room.is_private {
        return Err(laravel::abort_with(409, "End private mode before restoring a version."));
    }
    let version = version_of(&room, version.id).await?;
    // Items kept from a private round are only outlines, and would come back empty.
    let elements: Vec<Value> = version
        .elements_json
        .as_array()
        .into_iter()
        .flatten()
        .filter(|el| !is_private_item(el))
        .cloned()
        .collect();
    let board = board.replace_all(&user, elements).await?;
    announce(&room, Some(board.version())).await;
    Ok(Json(board.payload(&user).await?))
}
