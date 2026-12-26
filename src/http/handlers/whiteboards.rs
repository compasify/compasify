use std::collections::HashSet;

use laravel::db;
use laravel::http::{Created, Response, StatusCode};
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::actions::issues::create::{CreateIssueParams, create_user_issue};
use crate::http::handlers::page_issue_links::log_page_issue;
use crate::http::handlers::whiteboard_rooms::{
    announce, incoming_elements, keep_version, room_payload, visible_elements,
};
use crate::models::{
    Issue, IssueType, Page, PageContentType, PagePolicy, Project, ProjectPolicy, User, Whiteboard, WhiteboardRoom,
};
use crate::services::docs;
use crate::services::issue_security::IssueSecurityService;
use crate::services::permissions::PermissionService;
use crate::services::tiptap;

const MAX_ELEMENTS: usize = 2000;

#[laravel::query]
pub struct WhiteboardIndexQuery {
    pub board: Option<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StoreWhiteboardInput {
    #[validate(required, max_length(160))]
    pub title: String,
    #[serde(default)]
    pub elements_json: Value,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateWhiteboardInput {
    #[validate(max_length(160))]
    pub title: Option<String>,
    #[serde(default)]
    pub elements_json: Value,
    /// The version the elements were edited from; a save over a newer one is refused.
    pub version: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePageBoardInput {
    pub elements_json: Value,
    pub version: Option<i32>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct StickyToIssueInput {
    #[validate(required, max_length(80))]
    pub sticky_id: String,
    #[validate(required, max_length(255))]
    pub text: String,
    /// Where to create the issue; a project's own board always uses that project.
    pub project_id: Option<u64>,
}

fn checked_elements(elements: Value) -> laravel::Result<Value> {
    let Some(items) = elements.as_array() else {
        invalid!(elements_json => "A whiteboard must be a list of items.");
    };
    if items.len() > MAX_ELEMENTS {
        invalid!(elements_json => "This whiteboard is full. Delete some items or start another one.");
    }
    if items
        .iter()
        .any(|item| item.get("id").and_then(Value::as_str).is_none())
    {
        invalid!(elements_json => "Every whiteboard item needs an id.");
    }
    Ok(elements)
}

/// A whiteboard of a project or of a docs page. Both behave the same; they differ in where the items
/// are kept and in who may see and change them.
pub(super) enum Board {
    Project(Whiteboard),
    Page(Page),
}

impl Board {
    pub(super) fn organization_id(&self) -> u64 {
        match self {
            Self::Project(board) => board.organization_id,
            Self::Page(page) => page.organization_id,
        }
    }

    fn title(&self) -> &str {
        match self {
            Self::Project(board) => &board.title,
            Self::Page(page) => &page.title,
        }
    }

    pub(super) fn elements(&self) -> &[Value] {
        let elements = match self {
            Self::Project(board) => Some(&board.elements_json),
            Self::Page(page) => page.properties.get("whiteboard"),
        };
        elements.and_then(Value::as_array).map_or(&[], Vec::as_slice)
    }

    pub(super) fn version(&self) -> i32 {
        match self {
            Self::Project(board) => board.version,
            Self::Page(page) => page
                .properties
                .get("whiteboard_version")
                .and_then(Value::as_i64)
                .map_or(1, |version| version as i32),
        }
    }

    async fn locked(&self) -> laravel::Result<Self> {
        Ok(match self {
            Self::Project(board) => Self::Project(
                Whiteboard::query()
                    .filter(Whiteboard::id.eq(board.id))
                    .lock_for_update()
                    .first()
                    .await?
                    .or_abort(404)?,
            ),
            Self::Page(page) => Self::Page(
                Page::query()
                    .filter(Page::id.eq(page.id))
                    .lock_for_update()
                    .first()
                    .await?
                    .or_abort(404)?,
            ),
        })
    }

    async fn store(&mut self, elements: Value, user: &User) -> laravel::Result<()> {
        let version = self.version() + 1;
        match self {
            Self::Project(board) => {
                update!(board {
                    elements_json: elements,
                    version
                })
                .await?;
            }
            Self::Page(page) => {
                // Kept as page text so search and Ask AI find what the board says.
                let text = elements
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|el| el["type"] != "stamp")
                    .map(docs::whiteboard_text)
                    .filter(|text| !text.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                let mut properties = page.properties.clone();
                if !properties.is_object() {
                    properties = json!({});
                }
                properties["whiteboard"] = elements;
                properties["whiteboard_version"] = json!(version);
                update!(page {
                    properties,
                    content_stripped: Some(text),
                    updated_by_id: Some(user.id),
                })
                .await?;
            }
        }
        Ok(())
    }

    /// Stores what `change` makes of the current items, if it accepts them. Returns the stored board and
    /// whether it did.
    async fn edit(
        &self,
        user: &User,
        change: impl Fn(&Self, &mut WhiteboardRoom) -> Option<Vec<Value>> + Send + Sync,
    ) -> laravel::Result<(Self, bool)> {
        let room_id = self.room().await?.id;
        let (mut board, accepted, rewritten) = db::transaction(async |_| {
            let mut board = self.locked().await?;
            let mut room = WhiteboardRoom::query()
                .filter(WhiteboardRoom::id.eq(room_id))
                .lock_for_update()
                .first()
                .await?
                .or_abort(404)?;
            let before = board.elements().to_vec();
            // Changed on a copy, as saving only writes what differs from the loaded room.
            let mut next = room.clone();
            let Some(elements) = change(&board, &mut next) else {
                return Ok((board, false, false));
            };
            let private_changed = next.private_items != room.private_items;
            update!(room {
                is_private: next.is_private,
                private_by_id: next.private_by_id,
                private_items: next.private_items,
            })
            .await?;
            let rewritten = elements != before;
            if rewritten {
                keep_version(&room, &before, &elements, user).await?;
            }
            // Private items count too: the same person may have the board open twice.
            if rewritten || private_changed {
                board.store(Value::Array(elements), user).await?;
            }
            Ok((board, true, rewritten))
        })
        .await?;
        if rewritten && let Self::Page(page) = &mut board {
            docs::on_page_content_or_title_changed(page, user.id).await?;
        }
        Ok((board, accepted))
    }

    /// Starts a private round, or ends it and puts what was added during it on the board.
    pub(super) async fn set_private(&self, user: &User, is_private: bool) -> laravel::Result<Self> {
        let (board, _) = self
            .edit(user, |board, room| {
                if room.is_private == is_private {
                    return None;
                }
                let elements = board
                    .elements()
                    .iter()
                    .map(|el| {
                        let full = el["id"].as_str().and_then(|id| room.private_items.get(id));
                        let mut el = full.unwrap_or(el).clone();
                        if let Some(fields) = el.as_object_mut() {
                            fields.remove("private");
                        }
                        el
                    })
                    .collect();
                room.is_private = is_private;
                room.private_by_id = is_private.then_some(user.id);
                room.private_items = json!({});
                Some(elements)
            })
            .await?;
        Ok(board)
    }

    pub(super) async fn replace_all(&self, user: &User, elements: Vec<Value>) -> laravel::Result<Self> {
        Ok(self
            .edit(user, |_, room| (!room.is_private).then(|| elements.clone()))
            .await?
            .0)
    }

    /// The board with the current state of the issues on it that this person may see.
    pub(super) async fn payload(&self, user: &User) -> laravel::Result<Value> {
        let rights = self.rights(user).await?;
        let room = self.room().await?;
        let elements = visible_elements(self.elements(), &room, user);
        let ids: Vec<u64> = elements
            .iter()
            .filter_map(|el| el.get("linked_issue_id").and_then(Value::as_u64))
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        // Older docs boards only kept the key of an issue made from a note.
        let keys: Vec<String> = elements
            .iter()
            .filter(|el| el.get("linked_issue_id").is_none())
            .filter_map(|el| el.get("issue_key").and_then(Value::as_str).map(str::to_owned))
            .collect();
        let mut issues = Vec::new();
        if !ids.is_empty() || !keys.is_empty() {
            let project_ids: Vec<u64> = PermissionService::browsable_projects(user, self.organization_id())
                .await?
                .into_iter()
                .map(|p| p.id)
                .collect();
            let found = Issue::query()
                .filter(
                    (Issue::id.is_in(&ids) | Issue::key.is_in(keys))
                        & Issue::project_id.is_in(&project_ids)
                        & Issue::deleted_at.is_null(),
                )
                .with((Issue::status, Issue::issue_type, Issue::assignee))
                .get()
                .await?;
            issues = IssueSecurityService::filter_visible_issues(user, self.organization_id(), found).await?;
        }
        let elements: Vec<Value> = elements
            .into_iter()
            .map(|mut el| {
                if el.get("linked_issue_id").is_none()
                    && let Some(issue) = issues.iter().find(|issue| el["issue_key"] == issue.key.as_str())
                {
                    el["linked_issue_id"] = json!(issue.id);
                }
                el
            })
            .collect();
        let issues: Vec<Value> = issues
            .iter()
            .map(|issue| {
                json!({
                    "id": issue.id,
                    "key": issue.key,
                    "project_id": issue.project_id,
                    "summary": issue.summary,
                    "status": *issue.status,
                    "issue_type": *issue.issue_type,
                    "assignee": issue.assignee.as_ref().map(|u| u.to_summary()),
                })
            })
            .collect();
        let mut payload = json!({
            "whiteboard": {
                "id": match self { Self::Project(board) => board.id, Self::Page(page) => page.id },
                "title": self.title(),
                "version": self.version(),
                "elements_json": elements,
            },
            "issues": issues,
            "room": room_payload(&room, self, user, rights).await?,
        });
        if let Self::Page(page) = self {
            payload["page"] = json!({
                "approval_status": page.approval_status,
                "edited_after_approval": page.edited_after_approval,
                "updated_at": page.updated_at,
            });
        }
        Ok(payload)
    }

    /// Replaces the items, unless they were edited from an older version than the stored one.
    async fn save_response(&self, elements: Value, version: Option<i32>, user: &User) -> laravel::Result<Response> {
        let elements = checked_elements(elements)?;
        let (board, saved) = self
            .edit(user, |board, room| {
                if version.is_some_and(|version| version != board.version()) {
                    return None;
                }
                let incoming = elements.as_array().cloned().unwrap_or_default();
                let (elements, private_items) = incoming_elements(incoming, board.elements(), room, user);
                room.private_items = private_items;
                Some(elements)
            })
            .await?;
        if saved {
            announce(&board.room().await?, Some(board.version())).await;
        }
        let status = if saved { StatusCode::OK } else { StatusCode::CONFLICT };
        Ok((status, Json(board.payload(user).await?)).into_response())
    }

    /// Creates an issue from a note and turns the note into a live link to it.
    async fn note_to_issue(
        &self,
        user: &User,
        project: Project,
        input: StickyToIssueInput,
    ) -> laravel::Result<Created<Value>> {
        user.authorize(ProjectPolicy::create_issues, &project).await?;
        let is_note = |el: &Value| el.get("id").and_then(Value::as_str) == Some(input.sticky_id.as_str());
        let note = self.elements().iter().find(|el| is_note(el)).cloned().or_abort(404)?;
        if note.get("private").is_some_and(|private| private == true) {
            invalid!(sticky_id => "End private mode before turning this note into an issue.");
        }
        if note.get("linked_issue_id").is_some_and(Value::is_u64) || note.get("issue_key").is_some_and(Value::is_string)
        {
            return Err(laravel::abort_with(409, "This note already has an issue."));
        }

        let summary = input.text.trim().to_owned();
        let full_text = note.get("text").and_then(Value::as_str).unwrap_or_default().trim();
        let origin = format!("Created from whiteboard '{}'", self.title());
        let description = if full_text.is_empty() || full_text == summary {
            origin
        } else {
            format!("{full_text}\n\n{origin}")
        };
        let issue_type = IssueType::default_for_project(&project, "task").await?.or_abort(422)?;

        let issue = create_user_issue(CreateIssueParams {
            project,
            reporter: user.clone(),
            issue_type_id: issue_type.id,
            status_id: None,
            priority_id: None,
            summary,
            description_json: Some(tiptap::plain_text_to_doc(&description)),
            assignee_id: None,
            team_id: None,
            parent_id: None,
            epic_id: None,
            story_points: None,
            original_estimate_minutes: None,
            start_date: None,
            due_date: None,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        })
        .await?;
        if let Self::Page(page) = self {
            log_page_issue(page, &issue, user).await?;
        }

        let (board, _) = self
            .edit(user, |board, _| {
                let mut elements = board.elements().to_vec();
                for el in elements.iter_mut().filter(|el| is_note(el)) {
                    el["linked_issue_id"] = json!(issue.id);
                    el["issue_key"] = json!(issue.key);
                }
                Some(elements)
            })
            .await?;
        announce(&board.room().await?, Some(board.version())).await;
        let mut payload = board.payload(user).await?;
        payload["issue"] = json!(issue);
        Ok(Created(payload))
    }
}

/// Whether this person may open the board a room belongs to.
pub async fn can_view_room(user: &User, room: &WhiteboardRoom) -> laravel::Result<bool> {
    Ok(match Board::of_room(room).await? {
        Board::Project(board) => {
            let project = Project::find_or_fail(board.project_id).await?;
            user.can(ProjectPolicy::browse, &project).await?
        }
        Board::Page(page) => !page.is_deleted() && user.can(PagePolicy::view, &page).await?,
    })
}

/// The page as a board, once its content type is known to be one.
fn page_board(page: Page) -> laravel::Result<Board> {
    if page.content_type != PageContentType::Whiteboard {
        invalid!(whiteboard => "This page is not a whiteboard.");
    }
    Ok(Board::Page(page))
}

/// Whoever made the board, and project administrators, may delete it.
async fn can_delete(user: &User, project: &Project, board: &Whiteboard) -> laravel::Result<bool> {
    Ok(user.can(ProjectPolicy::edit_issues, project).await?
        && (board.created_by == Some(user.id) || user.can(ProjectPolicy::administer, project).await?))
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<WhiteboardIndexQuery>,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let boards = Whiteboard::query()
        .filter(Whiteboard::project_id.eq(project.id))
        .order_by(Whiteboard::updated_at.desc())
        .get()
        .await?;
    let can_edit = user.can(ProjectPolicy::edit_issues, &project).await?;
    let can_create_issues = user.can(ProjectPolicy::create_issues, &project).await?;

    let mut list = Vec::with_capacity(boards.len());
    for board in &boards {
        list.push(json!({
            "id": board.id,
            "title": board.title,
            "updated_at": board.updated_at,
            "can_delete": can_delete(&user, &project, board).await?,
        }));
    }
    let open = query
        .board
        .and_then(|id| boards.iter().find(|b| b.id == id))
        .or(boards.first());
    let board = match open {
        Some(board) => Some(Board::Project(board.clone()).payload(&user).await?),
        None => None,
    };

    Ok(inertia::render(
        "Projects/Whiteboard",
        props! {
            "project" => project,
            "whiteboards" => list,
            "board" => board,
            "canEdit" => can_edit,
            "canCreateIssues" => can_create_issues,
        },
    )
    .into_response())
}

pub async fn show(Authenticated(user): Authenticated<User>, whiteboard: Whiteboard) -> laravel::Result<Json<Value>> {
    let project = Project::find_or_fail(whiteboard.project_id).await?;
    user.authorize(ProjectPolicy::browse, &project).await?;
    Ok(Json(Board::Project(whiteboard).payload(&user).await?))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StoreWhiteboardInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    let elements = match input.elements_json {
        Value::Null => json!([]),
        elements => checked_elements(elements)?,
    };
    let board = create!(Whiteboard {
        organization_id: project.organization_id,
        project_id: project.id,
        title: input.title.trim(),
        elements_json: elements,
        viewport_json: json!({}),
        version: 1,
        created_by: Some(user.id),
    })
    .await?;
    Ok(Created(json!({ "whiteboard": board })))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut whiteboard: Whiteboard,
    Valid(input): Valid<UpdateWhiteboardInput>,
) -> laravel::Result<Response> {
    let project = Project::find_or_fail(whiteboard.project_id).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    if let Some(title) = input.title.as_deref().map(str::trim) {
        if title.is_empty() {
            invalid!(title => "Title is required.");
        }
        update!(whiteboard { title }).await?;
    }
    let board = Board::Project(whiteboard);
    if input.elements_json.is_array() {
        return board.save_response(input.elements_json, input.version, &user).await;
    }
    Ok(Json(board.payload(&user).await?).into_response())
}

pub async fn destroy(Authenticated(user): Authenticated<User>, whiteboard: Whiteboard) -> laravel::Result<Json<Value>> {
    let project = Project::find_or_fail(whiteboard.project_id).await?;
    user.authorize(ProjectPolicy::browse, &project).await?;
    if !can_delete(&user, &project, &whiteboard).await? {
        return Err(laravel::abort_with(
            403,
            "Only the person who created this whiteboard or a project administrator can delete it.",
        ));
    }
    whiteboard.delete().await?;
    Ok(Json(json!({ "deleted": true })))
}

pub async fn sticky_to_issue(
    Authenticated(user): Authenticated<User>,
    whiteboard: Whiteboard,
    Valid(input): Valid<StickyToIssueInput>,
) -> laravel::Result<Created<Value>> {
    let project = Project::find_or_fail(whiteboard.project_id).await?;
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    Board::Project(whiteboard).note_to_issue(&user, project, input).await
}

pub async fn show_page(Authenticated(user): Authenticated<User>, page: Page) -> laravel::Result<Json<Value>> {
    user.authorize(PagePolicy::view, &page).await?;
    Ok(Json(page_board(page)?.payload(&user).await?))
}

pub async fn update_page(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<UpdatePageBoardInput>,
) -> laravel::Result<Response> {
    user.authorize(PagePolicy::update, &page).await?;
    page_board(page)?
        .save_response(input.elements_json, input.version, &user)
        .await
}

pub async fn page_sticky_to_issue(
    Authenticated(user): Authenticated<User>,
    page: Page,
    Valid(input): Valid<StickyToIssueInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(PagePolicy::update, &page).await?;
    let project = match input.project_id {
        Some(id) => Project::find(id).await?,
        None => page.project().await?,
    };
    let Some(project) = project.filter(|project| project.organization_id == page.organization_id) else {
        invalid!(project_id => "Choose the project for the new issue.");
    };
    page_board(page)?.note_to_issue(&user, project, input).await
}
