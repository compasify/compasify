use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use serde_json::json;

use crate::host::current as work_host;
use crate::models::{
    Board, BoardColumn, BoardQuickFilter, BoardType, DefaultAssignee, NotificationScheme, Organization,
    OrganizationMember, PermissionScheme, Project, ProjectCategory, ProjectRole, ProjectRoleAssignment,
    ProjectTemplate, Status, StatusCategory, SubjectType, SwimlaneBy, User, WorkflowScheme,
};

pub struct CreateProjectParams<'a> {
    pub organization: &'a Organization,
    pub creator: &'a User,
    pub key: &'a str,
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub template: ProjectTemplate,
    pub lead_id: Option<u64>,
    pub default_assignee: DefaultAssignee,
    pub avatar_color: Option<&'a str>,
    pub permission_scheme_id: Option<u64>,
    pub category_id: Option<u64>,
    pub notification_scheme_id: Option<u64>,
}

pub async fn create_project(params: CreateProjectParams<'_>) -> laravel::Result<Project> {
    Box::pin(create_project_inner(params, true)).await
}

/// Sync never grants roles inferred from imported metadata, including to a project lead.
pub async fn create_sync_project(params: CreateProjectParams<'_>) -> laravel::Result<Project> {
    params
        .creator
        .authorize(crate::models::OrganizationPolicy::create_project, params.organization)
        .await?;
    Box::pin(create_project_inner(params, false)).await
}

async fn create_project_inner(params: CreateProjectParams<'_>, assign_admin: bool) -> laravel::Result<Project> {
    let org = params.organization;
    let key = params.key.trim().to_uppercase();

    let key_taken = Project::query()
        .filter(Project::organization_id.eq(org.id) & Project::key.eq(&key))
        .exists()
        .await?;
    if key_taken {
        invalid!(key => "A project with this key already exists in this organization.");
    }

    let scheme_id = if let Some(sid) = params.permission_scheme_id {
        let valid_scheme = PermissionScheme::query()
            .filter(PermissionScheme::id.eq(sid) & PermissionScheme::organization_id.eq(org.id))
            .exists()
            .await?;
        if !valid_scheme {
            invalid!(permission_scheme_id => "Invalid permission scheme for this organization.");
        }
        sid
    } else {
        PermissionScheme::first_where(
            PermissionScheme::organization_id.eq(org.id) & PermissionScheme::is_default.eq(true),
        )
        .await?
        .or_abort(500)?
        .id
    };

    work_host().ensure_organization_metadata_defaults(org.id).await?;

    let notification_scheme_id = if let Some(nsid) = params.notification_scheme_id {
        let valid_ns = NotificationScheme::query()
            .filter(NotificationScheme::id.eq(nsid) & NotificationScheme::organization_id.eq(org.id))
            .exists()
            .await?;
        if !valid_ns {
            invalid!(notification_scheme_id => "Invalid notification scheme for this organization.");
        }
        Some(nsid)
    } else {
        NotificationScheme::first_where(
            NotificationScheme::organization_id.eq(org.id) & NotificationScheme::is_default.eq(true),
        )
        .await?
        .map(|s| s.id)
    };

    let workflow_scheme_id =
        WorkflowScheme::first_where(WorkflowScheme::organization_id.eq(org.id) & WorkflowScheme::is_default.eq(true))
            .await?
            .map(|s| s.id);

    if let Some(cid) = params.category_id {
        let valid_cat = ProjectCategory::query()
            .filter(ProjectCategory::id.eq(cid) & ProjectCategory::organization_id.eq(org.id))
            .exists()
            .await?;
        if !valid_cat {
            invalid!(category_id => "Invalid project category for this organization.");
        }
    }

    let lead_id = params.lead_id.unwrap_or(params.creator.id);
    let lead_in_org = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(lead_id))
        .exists()
        .await?;
    if !lead_in_org {
        invalid!(lead_id => "Project lead must be a member of the organization.");
    }

    let project = db::transaction(async |_| {
        crate::services::workflow_engine::WorkflowEngine::validate_assignment(org.id, workflow_scheme_id).await?;
        let project = create!(Project {
            organization_id: org.id,
            key: &key,
            name: params.name.trim(),
            description: params.description.map(str::trim).filter(|d| !d.is_empty()),
            template: params.template,
            lead_id: Some(lead_id),
            default_assignee: params.default_assignee,
            avatar_color: params.avatar_color.unwrap_or("#0C66E4"),
            permission_scheme_id: scheme_id,
            category_id: params.category_id,
            notification_scheme_id,
            workflow_scheme_id,
        })
        .await?;

        if assign_admin
            && let Some(admin_role) = ProjectRole::first_where(
                ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Administrators"),
            )
            .await?
        {
            create!(ProjectRoleAssignment {
                project_id: project.id,
                project_role_id: admin_role.id,
                subject_type: SubjectType::User,
                subject_id: params.creator.id,
            })
            .await?;

            if lead_id != params.creator.id {
                create!(ProjectRoleAssignment {
                    project_id: project.id,
                    project_role_id: admin_role.id,
                    subject_type: SubjectType::User,
                    subject_id: lead_id,
                })
                .await?;
            }
        }

        create_default_board_for_project(&project).await?;
        work_host()
            .ensure_project_docs_space(&project, params.creator.id)
            .await?;

        Ok(project)
    })
    .await?;

    Ok(project)
}

pub async fn create_default_board_for_project(project: &Project) -> laravel::Result<Board> {
    Box::pin(create_default_board_for_project_inner(project)).await
}

async fn create_default_board_for_project_inner(project: &Project) -> laravel::Result<Board> {
    let board_type = match project.template {
        ProjectTemplate::Scrum => BoardType::Scrum,
        ProjectTemplate::Kanban => BoardType::Kanban,
    };
    let board_name = format!("{} Board", project.key);
    let board = create!(Board {
        organization_id: project.organization_id,
        project_id: Some(project.id),
        name: &board_name,
        board_type,
        swimlane_by: SwimlaneBy::None,
        swimlane_queries: json!([]),
        is_default: true,
        position: 0,
        card_layout: json!({
            "show_key": true,
            "show_assignee": true,
            "show_priority": true,
            "show_story_points": true,
            "show_labels": true,
            "show_epic": true,
            "show_due_date": true,
        }),
    })
    .await?;

    let statuses = Status::query()
        .filter(Status::organization_id.eq(project.organization_id))
        .order_by(Status::id)
        .get()
        .await?;

    let todo_ids: Vec<u64> = statuses
        .iter()
        .filter(|s| s.category == StatusCategory::ToDo)
        .map(|s| s.id)
        .collect();
    let in_prog_ids: Vec<u64> = statuses
        .iter()
        .filter(|s| s.category == StatusCategory::InProgress)
        .map(|s| s.id)
        .collect();
    let done_ids: Vec<u64> = statuses
        .iter()
        .filter(|s| s.category == StatusCategory::Done)
        .map(|s| s.id)
        .collect();

    for (pos, (name, ids)) in [("To Do", todo_ids), ("In Progress", in_prog_ids), ("Done", done_ids)]
        .into_iter()
        .enumerate()
    {
        create!(BoardColumn {
            board_id: board.id,
            name,
            position: pos as i32,
            status_ids: json!(ids),
        })
        .await?;
    }

    let quick_filters = [
        (
            "Only My Issues",
            json!({ "preset": "only_my_issues" }),
            Some("assignee = currentUser()"),
        ),
        (
            "Recently Updated",
            json!({ "preset": "recently_updated" }),
            Some("updated >= -24h"),
        ),
        (
            "Blocked",
            json!({ "preset": "blocked" }),
            Some("issueLinkType = \"is blocked by\""),
        ),
    ];
    for (pos, (name, filter_spec, jql)) in quick_filters.into_iter().enumerate() {
        create!(BoardQuickFilter {
            board_id: board.id,
            name,
            filter_spec,
            jql,
            position: pos as i32,
        })
        .await?;
    }

    Ok(board)
}

pub async fn ensure_project_default_board(project: &Project) -> laravel::Result<Board> {
    if let Some(board) = Board::query()
        .filter(Board::project_id.eq(project.id))
        .order_by(Board::is_default.desc())
        .order_by(Board::position.asc())
        .order_by(Board::id.asc())
        .first()
        .await?
    {
        return Ok(board);
    }
    work_host()
        .ensure_organization_metadata_defaults(project.organization_id)
        .await?;
    create_default_board_for_project(project).await
}
