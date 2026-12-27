use laravel::http::{Response, StatusCode, UploadedFile};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::models::{Page, PageContentType, PageInterface, PagePolicy, User};
use crate::services::docs_interface_rooms::{self, NewMessage};
use crate::services::docs_interfaces::{self, Save};

fn ensure_interface(page: &Page) -> laravel::Result<()> {
    if page.is_deleted() {
        return Err(laravel::abort(404));
    }
    if page.content_type != PageContentType::Interface {
        invalid!(interface => "This page is not an interface design.");
    }
    Ok(())
}

async fn may_view(user: &User, page: &Page) -> laravel::Result<()> {
    user.authorize(PagePolicy::view, page).await?;
    ensure_interface(page)
}

async fn may_edit(user: &User, page: &Page) -> laravel::Result<()> {
    user.authorize(PagePolicy::update, page).await?;
    ensure_interface(page)
}

async fn state_of(page: &Page, id: u64) -> laravel::Result<PageInterface> {
    PageInterface::find(id)
        .await?
        .filter(|state| state.page_id == page.id)
        .or_abort(404)
}

fn saved(result: Result<PageInterface, i32>) -> Response {
    match result {
        Ok(state) => Json(json!({ "version": state.version })).into_response(),
        Err(version) => (
            StatusCode::CONFLICT,
            Json(json!({
                "version": version,
                "message": "Someone else changed this design. Open the newer version before you go on.",
            })),
        )
            .into_response(),
    }
}

pub async fn show(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    may_view(&user, &page).await?;
    let state = docs_interfaces::of_page(&page).await?;
    Ok(Json(json!({
        "version": state.as_ref().map_or(0, |state| state.version),
        "file_url": state.map(|state| format!("/docs/{}/interface/versions/{}/file", page.id, state.id)),
    })))
}

#[laravel::input]
#[validate(authenticated)]
pub struct SaveInterfaceInput {
    #[validate(required, file)]
    pub file: UploadedFile,
    /// The version the changes were made on; 0 for a page that was never saved.
    pub version: i32,
    pub text: Option<String>,
    /// The whole design was replaced, as by an import.
    #[serde(default)]
    pub replaces: bool,
    /// Names the browser tab that saves.
    #[validate(max_length(64))]
    pub client: Option<String>,
    /// The version of the library this design publishes, when it is one.
    #[validate(max_length(128))]
    pub library: Option<String>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<SaveInterfaceInput>,
) -> laravel::Result<Response> {
    may_edit(&user, &page).await?;
    let save = Save {
        file: input.file.bytes().await?.to_vec(),
        text: input.text,
        based_on: input.version,
        replaces: input.replaces,
        client: input.client,
        library_revision: input.library,
    };
    Ok(saved(docs_interfaces::save(&page, &user, save).await?))
}

/// The picture lists show. A design without one answers 404, and the list draws a placeholder.
pub async fn thumbnail(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Response> {
    may_view(&user, &page).await?;
    let state = docs_interfaces::of_page(&page).await?.or_abort(404)?;
    let picture = docs_interfaces::thumbnail(&state).await?.or_abort(404)?;
    Ok(Response::new(picture)
        .with_header("content-type", "image/png")
        .with_header("cache-control", "private, max-age=31536000, immutable"))
}

pub async fn versions(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    may_view(&user, &page).await?;
    Ok(Json(json!({ "versions": docs_interfaces::versions(&page).await? })))
}

pub async fn file(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Params((_, id)): Params<(u64, u64)>,
) -> laravel::Result<Response> {
    may_view(&user, &page).await?;
    let state = state_of(&page, id).await?;
    Ok(Response::new(docs_interfaces::bytes(&state).await?)
        .with_header("content-type", "application/octet-stream")
        .with_header("x-content-type-options", "nosniff")
        .with_header("cache-control", "private, max-age=31536000, immutable"))
}

#[laravel::input]
#[validate(authenticated)]
pub struct NameVersionInput {
    #[validate(max_length(120))]
    pub name: Option<String>,
}

/// Names a version, which keeps it for good. An empty name lets it go in time.
pub async fn name_version(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Params((_, id)): Params<(u64, u64)>,
    Valid(input): Valid<NameVersionInput>,
) -> laravel::Result<Json<Value>> {
    may_edit(&user, &page).await?;
    let mut state = state_of(&page, id).await?;
    let name = input.name.as_deref().map(str::trim).filter(|name| !name.is_empty());
    update!(state { name }).await?;
    Ok(Json(json!({ "name": name })))
}

/// Makes an earlier version the current one. The state before it stays in the list.
pub async fn restore_version(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Params((_, id)): Params<(u64, u64)>,
) -> laravel::Result<Response> {
    may_edit(&user, &page).await?;
    let state = state_of(&page, id).await?;
    let current = docs_interfaces::of_page(&page).await?.map_or(0, |state| state.version);
    let save = Save {
        file: docs_interfaces::bytes(&state).await?,
        text: None,
        based_on: current,
        replaces: true,
        client: None,
        library_revision: state.library_revision.clone(),
    };
    Ok(saved(docs_interfaces::save(&page, &user, save).await?))
}

#[laravel::input]
#[validate(authenticated)]
pub struct JoinRoomInput {
    /// Names the browser tab.
    #[validate(required, max_length(64))]
    pub sender: String,
    /// The tab lets its person change the design.
    #[serde(default)]
    pub edits: bool,
    /// The design was just replaced, so people go on in a new room.
    #[serde(default)]
    pub fresh: bool,
}

pub async fn join_room(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<JoinRoomInput>,
) -> laravel::Result<Json<Value>> {
    may_view(&user, &page).await?;
    if input.fresh {
        may_edit(&user, &page).await?;
    }
    let is_editor = input.edits && may_edit(&user, &page).await.is_ok();
    let joined = docs_interface_rooms::join(&page, &input.sender, is_editor, input.fresh).await?;
    Ok(Json(json!(joined)))
}

#[laravel::query]
pub struct ReadRoomQuery {
    pub room: String,
    pub reader: String,
    pub after: i64,
}

pub async fn read_room(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Query(query): Query<ReadRoomQuery>,
) -> laravel::Result<Json<Value>> {
    may_view(&user, &page).await?;
    let heard = docs_interface_rooms::read(&page, &query.room, &query.reader, query.after).await?;
    Ok(Json(json!(heard)))
}

#[derive(serde::Deserialize)]
pub struct RoomMessage {
    pub to: Option<String>,
    pub kind: String,
    #[serde(default)]
    pub body: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct SendToRoomInput {
    #[validate(required, max_length(64))]
    pub room: String,
    #[validate(required, max_length(64))]
    pub sender: String,
    /// A list of [`RoomMessage`].
    pub messages: Value,
}

pub async fn send_to_room(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<SendToRoomInput>,
) -> laravel::Result<Json<Value>> {
    let Ok(messages) = serde_json::from_value::<Vec<RoomMessage>>(input.messages) else {
        invalid!(messages => "These messages are not understood.");
    };
    let changes = messages
        .iter()
        .any(|message| docs_interface_rooms::needs_editor(&message.kind));
    if changes {
        may_edit(&user, &page).await?;
    } else {
        may_view(&user, &page).await?;
    }
    let is_valid = |message: &RoomMessage| {
        docs_interface_rooms::is_known(&message.kind) && message.to.as_ref().is_none_or(|to| to.len() <= 64)
    };
    if messages.len() > 100 || !messages.iter().all(is_valid) {
        invalid!(messages => "These messages are not understood.");
    }
    let messages = messages
        .into_iter()
        .map(|RoomMessage { to, kind, body }| NewMessage {
            recipient: to,
            kind,
            body,
        })
        .collect();
    docs_interface_rooms::send(&page, &input.room, &input.sender, messages).await?;
    Ok(Json(json!({ "ok": true })))
}
