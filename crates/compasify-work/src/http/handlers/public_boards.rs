use std::collections::HashMap;

use laravel::http::Created;
use laravel::inertia::{self, props};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::Sometimes;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::actions::issues::create::{CreateIssueParams, create_issue};
use crate::models::{
    IntakeStatus, Issue, IssueType, Priority, Project, ProjectPolicy, PublicBoard, PublicBoardInteraction, Status,
    User, Version, VersionStatus,
};
use crate::services::tiptap;
use compasify_core::services::organization_lifecycle;

fn hash_board_password(pw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(pw.as_bytes());
    hex::encode(hasher.finalize())
}

#[laravel::input]
#[validate(authenticated)]
pub struct StorePublicBoardInput {
    #[validate(required, max_length(80))]
    pub slug: String,
    #[validate(required, max_length(160))]
    pub title: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    #[validate(max_length(24))]
    pub board_mode: Option<String>,
    pub password: Option<String>,
    #[serde(default)]
    pub branding_config: Value,
    #[serde(default = "default_true")]
    pub allow_upvotes: bool,
    #[serde(default)]
    pub allow_comments: bool,
    #[serde(default = "default_true")]
    pub allow_intake: bool,
}

fn default_true() -> bool {
    true
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePublicBoardInput {
    #[validate(required, max_length(160))]
    pub title: Sometimes<String>,
    pub description: Sometimes<Option<String>>,
    pub is_published: Sometimes<bool>,
    pub password: Sometimes<Option<String>>,
    pub allow_upvotes: Sometimes<bool>,
    pub allow_comments: Sometimes<bool>,
    pub allow_intake: Sometimes<bool>,
}

#[laravel::input]
#[validate(anyone)]
pub struct PublicInteractInput {
    pub issue_id: u64,
    #[validate(required, max_length(16))]
    pub kind: String,
    #[validate(max_length(16))]
    pub emoji: Option<String>,
    #[validate(max_length(120))]
    pub author_name: Option<String>,
    #[validate(max_length(255))]
    pub author_email: Option<String>,
    #[validate(max_length(1000))]
    pub body: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
pub struct PublicIntakeInput {
    #[validate(required, max_length(255))]
    pub summary: String,
    #[validate(max_length(4000))]
    pub description: Option<String>,
    #[validate(max_length(120))]
    pub author_name: Option<String>,
    #[validate(max_length(255))]
    pub author_email: Option<String>,
}

pub async fn project_index(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    let boards = PublicBoard::query()
        .filter(PublicBoard::project_id.eq(project.id))
        .order_by(PublicBoard::id.desc())
        .get()
        .await?;
    Ok(Json(json!({ "public_boards": boards })))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<StorePublicBoardInput>,
) -> laravel::Result<Created<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let slug = input.slug.trim().to_lowercase().replace(' ', "-");
    let pw_hash = input
        .password
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(hash_board_password);
    let mode = match input.board_mode.as_deref() {
        Some("board") => "board",
        Some("roadmap") => "roadmap",
        Some("changelog") => "changelog",
        _ => "all",
    };

    let board = create!(PublicBoard {
        organization_id: project.organization_id,
        project_id: project.id,
        slug: &slug,
        title: input.title.trim(),
        description: input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        board_mode: mode,
        is_published: true,
        password_hash: pw_hash.as_deref(),
        branding_config: if input.branding_config.is_object() {
            input.branding_config
        } else {
            json!({})
        },
        allow_upvotes: input.allow_upvotes,
        allow_comments: input.allow_comments,
        allow_intake: input.allow_intake,
        created_by: Some(user.id),
    })
    .await?;

    Ok(Created(json!({ "public_board": board })))
}

pub async fn update_board(
    Authenticated(user): Authenticated<User>,
    project: Project,
    mut board: PublicBoard,
    Valid(input): Valid<UpdatePublicBoardInput>,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    laravel::abort_unless(board.project_id == project.id, 404)?;

    if let Sometimes::Present(title) = input.title {
        update!(board { title: title.trim() }).await?;
    }
    if let Sometimes::Present(description) = input.description {
        update!(board { description }).await?;
    }
    if let Sometimes::Present(is_published) = input.is_published {
        update!(board { is_published }).await?;
    }
    if let Sometimes::Present(pw) = input.password {
        let next_hash = pw
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(hash_board_password);
        update!(board {
            password_hash: next_hash
        })
        .await?;
    }
    if let Sometimes::Present(allow_upvotes) = input.allow_upvotes {
        update!(board { allow_upvotes }).await?;
    }
    if let Sometimes::Present(allow_comments) = input.allow_comments {
        update!(board { allow_comments }).await?;
    }
    if let Sometimes::Present(allow_intake) = input.allow_intake {
        update!(board { allow_intake }).await?;
    }
    Ok(Json(json!({ "public_board": board })))
}

pub async fn approve_comment(
    Authenticated(user): Authenticated<User>,
    project: Project,
    board: PublicBoard,
    mut interaction: PublicBoardInteraction,
) -> laravel::Result<Json<Value>> {
    user.authorize(ProjectPolicy::edit_issues, &project).await?;
    laravel::abort_unless(
        board.project_id == project.id && interaction.public_board_id == board.id,
        404,
    )?;
    update!(interaction { is_approved: true }).await?;
    Ok(Json(json!({ "interaction": interaction })))
}

fn check_public_board_password(board: &PublicBoard, request: &Request) -> bool {
    let Some(ref expected_hash) = board.password_hash else {
        return true;
    };
    let supplied = request.header("x-public-board-password").or_else(|| {
        request.uri().query().and_then(|qs| {
            qs.split('&').find_map(|p| {
                let (k, v) = p.split_once('=')?;
                (k == "password").then_some(v)
            })
        })
    });
    supplied.is_some_and(|pw| hash_board_password(pw) == *expected_hash)
}

/// Unauthenticated Public Roadmap / DeployBoard / Changelog view.
/// Strictly strips ALL security-restricted issues (`security_level_id IS NOT NULL`),
/// pending/declined/merged Inbox items, internal notes, private fields, and PII!
pub async fn show_public(Params(slug): Params<String>, request: Request) -> laravel::Result<Response> {
    let board = PublicBoard::first_where(PublicBoard::slug.eq(&slug) & PublicBoard::is_published.eq(true))
        .await?
        .or_abort(404)?;
    organization_lifecycle::abort_unless_active(board.organization_id).await?;

    if !check_public_board_password(&board, &request) {
        if request.wants_json() && request.header("x-inertia").is_none() {
            return Ok((
                laravel::http::StatusCode::FORBIDDEN,
                Json(json!({ "locked": true, "message": "Password required." })),
            )
                .into_response());
        }
        return Ok(inertia::render(
            "Public/Board",
            props! {
                "locked" => true,
                "board" => json!({ "slug": board.slug, "title": board.title, "description": board.description }),
                "issues" => Vec::<Value>::new(),
                "releases" => Vec::<Value>::new(),
            },
        )
        .into_response());
    }

    let project = Project::find_or_fail(board.project_id).await?;
    let statuses = Status::query()
        .filter(Status::organization_id.eq(project.organization_id))
        .get()
        .await?;
    let status_map: HashMap<u64, &Status> = statuses.iter().map(|s| (s.id, s)).collect();
    let types = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id))
        .get()
        .await?;
    let type_map: HashMap<u64, &IssueType> = types.iter().map(|t| (t.id, t)).collect();
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .get()
        .await?;
    let prio_map: HashMap<u64, &Priority> = priorities.iter().map(|p| (p.id, p)).collect();

    // STRICT SECURITY ISOLATION: exclude security_level_id IS NOT NULL & non-active intake items!
    let public_issues: Vec<Issue> = Issue::query()
        .filter(
            Issue::project_id.eq(project.id)
                & Issue::deleted_at.is_null()
                & Issue::archived_at.is_null()
                & Issue::security_level_id.is_null(),
        )
        .order_by(Issue::id.asc())
        .get()
        .await?
        .into_iter()
        .filter(Issue::is_active_work_item)
        .collect();

    let interactions = PublicBoardInteraction::query()
        .filter(PublicBoardInteraction::public_board_id.eq(board.id))
        .get()
        .await?;

    let issue_dtos: Vec<Value> = public_issues
        .iter()
        .map(|iss| {
            let st = status_map.get(&iss.status_id);
            let it = type_map.get(&iss.issue_type_id);
            let pr = prio_map.get(&iss.priority_id);
            let upvotes = interactions
                .iter()
                .filter(|x| x.issue_id == iss.id && x.kind == "upvote")
                .count();
            let approved_comments: Vec<Value> = interactions
                .iter()
                .filter(|x| x.issue_id == iss.id && x.kind == "comment" && x.is_approved)
                .map(|c| {
                    json!({
                        "id": c.id,
                        "author_name": c.author_name.as_deref().unwrap_or("Guest"),
                        "body": c.body,
                        "created_at": c.created_at,
                    })
                })
                .collect();
            json!({
                "id": iss.id,
                "key": iss.key,
                "summary": iss.summary,
                "status_name": st.map(|s| s.name.as_str()).unwrap_or("Unknown"),
                "status_category": st.map(|s| s.category),
                "issue_type_name": it.map(|t| t.name.as_str()).unwrap_or("Task"),
                "priority_name": pr.map(|p| p.name.as_str()).unwrap_or("Medium"),
                "start_date": iss.start_date,
                "due_date": iss.due_date,
                "upvotes": upvotes,
                "comments": approved_comments,
            })
        })
        .collect();

    let releases: Vec<Value> = Version::query()
        .filter(Version::project_id.eq(project.id) & Version::status.eq(VersionStatus::Released))
        .order_by(Version::release_date.desc())
        .get()
        .await?
        .into_iter()
        .map(|v| {
            json!({
                "id": v.id,
                "name": v.name,
                "description": v.description,
                "release_date": v.release_date,
                "release_notes": v.release_notes,
            })
        })
        .collect();

    let board_dto = json!({
        "slug": board.slug,
        "title": board.title,
        "description": board.description,
        "board_mode": board.board_mode,
        "branding_config": board.branding_config,
        "allow_upvotes": board.allow_upvotes,
        "allow_comments": board.allow_comments,
        "allow_intake": board.allow_intake,
    });

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(json!({
            "locked": false,
            "board": board_dto,
            "issues": issue_dtos,
            "releases": releases,
        }))
        .into_response());
    }

    Ok(inertia::render(
        "Public/Board",
        props! {
            "locked" => false,
            "board" => board_dto,
            "issues" => issue_dtos,
            "releases" => releases,
        },
    )
    .into_response())
}

pub async fn interact_public(Params(slug): Params<String>, request: Request) -> laravel::Result<Created<Value>> {
    let board = PublicBoard::first_where(PublicBoard::slug.eq(&slug) & PublicBoard::is_published.eq(true))
        .await?
        .or_abort(404)?;
    organization_lifecycle::abort_unless_active(board.organization_id).await?;
    laravel::abort_unless(check_public_board_password(&board, &request), 403)?;

    let input = request.validate::<PublicInteractInput>().await?;
    let issue = Issue::find_or_fail(input.issue_id).await?;
    // Strictly block interaction with restricted or non-active issues
    laravel::abort_unless(
        issue.project_id == board.project_id && issue.security_level_id.is_none() && issue.is_active_work_item(),
        404,
    )?;

    let kind = match input.kind.as_str() {
        "upvote" => {
            laravel::abort_unless(board.allow_upvotes, 403)?;
            "upvote"
        }
        "reaction" => {
            laravel::abort_unless(board.allow_upvotes, 403)?;
            "reaction"
        }
        "comment" => {
            laravel::abort_unless(board.allow_comments, 403)?;
            "comment"
        }
        _ => return Err(laravel::abort_with(422, "Unsupported interaction kind.")),
    };

    let interaction = create!(PublicBoardInteraction {
        public_board_id: board.id,
        issue_id: issue.id,
        kind,
        emoji: input.emoji.as_deref(),
        author_name: input.author_name.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        author_email: input.author_email.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        body: input.body.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        is_approved: kind != "comment",
        created_at: laravel::now(),
    })
    .await?;

    Ok(Created(json!({ "interaction": interaction })))
}

/// Public Submit Idea / Feedback on a Public Board -> routes straight into the Project `Inbox`!
pub async fn intake_public(Params(slug): Params<String>, request: Request) -> laravel::Result<Created<Value>> {
    let board = PublicBoard::first_where(PublicBoard::slug.eq(&slug) & PublicBoard::is_published.eq(true))
        .await?
        .or_abort(404)?;
    organization_lifecycle::abort_unless_active(board.organization_id).await?;
    laravel::abort_unless(board.allow_intake && check_public_board_password(&board, &request), 403)?;

    let input = request.validate::<PublicIntakeInput>().await?;
    let project = Project::find_or_fail(board.project_id).await?;
    let reporter_id = project.lead_id.or(board.created_by);
    let reporter = match reporter_id {
        Some(uid) => User::find(uid).await?,
        None => None,
    };
    let reporter = match reporter {
        Some(u) => u,
        None => User::query().order_by(User::id.asc()).first().await?.or_abort(404)?,
    };
    let issue_type_id = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::is_subtask.eq(false))
        .order_by(IssueType::id.asc())
        .first()
        .await?
        .or_abort(404)?
        .id;

    let mut issue = create_issue(CreateIssueParams {
        project: project.clone(),
        reporter,
        issue_type_id,
        status_id: None,
        priority_id: None,
        summary: input.summary.trim().to_owned(),
        description_json: input.description.as_deref().map(tiptap::plain_text_to_doc),
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec!["public-intake".to_owned()],
        component_ids: Vec::new(),
        fix_version_ids: Vec::new(),
        affects_version_ids: Vec::new(),
        automation_depth: 0,
    })
    .await?;

    update!(issue {
        intake_status: Some(IntakeStatus::Pending),
        intake_source: Some("public_board"),
        intake_metadata: json!({
            "public_board_slug": board.slug,
            "author_name": input.author_name,
            "author_email": input.author_email,
        }),
    })
    .await?;

    Ok(Created(json!({
        "issue_id": issue.id,
        "key": issue.key,
        "routed_to": "inbox",
    })))
}
