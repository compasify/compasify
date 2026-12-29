use laravel::db;
use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage::FileResponse;
use laravel::validation::{Sometimes, invalid};
use serde::Serialize;
use serde_json::Value;

use crate::actions::organizations::bootstrap::{ensure_organization_metadata_defaults, ensure_user_has_organization};
use crate::actions::projects::create::{CreateProjectParams, create_project, ensure_project_default_board};
use crate::actions::projects::from_template::{CreateProjectFromTemplateParams, create_project_from_template};
use crate::http::handlers::project_fields::is_field_enabled_in_project;
use crate::models::{
    Attachment, AutomationRule, AutomationRuleRun, BoardQuickFilter, ChatConnection, ChatProjectChannel,
    CiAlertReceiver, ConfluenceInstance, ConfluenceSpaceMapping, CustomField, CustomFieldEntityScope, DefaultAssignee,
    DevIntegration, FieldScreenScheme, GitLabInstance, GitLabRepoMapping, GovernanceBundle, GovernanceBundleProject,
    GovernanceBundleSyncRun, Group, Issue, IssueSecurityScheme, IssueType, MailIngestConfig, NotificationScheme,
    Organization, OrganizationMember, OrganizationPolicy, PermissionScheme, PluginInstallation, Priority, Project,
    ProjectAccessLevel, ProjectAccessRequest, ProjectCategory, ProjectEmailAuditLog, ProjectPolicy, ProjectRole,
    ProjectRoleAssignment, ProjectTemplate, SubjectType, User, Workflow, WorkflowScheme,
};
use crate::services::audit_logger::AuditLogger;
use crate::services::enterprise_integrations::{
    chat_connection_to_dto, chat_project_channel_to_dto, ci_alert_receiver_to_dto, confluence_instance_to_dto,
    confluence_space_mapping_to_dto, gitlab_instance_to_dto, gitlab_repo_mapping_to_dto,
};
use crate::services::file_storage;
use crate::services::permissions::PermissionService;
use crate::support::project_blueprints;

#[derive(Serialize)]
pub struct ProjectListItem {
    pub id: u64,
    pub parent_project_id: Option<u64>,
    pub inherit_members: bool,
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub template: ProjectTemplate,
    pub blueprint_key: Option<String>,
    pub access_level: ProjectAccessLevel,
    pub enabled_views: Value,
    pub background: Option<String>,
    pub view_config: Value,
    pub avatar_color: String,
    pub avatar_url: Option<String>,
    pub lead_name: Option<String>,
    pub category_name: Option<String>,
    pub permission_scheme_id: u64,
    pub notification_scheme_id: Option<u64>,
    pub archived_at: Option<laravel::time::Timestamp>,
}

pub use compasify_core::models::RoleAssignmentDto;

#[laravel::input]
#[validate(authenticated)]
pub struct CreateProjectInput {
    #[transform(uppercase)]
    #[validate(required, min_length(2), max_length(10), alpha_num)]
    pub key: String,
    #[validate(required, max_length(120))]
    pub name: String,
    #[validate(max_length(1000))]
    pub description: Option<String>,
    #[serde(default = "default_template")]
    pub template: ProjectTemplate,
    pub blueprint_key: Option<String>,
    /// Scrum or Kanban board for a template project; defaults to the template's own model.
    pub board_type: Option<ProjectTemplate>,
    pub access_level: Option<ProjectAccessLevel>,
    pub seed_sample_data: Option<bool>,
    pub lead_id: Option<u64>,
    #[serde(default = "default_assignee")]
    pub default_assignee: DefaultAssignee,
    #[validate(max_length(24))]
    pub avatar_color: Option<String>,
    pub permission_scheme_id: Option<u64>,
    pub category_id: Option<u64>,
    pub notification_scheme_id: Option<u64>,
    pub parent_project_id: Option<u64>,
    #[serde(default)]
    pub inherit_members: bool,
}

fn default_template() -> ProjectTemplate {
    ProjectTemplate::Scrum
}

fn default_assignee() -> DefaultAssignee {
    DefaultAssignee::Unassigned
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProjectSettingsInput {
    #[validate(required, max_length(120))]
    pub name: Sometimes<String>,
    #[validate(max_length(1000))]
    pub description: Sometimes<Option<String>>,
    pub lead_id: Sometimes<Option<u64>>,
    pub default_assignee: Sometimes<DefaultAssignee>,
    #[validate(max_length(24))]
    pub avatar_color: Sometimes<String>,
    pub permission_scheme_id: Sometimes<u64>,
    pub category_id: Sometimes<Option<u64>>,
    pub notification_scheme_id: Sometimes<Option<u64>>,
    pub workflow_scheme_id: Sometimes<Option<u64>>,
    pub field_screen_scheme_id: Sometimes<Option<u64>>,
    pub issue_security_scheme_id: Sometimes<Option<u64>>,
    pub issue_type_ids: Sometimes<Option<Vec<u64>>>,
    pub parent_project_id: Sometimes<Option<u64>>,
    pub inherit_members: Sometimes<bool>,
    pub background: Sometimes<Option<String>>,
    pub feature_flags: Sometimes<Value>,
    pub work_type_settings: Sometimes<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UploadProjectAvatarInput {
    #[validate(required, image, max_kilobytes(2048))]
    pub avatar: UploadedFile,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UploadProjectBackgroundInput {
    #[validate(required, image, max_kilobytes(5120))]
    pub background: UploadedFile,
}

#[laravel::query]
pub struct DestroyProjectQuery {
    pub confirm_key: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DestroyProjectInput {
    pub confirm_key: Option<String>,
}

const VALID_BACKGROUND_PRESETS: &[&str] = &[
    "ocean", "emerald", "sunset", "violet", "slate", "graphite", "grid", "aqua",
];

fn is_valid_hex_color(s: &str) -> bool {
    let Some(hex) = s.strip_prefix('#') else {
        return false;
    };
    (hex.len() == 3 || hex.len() == 6) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_valid_photo_background(s: &str) -> bool {
    let Some(slug) = s.strip_prefix("photo:") else {
        return false;
    };
    !slug.is_empty()
        && slug.len() <= 32
        && slug
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The stored file behind an uploaded background: `custom:7-abc.png` is on the local disk and
/// `custom:s3:7-abc.png` is in the bucket.
pub fn custom_background_file(background: Option<&str>) -> Option<String> {
    let (disk_name, name) = file_storage::split_reference(background?.strip_prefix("custom:")?);
    let is_safe = !name.is_empty() && !name.contains(['/', '\\']) && !name.contains("..");
    is_safe.then(|| file_storage::file_reference(disk_name, &format!("project-backgrounds/{name}")))
}

fn normalize_project_background(raw: Option<String>) -> laravel::Result<Option<String>> {
    let Some(val) = raw else {
        return Ok(None);
    };
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let lower = trimmed.to_ascii_lowercase();
    if VALID_BACKGROUND_PRESETS.contains(&lower.as_str()) {
        return Ok(Some(lower));
    }
    if is_valid_photo_background(&lower) {
        return Ok(Some(lower));
    }
    if is_valid_hex_color(trimmed) {
        return Ok(Some(trimmed.to_owned()));
    }
    invalid!(background => "Invalid project background preset or hex color.");
}

pub async fn index(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    let projects = Project::query()
        .filter(Project::organization_id.eq(org.id))
        .order_by(Project::name)
        .get()
        .await?;

    let mut browsable_projects = Vec::new();
    let mut items = Vec::new();
    for mut p in projects {
        if !PermissionService::can_project(&user, &p, crate::models::ProjectPermission::BrowseProjects).await? {
            continue;
        }
        browsable_projects.push(p.clone());
        p.load((Project::lead, Project::category)).await?;
        let avatar_url = p.avatar_url();
        items.push(ProjectListItem {
            id: p.id,
            parent_project_id: p.parent_project_id,
            inherit_members: p.inherit_members,
            key: p.key,
            name: p.name,
            description: p.description,
            template: p.template,
            blueprint_key: p.blueprint_key,
            access_level: p.access_level,
            enabled_views: p.enabled_views,
            background: p.background,
            view_config: p.view_config,
            avatar_url,
            avatar_color: p.avatar_color,
            lead_name: p.lead.as_ref().map(|l| l.name.clone()),
            category_name: p.category.as_ref().map(|c| c.name.clone()),
            permission_scheme_id: p.permission_scheme_id,
            notification_scheme_id: p.notification_scheme_id,
            archived_at: p.archived_at,
        });
    }

    let rollups = crate::services::project_hierarchy::project_tree_rollups(org.id, &browsable_projects).await?;

    Ok(inertia::render(
        "Projects/Index",
        props! {
            "organization" => org,
            "projects" => items,
            "projectTreeRollups" => rollups,
        },
    ))
}

pub async fn tree(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Response> {
    let org = ensure_user_has_organization(&mut user).await?;
    let browsable = PermissionService::browsable_projects(&user, org.id).await?;
    let rollups = crate::services::project_hierarchy::project_tree_rollups(org.id, &browsable).await?;
    let nodes: Vec<serde_json::Value> = browsable
        .into_iter()
        .map(|p| {
            let r = rollups.get(&p.id);
            serde_json::json!({
                "id": p.id,
                "key": p.key,
                "name": p.name,
                "parent_project_id": p.parent_project_id,
                "inherit_members": p.inherit_members,
                "direct_issue_count": r.map_or(0, |x| x.direct_issue_count),
                "rolled_up_issue_count": r.map_or(0, |x| x.rolled_up_issue_count),
                "direct_spent_minutes": r.map_or(0, |x| x.direct_spent_minutes),
                "rolled_up_spent_minutes": r.map_or(0, |x| x.rolled_up_spent_minutes),
                "subproject_count": r.map_or(0, |x| x.subproject_count),
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "projects": nodes })).into_response())
}

pub async fn create(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Page> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::create_project, &org).await?;
    ensure_organization_metadata_defaults(org.id).await?;
    let can_manage_schemes = user.can(OrganizationPolicy::manage_schemes, &org).await?;

    let schemes = PermissionScheme::query()
        .filter(PermissionScheme::organization_id.eq(org.id))
        .order_by(PermissionScheme::id)
        .get()
        .await?;

    let categories = ProjectCategory::query()
        .filter(ProjectCategory::organization_id.eq(org.id))
        .order_by(ProjectCategory::name)
        .get()
        .await?;

    let notification_schemes = NotificationScheme::query()
        .filter(NotificationScheme::organization_id.eq(org.id))
        .order_by(NotificationScheme::id)
        .get()
        .await?;

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let users: Vec<_> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    let blueprints = project_blueprints::merged_blueprints_dto(org.id).await?;

    Ok(inertia::render(
        "Projects/Create",
        props! {
            "organization" => org,
            "canManageSchemes" => can_manage_schemes,
            "schemes" => schemes,
            "categories" => categories,
            "notificationSchemes" => notification_schemes,
            "users" => users,
            "blueprints" => blueprints,
        },
    ))
}

pub async fn store(
    Authenticated(mut user): Authenticated<User>,
    Valid(mut input): Valid<CreateProjectInput>,
) -> laravel::Result<Redirect> {
    let org = ensure_user_has_organization(&mut user).await?;
    user.authorize(OrganizationPolicy::create_project, &org).await?;

    // Older galleries always submit both defaults. Normalize them to omission
    // so creation resolves the defaults itself, never a stale caller override.
    if let Some(id) = input.permission_scheme_id
        && PermissionScheme::query()
            .filter(
                PermissionScheme::organization_id.eq(org.id)
                    & PermissionScheme::id.eq(id)
                    & PermissionScheme::is_default.eq(true),
            )
            .exists()
            .await?
    {
        input.permission_scheme_id = None;
    }
    if let Some(id) = input.notification_scheme_id
        && NotificationScheme::query()
            .filter(
                NotificationScheme::organization_id.eq(org.id)
                    & NotificationScheme::id.eq(id)
                    & NotificationScheme::is_default.eq(true),
            )
            .exists()
            .await?
    {
        input.notification_scheme_id = None;
    }
    if input.permission_scheme_id.is_some() || input.notification_scheme_id.is_some() {
        user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    }
    let use_blueprint = input.blueprint_key.as_deref().is_some_and(|k| !k.trim().is_empty())
        || input.access_level.is_some()
        || input.seed_sample_data == Some(true);

    if let Some(ppid) = input.parent_project_id {
        crate::services::project_hierarchy::validate_parent_project(org.id, None, ppid).await?;
    }

    let mut project = if use_blueprint {
        let bp_key = input
            .blueprint_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("blank");
        create_project_from_template(CreateProjectFromTemplateParams {
            organization: &org,
            creator: &user,
            key: &input.key,
            name: &input.name,
            description: input.description.as_deref(),
            blueprint_key: bp_key,
            template_override: input.board_type.or((bp_key == "blank").then_some(input.template)),
            access_level: input.access_level.unwrap_or(ProjectAccessLevel::Open),
            lead_id: input.lead_id,
            default_assignee: input.default_assignee,
            avatar_color: input.avatar_color.as_deref(),
            permission_scheme_id: input.permission_scheme_id,
            category_id: input.category_id,
            notification_scheme_id: input.notification_scheme_id,
            seed_sample_data: input.seed_sample_data.unwrap_or(false),
        })
        .await?
    } else {
        create_project(CreateProjectParams {
            organization: &org,
            creator: &user,
            key: &input.key,
            name: &input.name,
            description: input.description.as_deref(),
            template: input.template,
            lead_id: input.lead_id,
            default_assignee: input.default_assignee,
            avatar_color: input.avatar_color.as_deref(),
            permission_scheme_id: input.permission_scheme_id,
            category_id: input.category_id,
            notification_scheme_id: input.notification_scheme_id,
        })
        .await?
    };

    if input.parent_project_id.is_some() || input.inherit_members {
        update!(project {
            parent_project_id: input.parent_project_id,
            inherit_members: input.inherit_members,
        })
        .await?;
    }

    let _ = AuditLogger::record(
        org.id,
        Some(user.id),
        "projects",
        "project.created",
        Some("Project"),
        Some(project.id),
        format!("Created project {} ({})", project.name, project.key),
        serde_json::json!({ "key": project.key, "blueprint_key": project.blueprint_key }),
        None,
    )
    .await;

    inertia::flash("toast", format!("Project {} created.", project.key))?;
    if use_blueprint {
        Ok(redirect!(crate::http::handlers::boards::show, &project))
    } else {
        Ok(redirect!(settings, &project))
    }
}

pub async fn settings(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<Page> {
    user.authorize(ProjectPolicy::browse, &project).await?;
    ensure_organization_metadata_defaults(project.organization_id).await?;
    let can_administer = user.can(ProjectPolicy::administer, &project).await?;
    let can_manage_schemes = can_administer
        && user
            .can(
                OrganizationPolicy::manage_schemes,
                &Organization::find_or_fail(project.organization_id).await?,
            )
            .await?;

    let schemes = PermissionScheme::query()
        .filter(PermissionScheme::organization_id.eq(project.organization_id))
        .order_by(PermissionScheme::id)
        .get()
        .await?;

    let categories = ProjectCategory::query()
        .filter(ProjectCategory::organization_id.eq(project.organization_id))
        .order_by(ProjectCategory::name)
        .get()
        .await?;

    let notification_schemes_raw = NotificationScheme::query()
        .filter(NotificationScheme::organization_id.eq(project.organization_id))
        .with(NotificationScheme::rules)
        .order_by(NotificationScheme::id)
        .get()
        .await?;
    let notification_schemes: Vec<serde_json::Value> = notification_schemes_raw
        .into_iter()
        .map(|s| {
            serde_json::json!({
                "id": s.id,
                "organization_id": s.organization_id,
                "name": s.name,
                "description": s.description,
                "is_default": s.is_default,
                "rules": s.rules.to_vec(),
            })
        })
        .collect();

    let workflow_schemes_raw = WorkflowScheme::query()
        .filter(WorkflowScheme::organization_id.eq(project.organization_id))
        .with(WorkflowScheme::entries)
        .order_by(WorkflowScheme::id)
        .get()
        .await?;
    let workflow_schemes: Vec<serde_json::Value> = workflow_schemes_raw
        .iter()
        .map(|ws| {
            serde_json::json!({
                "id": ws.id,
                "organization_id": ws.organization_id,
                "name": ws.name,
                "description": ws.description,
                "is_default": ws.is_default,
                "entries": ws.entries.to_vec(),
            })
        })
        .collect();

    let field_screen_schemes = FieldScreenScheme::query()
        .filter(FieldScreenScheme::organization_id.eq(project.organization_id))
        .order_by(FieldScreenScheme::id)
        .get()
        .await?;

    let issue_security_schemes = IssueSecurityScheme::query()
        .filter(IssueSecurityScheme::organization_id.eq(project.organization_id))
        .order_by(IssueSecurityScheme::id)
        .get()
        .await?;

    let issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(project.organization_id))
        .order_by(IssueType::hierarchy_level.desc())
        .order_by(IssueType::id)
        .get()
        .await?;

    let roles = ProjectRole::query()
        .filter(ProjectRole::organization_id.eq(project.organization_id))
        .order_by(ProjectRole::id)
        .get()
        .await?;

    let groups = Group::query()
        .filter(Group::organization_id.eq(project.organization_id))
        .order_by(Group::name)
        .get()
        .await?;

    let org_members = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(project.organization_id))
        .with(OrganizationMember::user)
        .get()
        .await?;
    let can_manage_agents = can_administer && org_members.iter().any(|m| m.user_id == user.id && m.role.is_admin());
    let users: Vec<_> = org_members.into_iter().map(|m| m.user.to_summary()).collect();

    let assignments = ProjectRoleAssignment::query()
        .filter(ProjectRoleAssignment::project_id.eq(project.id))
        .with(ProjectRoleAssignment::project_role)
        .get()
        .await?;

    let assignment_dtos: Vec<RoleAssignmentDto> = assignments
        .into_iter()
        .map(|a| {
            let subject_label = match a.subject_type {
                SubjectType::User => users
                    .iter()
                    .find(|u| u.id == a.subject_id)
                    .map(|u| format!("{} ({})", u.name, u.email))
                    .unwrap_or_else(|| format!("User #{}", a.subject_id)),
                SubjectType::Group => groups
                    .iter()
                    .find(|g| g.id == a.subject_id)
                    .map(|g| g.name.clone())
                    .unwrap_or_else(|| format!("Group #{}", a.subject_id)),
            };
            RoleAssignmentDto {
                id: a.id,
                project_role_id: a.project_role_id,
                role_name: a.project_role.name.clone(),
                subject_type: a.subject_type,
                subject_id: a.subject_id,
                subject_label,
            }
        })
        .collect();

    let permissions = PermissionService::project_permissions_map(&user, &project).await?;

    let confluence_instances_raw = ConfluenceInstance::query()
        .filter(ConfluenceInstance::organization_id.eq(project.organization_id))
        .order_by(ConfluenceInstance::name.asc())
        .get()
        .await?;
    let confluence_space_mappings_raw = ConfluenceSpaceMapping::query()
        .filter(ConfluenceSpaceMapping::project_id.eq(project.id))
        .order_by(ConfluenceSpaceMapping::space_key.asc())
        .get()
        .await?;
    let gitlab_instances_raw = GitLabInstance::query()
        .filter(GitLabInstance::organization_id.eq(project.organization_id))
        .order_by(GitLabInstance::name.asc())
        .get()
        .await?;
    let gitlab_repo_mappings_raw = GitLabRepoMapping::query()
        .filter(GitLabRepoMapping::project_id.eq(project.id))
        .order_by(GitLabRepoMapping::path_with_namespace.asc())
        .get()
        .await?;
    let chat_connections_raw = ChatConnection::query()
        .filter(ChatConnection::organization_id.eq(project.organization_id))
        .order_by(ChatConnection::name.asc())
        .get()
        .await?;
    let chat_project_channels_raw = ChatProjectChannel::query()
        .filter(ChatProjectChannel::project_id.eq(project.id))
        .order_by(ChatProjectChannel::id.asc())
        .get()
        .await?;
    let ci_alert_receivers: Vec<serde_json::Value> = if can_administer {
        let ci_alert_receivers_raw = CiAlertReceiver::query()
            .filter(
                CiAlertReceiver::organization_id.eq(project.organization_id)
                    & CiAlertReceiver::project_id.eq(project.id),
            )
            .order_by(CiAlertReceiver::name.asc())
            .get()
            .await?;
        ci_alert_receivers_raw
            .iter()
            .map(|r| ci_alert_receiver_to_dto(r, Some(&project)))
            .collect()
    } else {
        Vec::new()
    };

    let confluence_instances: Vec<serde_json::Value> = confluence_instances_raw
        .iter()
        .map(confluence_instance_to_dto)
        .collect();
    let confluence_space_mappings: Vec<serde_json::Value> = confluence_space_mappings_raw
        .iter()
        .map(|m| {
            let inst_name = confluence_instances_raw
                .iter()
                .find(|i| i.id == m.confluence_instance_id)
                .map(|i| i.name.as_str());
            confluence_space_mapping_to_dto(m, inst_name)
        })
        .collect();
    let gitlab_instances: Vec<serde_json::Value> = gitlab_instances_raw.iter().map(gitlab_instance_to_dto).collect();
    let gitlab_repo_mappings: Vec<serde_json::Value> = gitlab_repo_mappings_raw
        .iter()
        .map(|m| {
            let inst_name = gitlab_instances_raw
                .iter()
                .find(|i| i.id == m.gitlab_instance_id)
                .map(|i| i.name.as_str());
            gitlab_repo_mapping_to_dto(m, inst_name)
        })
        .collect();
    let chat_connections: Vec<serde_json::Value> = chat_connections_raw.iter().map(chat_connection_to_dto).collect();
    let chat_project_channels: Vec<serde_json::Value> = chat_project_channels_raw
        .iter()
        .map(|c| {
            let conn = chat_connections_raw.iter().find(|conn| conn.id == c.chat_connection_id);
            chat_project_channel_to_dto(c, conn)
        })
        .collect();

    let issue_templates = crate::http::handlers::issue_templates::templates_for_project(&project, None).await?;
    let priorities = Priority::query()
        .filter(Priority::organization_id.eq(project.organization_id))
        .order_by(Priority::rank)
        .get()
        .await?;

    let email_audit_logs = ProjectEmailAuditLog::query()
        .filter(ProjectEmailAuditLog::project_id.eq(project.id))
        .order_by(ProjectEmailAuditLog::created_at.desc())
        .limit(100)
        .get()
        .await?;

    let project_inbound_email = MailIngestConfig::query()
        .filter(
            MailIngestConfig::organization_id.eq(project.organization_id)
                & MailIngestConfig::project_id.eq(project.id)
                & MailIngestConfig::is_active.eq(true),
        )
        .order_by(MailIngestConfig::id.asc())
        .first()
        .await?
        .map(|cfg| cfg.ingest_address);

    let access_requests_raw = ProjectAccessRequest::query()
        .filter(ProjectAccessRequest::project_id.eq(project.id))
        .order_by(ProjectAccessRequest::created_at.desc())
        .limit(100)
        .get()
        .await?;
    let access_requests: Vec<serde_json::Value> = access_requests_raw
        .into_iter()
        .map(|req| {
            let requester = users.iter().find(|u| u.id == req.user_id);
            let role_name = req
                .requested_role_id
                .and_then(|rid| roles.iter().find(|r| r.id == rid))
                .map(|r| r.name.clone());
            serde_json::json!({
                "id": req.id,
                "user_id": req.user_id,
                "user_name": requester.map(|u| u.name.clone()).unwrap_or_else(|| format!("User #{}", req.user_id)),
                "user_email": requester.map(|u| u.email.clone()).unwrap_or_default(),
                "requested_role_id": req.requested_role_id,
                "requested_role_name": role_name,
                "message": req.message,
                "status": req.status,
                "created_at": req.created_at,
                "reviewed_at": req.reviewed_at,
            })
        })
        .collect();

    let custom_fields_raw = CustomField::query()
        .filter(
            CustomField::organization_id.eq(project.organization_id)
                & CustomField::entity_scope.eq(CustomFieldEntityScope::Issue),
        )
        .with(CustomField::contexts)
        .order_by(CustomField::name.asc())
        .get()
        .await?;
    let custom_fields: Vec<serde_json::Value> = custom_fields_raw
        .into_iter()
        .map(|cf| {
            let ctxs = cf.contexts.to_vec();
            let enabled = is_field_enabled_in_project(&project, &ctxs, cf.id);
            let is_global = ctxs.is_empty()
                || ctxs.iter().any(|c| {
                    c.project_ids
                        .as_ref()
                        .and_then(Value::as_array)
                        .is_none_or(|a| a.is_empty())
                });
            serde_json::json!({
                "id": cf.id,
                "name": cf.name,
                "field_key": cf.field_key,
                "field_type": cf.field_type,
                "description": cf.description,
                "is_computed": cf.is_computed,
                "enabled_in_project": enabled,
                "is_global": is_global,
            })
        })
        .collect();

    let default_board = ensure_project_default_board(&project).await?;
    let custom_filters = BoardQuickFilter::query()
        .filter(BoardQuickFilter::board_id.eq(default_board.id))
        .order_by(BoardQuickFilter::position.asc())
        .order_by(BoardQuickFilter::id.asc())
        .get()
        .await?;

    let bound_bundle_ids: Vec<u64> = GovernanceBundleProject::query()
        .filter(GovernanceBundleProject::project_id.eq(project.id))
        .pluck(GovernanceBundleProject::bundle_id)
        .await?;
    let governance_bundles: Vec<serde_json::Value> = if bound_bundle_ids.is_empty() {
        Vec::new()
    } else {
        let bundles = GovernanceBundle::query()
            .filter(GovernanceBundle::id.is_in(&bound_bundle_ids))
            .order_by(GovernanceBundle::name.asc())
            .get()
            .await?;
        let sync_runs = GovernanceBundleSyncRun::query()
            .filter(GovernanceBundleSyncRun::bundle_id.is_in(&bound_bundle_ids))
            .order_by(GovernanceBundleSyncRun::id.desc())
            .limit(30)
            .get()
            .await?;
        bundles
            .into_iter()
            .map(|b| {
                let last_run = sync_runs.iter().find(|r| r.bundle_id == b.id);
                serde_json::json!({
                    "id": b.id,
                    "name": b.name,
                    "description": b.description,
                    "version": b.version,
                    "bundle_config": b.bundle_config,
                    "last_sync_status": last_run.map(|r| r.status),
                    "last_synced_at": last_run.map(|r| r.created_at),
                })
            })
            .collect()
    };

    let automation_rules_raw = AutomationRule::query()
        .filter(AutomationRule::organization_id.eq(project.organization_id) & AutomationRule::project_id.eq(project.id))
        .order_by(AutomationRule::id.desc())
        .limit(50)
        .get()
        .await?;
    let automation_rule_ids: Vec<u64> = automation_rules_raw.iter().map(|r| r.id).collect();
    let automation_recent_runs: Vec<serde_json::Value> = if automation_rule_ids.is_empty() {
        Vec::new()
    } else {
        AutomationRuleRun::query()
            .filter(AutomationRuleRun::automation_rule_id.is_in(&automation_rule_ids))
            .order_by(AutomationRuleRun::started_at.desc())
            .limit(20)
            .get()
            .await?
            .into_iter()
            .map(|run| {
                let rule_name = automation_rules_raw
                    .iter()
                    .find(|r| r.id == run.automation_rule_id)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| format!("Rule #{}", run.automation_rule_id));
                serde_json::json!({
                    "id": run.id,
                    "automation_rule_id": run.automation_rule_id,
                    "rule_name": rule_name,
                    "status": run.status,
                    "duration_ms": run.duration_ms,
                    "error_message": run.error_message,
                    "started_at": run.started_at,
                })
            })
            .collect()
    };
    let automation_rules: Vec<serde_json::Value> = automation_rules_raw
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "name": r.name,
                "description": r.description,
                "is_enabled": r.is_enabled,
                "trigger_type": r.trigger_type,
                "last_triggered_at": r.last_triggered_at,
            })
        })
        .collect();

    let org_workflows = Workflow::query()
        .filter(Workflow::organization_id.eq(project.organization_id))
        .order_by(Workflow::id.asc())
        .get()
        .await?;
    let workflows: Vec<serde_json::Value> = org_workflows
        .into_iter()
        .map(|w| {
            serde_json::json!({
                "id": w.id,
                "name": w.name,
                "description": w.description,
                "is_default": w.is_default,
            })
        })
        .collect();

    let installed_apps_raw = PluginInstallation::query()
        .filter(
            PluginInstallation::organization_id.eq(project.organization_id)
                & (PluginInstallation::project_id.is_null() | PluginInstallation::project_id.eq(project.id)),
        )
        .order_by(PluginInstallation::display_name.asc())
        .get()
        .await?;
    let installed_apps: Vec<serde_json::Value> = installed_apps_raw
        .into_iter()
        .map(|app| {
            serde_json::json!({
                "id": app.id,
                "plugin_id": app.plugin_id,
                "display_name": app.display_name,
                "category": app.category,
                "enabled": app.enabled,
                "project_scoped": app.project_id.is_some(),
            })
        })
        .collect();

    let mapped_integration_ids: std::collections::HashSet<u64> = GitLabRepoMapping::query()
        .filter(GitLabRepoMapping::organization_id.eq(project.organization_id))
        .get()
        .await?
        .into_iter()
        .filter_map(|mapping| mapping.dev_integration_id)
        .collect();
    let dev_integrations_raw = DevIntegration::query()
        .filter(DevIntegration::organization_id.eq(project.organization_id))
        .order_by(DevIntegration::name.asc())
        .get()
        .await?;
    // A mapped repository belongs to one project, which lists it among its own repositories.
    // Removing a mapping keeps its connection for the issue links, so those are left out as well.
    let dev_integrations: Vec<serde_json::Value> = dev_integrations_raw
        .into_iter()
        .filter(|di| !mapped_integration_ids.contains(&di.id) && !di.made_for_repository())
        .map(|di| {
            serde_json::json!({
                "id": di.id,
                "provider": di.provider,
                "name": di.name,
                "repo_filter": di.repo_filter,
                "is_active": di.is_active,
            })
        })
        .collect();

    let agent_runtime = crate::services::agent_runtime_settings::project_preference(project.id).await?;
    let avatar_url = project.avatar_url();
    let mut project_val = serde_json::to_value(&project)?;
    if let Some(obj) = project_val.as_object_mut() {
        obj.insert("avatar_url".to_owned(), serde_json::json!(avatar_url));
    }
    Ok(inertia::render(
        "Projects/Settings",
        props! {
            "project" => project_val,
            "issueTemplates" => issue_templates,
            "priorities" => priorities,
            "schemes" => schemes,
            "categories" => categories,
            "notificationSchemes" => notification_schemes,
            "workflowSchemes" => workflow_schemes,
            "fieldScreenSchemes" => field_screen_schemes,
            "issueSecuritySchemes" => issue_security_schemes,
            "issueTypes" => issue_types,
            "roles" => roles,
            "groups" => groups,
            "users" => users,
            "roleAssignments" => assignment_dtos,
            "canAdminister" => can_administer,
            "canManageSchemes" => can_manage_schemes,
            "canManageAgents" => can_manage_agents,
            "agentRuntime" => agent_runtime,
            "grantedPermissions" => permissions,
            "confluenceInstances" => confluence_instances,
            "confluenceSpaceMappings" => confluence_space_mappings,
            "gitlabInstances" => gitlab_instances,
            "gitlabRepoMappings" => gitlab_repo_mappings,
            "chatConnections" => chat_connections,
            "chatProjectChannels" => chat_project_channels,
            "ciAlertReceivers" => ci_alert_receivers,
            "emailAuditLogs" => email_audit_logs,
            "projectInboundEmail" => project_inbound_email,
            "accessRequests" => access_requests,
            "customFields" => custom_fields,
            "customFilters" => custom_filters,
            "governanceBundles" => governance_bundles,
            "automationRules" => automation_rules,
            "automationRecentRuns" => automation_recent_runs,
            "workflows" => workflows,
            "installedApps" => installed_apps,
            "devIntegrations" => dev_integrations,
        },
    ))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Valid(input): Valid<UpdateProjectSettingsInput>,
) -> laravel::Result<Redirect> {
    let pid = project.id as i64;
    let project = Box::pin(db::transaction(async |_| {
        let project = db::query!("SELECT * FROM projects WHERE id = {pid} FOR NO KEY UPDATE")
            .select_one_as::<Project>()
            .await?
            .or_abort(404)?;
        Box::pin(apply_settings(&user, project, input)).await
    }))
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project.updated",
        Some("Project"),
        Some(project.id),
        format!("Updated settings for project {}", project.key),
        serde_json::json!({}),
        None,
    )
    .await;
    inertia::flash("toast", "Project settings saved.")?;
    Ok(Redirect::back())
}

async fn apply_settings(
    user: &User,
    mut project: Project,
    input: UpdateProjectSettingsInput,
) -> laravel::Result<Project> {
    user.authorize(ProjectPolicy::administer, &project).await?;
    let changes_schemes = input
        .permission_scheme_id
        .present()
        .is_some_and(|v| *v != project.permission_scheme_id)
        || input
            .notification_scheme_id
            .present()
            .is_some_and(|v| *v != project.notification_scheme_id)
        || input
            .workflow_scheme_id
            .present()
            .is_some_and(|v| *v != project.workflow_scheme_id)
        || input
            .field_screen_scheme_id
            .present()
            .is_some_and(|v| *v != project.field_screen_scheme_id)
        || input
            .issue_security_scheme_id
            .present()
            .is_some_and(|v| *v != project.issue_security_scheme_id);
    if changes_schemes {
        let org = Organization::find_or_fail(project.organization_id).await?;
        user.authorize(OrganizationPolicy::manage_schemes, &org).await?;
    }

    if let Sometimes::Present(name) = &input.name {
        update!(project { name: name.trim() }).await?;
    }
    if let Sometimes::Present(desc) = &input.description {
        update!(project {
            description: desc.as_deref(),
        })
        .await?;
    }
    if let Sometimes::Present(lead_id) = input.lead_id {
        if let Some(lid) = lead_id {
            let in_org = OrganizationMember::query()
                .filter(
                    OrganizationMember::organization_id.eq(project.organization_id)
                        & OrganizationMember::user_id.eq(lid),
                )
                .exists()
                .await?;
            if !in_org {
                invalid!(lead_id => "Project lead must belong to this organization.");
            }
        }
        update!(project { lead_id }).await?;
    }
    if let Sometimes::Present(default_assignee) = input.default_assignee {
        update!(project { default_assignee }).await?;
    }
    if let Sometimes::Present(avatar_color) = &input.avatar_color {
        if let Some(old_path) = project.avatar_path.clone() {
            let _ = file_storage::delete_reference(&old_path).await;
            update!(project {
                avatar_color,
                avatar_path: None::<String>,
            })
            .await?;
        } else {
            update!(project { avatar_color }).await?;
        }
    }
    if let Sometimes::Present(scheme_id) = input.permission_scheme_id
        && scheme_id != project.permission_scheme_id
    {
        let valid_scheme = PermissionScheme::query()
            .filter(PermissionScheme::id.eq(scheme_id) & PermissionScheme::organization_id.eq(project.organization_id))
            .exists()
            .await?;
        if !valid_scheme {
            invalid!(permission_scheme_id => "Invalid permission scheme.");
        }
        update!(project {
            permission_scheme_id: scheme_id,
        })
        .await?;
    }
    if let Sometimes::Present(category_id) = input.category_id {
        if let Some(cid) = category_id {
            let valid_cat = ProjectCategory::query()
                .filter(ProjectCategory::id.eq(cid) & ProjectCategory::organization_id.eq(project.organization_id))
                .exists()
                .await?;
            if !valid_cat {
                invalid!(category_id => "Invalid project category.");
            }
        }
        update!(project { category_id }).await?;
    }
    if let Sometimes::Present(notification_scheme_id) = input.notification_scheme_id
        && notification_scheme_id != project.notification_scheme_id
    {
        if let Some(nsid) = notification_scheme_id {
            let valid_ns = NotificationScheme::query()
                .filter(
                    NotificationScheme::id.eq(nsid) & NotificationScheme::organization_id.eq(project.organization_id),
                )
                .exists()
                .await?;
            if !valid_ns {
                invalid!(notification_scheme_id => "Invalid notification scheme.");
            }
        }
        update!(project { notification_scheme_id }).await?;
    }
    if let Sometimes::Present(workflow_scheme_id) = input.workflow_scheme_id
        && workflow_scheme_id != project.workflow_scheme_id
    {
        if let Some(wsid) = workflow_scheme_id {
            let valid_ws = WorkflowScheme::query()
                .filter(WorkflowScheme::id.eq(wsid) & WorkflowScheme::organization_id.eq(project.organization_id))
                .exists()
                .await?;
            if !valid_ws {
                invalid!(workflow_scheme_id => "Invalid workflow scheme.");
            }
        }
        crate::services::workflow_engine::WorkflowEngine::validate_assignment(
            project.organization_id,
            workflow_scheme_id,
        )
        .await?;
        update!(project { workflow_scheme_id }).await?;
    }
    if let Sometimes::Present(field_screen_scheme_id) = input.field_screen_scheme_id
        && field_screen_scheme_id != project.field_screen_scheme_id
    {
        if let Some(fsid) = field_screen_scheme_id {
            let valid_fs = FieldScreenScheme::query()
                .filter(FieldScreenScheme::id.eq(fsid) & FieldScreenScheme::organization_id.eq(project.organization_id))
                .exists()
                .await?;
            if !valid_fs {
                invalid!(field_screen_scheme_id => "Invalid field screen scheme.");
            }
        }
        update!(project { field_screen_scheme_id }).await?;
    }
    if let Sometimes::Present(issue_security_scheme_id) = input.issue_security_scheme_id
        && issue_security_scheme_id != project.issue_security_scheme_id
    {
        if let Some(issid) = issue_security_scheme_id {
            let valid_iss = IssueSecurityScheme::query()
                .filter(
                    IssueSecurityScheme::id.eq(issid)
                        & IssueSecurityScheme::organization_id.eq(project.organization_id),
                )
                .exists()
                .await?;
            if !valid_iss {
                invalid!(issue_security_scheme_id => "Invalid issue security scheme.");
            }
        }
        update!(project {
            issue_security_scheme_id
        })
        .await?;
    }
    if let Sometimes::Present(next_parent_id) = input.parent_project_id
        && next_parent_id != project.parent_project_id
    {
        if let Some(ppid) = next_parent_id {
            crate::services::project_hierarchy::validate_parent_project(
                project.organization_id,
                Some(project.id),
                ppid,
            )
            .await?;
        }
        update!(project {
            parent_project_id: next_parent_id,
        })
        .await?;
    }
    if let Sometimes::Present(inherit_members) = input.inherit_members
        && inherit_members != project.inherit_members
    {
        update!(project { inherit_members }).await?;
    }
    if let Sometimes::Present(issue_type_ids) = input.issue_type_ids {
        let issue_type_ids = match issue_type_ids {
            Some(mut ids) => {
                ids.sort_unstable();
                ids.dedup();
                if ids.is_empty() {
                    invalid!(issue_type_ids => "Choose at least one valid issue type for this project.");
                }
                let org_types = IssueType::query()
                    .filter(IssueType::organization_id.eq(project.organization_id) & IssueType::id.is_in(&ids))
                    .get()
                    .await?;
                if org_types.len() != ids.len() {
                    invalid!(issue_type_ids => "Choose at least one valid issue type for this project.");
                }
                if !org_types.iter().any(|t| !t.is_subtask && t.hierarchy_level == 1) {
                    invalid!(issue_type_ids => "Keep at least one standard issue type in this project.");
                }
                Some(serde_json::json!(ids))
            }
            None => None,
        };
        update!(project { issue_type_ids }).await?;
    }
    if let Sometimes::Present(background) = input.background {
        let normalized = normalize_project_background(background)?;
        if let Some(old_file) = custom_background_file(project.background.as_deref()) {
            let _ = file_storage::delete_reference(&old_file).await;
        }
        update!(project {
            background: normalized.as_deref(),
        })
        .await?;
    }
    if let Sometimes::Present(incoming_flags) = input.feature_flags {
        let Some(incoming_obj) = incoming_flags.as_object() else {
            invalid!(feature_flags => "feature_flags must be a JSON object.");
        };
        let mut merged = project.feature_flags.as_object().cloned().unwrap_or_default();
        for (k, v) in incoming_obj {
            if k == "disabled_custom_field_ids" {
                continue;
            }
            if k.len() > 64 || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                invalid!(feature_flags => format!("Invalid feature flag key: '{k}'."));
            }
            if v.is_null() {
                merged.remove(k);
            } else if v.is_boolean() || v.is_string() {
                merged.insert(k.clone(), v.clone());
            } else {
                invalid!(feature_flags => format!("Invalid value for feature flag '{k}'."));
            }
        }
        let next_flags = Value::Object(merged);
        update!(project {
            feature_flags: next_flags,
        })
        .await?;
    }
    if let Sometimes::Present(incoming_wt) = input.work_type_settings {
        let Some(incoming_obj) = incoming_wt.as_object() else {
            invalid!(work_type_settings => "work_type_settings must be a JSON object.");
        };
        let mut merged = project.work_type_settings.as_object().cloned().unwrap_or_default();
        for (type_key, cfg) in incoming_obj {
            if type_key.parse::<u64>().is_err() {
                invalid!(work_type_settings => format!("Invalid work type key: '{type_key}'."));
            }
            if cfg.is_null() {
                merged.remove(type_key);
                continue;
            }
            let sanitized = sanitize_work_type_entry(type_key, cfg)?;
            merged.insert(type_key.clone(), sanitized);
        }
        let next_wt = Value::Object(merged);
        update!(project {
            work_type_settings: next_wt,
        })
        .await?;
    }

    Ok(project)
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    project: Project,
    Query(query): Query<DestroyProjectQuery>,
    request: Request,
) -> laravel::Result<Response> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    let body_confirm_key = if request.content().is_some_and(|b| !b.is_empty()) {
        request.parse::<DestroyProjectInput>().ok().and_then(|i| i.confirm_key)
    } else {
        None
    };

    let confirm_key = query
        .confirm_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| body_confirm_key.as_deref().map(str::trim).filter(|s| !s.is_empty()));

    let Some(provided_key) = confirm_key else {
        invalid!(confirm_key => "Please enter the project key to confirm permanent deletion.");
    };
    if !provided_key.eq_ignore_ascii_case(&project.key) {
        invalid!(confirm_key => "Confirmation key does not match the project key.");
    }

    let issue_ids: Vec<u64> = Issue::query()
        .filter(Issue::project_id.eq(project.id))
        .pluck(Issue::id)
        .await?;
    let mut attachment_files: Vec<(String, String)> = if issue_ids.is_empty() {
        Vec::new()
    } else {
        Attachment::query()
            .filter(Attachment::issue_id.is_in(&issue_ids))
            .get()
            .await?
            .into_iter()
            .map(|a| (a.storage_disk, a.storage_path))
            .collect()
    };
    attachment_files.extend(compasify_chat::services::conversations::project_files(project.id).await?);

    let org_id = project.organization_id;
    let project_id = project.id;
    let project_key = project.key.clone();
    let project_name = project.name.clone();

    let parent_goal_ids: Vec<u64> = crate::models::Goal::query()
        .filter(crate::models::Goal::project_id.eq(project_id))
        .get()
        .await?
        .into_iter()
        .filter_map(|g| g.parent_goal_id)
        .collect();

    let affected_goal_ids = laravel::db::transaction(async |_| {
        let mut goal_ids = crate::actions::goals::rollup::cleanup_links_for_project(project_id, &issue_ids).await?;
        for pgid in parent_goal_ids {
            if !goal_ids.contains(&pgid) {
                goal_ids.push(pgid);
            }
        }
        project.delete().await?;
        Ok(goal_ids)
    })
    .await?;

    crate::actions::goals::rollup::recalculate_goal_ids(&affected_goal_ids).await?;

    for (disk_name, path) in attachment_files {
        let _ = file_storage::delete_stored(&disk_name, &path).await;
    }

    let _ = AuditLogger::record_from_request(
        &request,
        org_id,
        user.id,
        "projects",
        "project.deleted",
        Some("Project"),
        Some(project_id),
        format!("Permanently deleted project {project_name} ({project_key})"),
        serde_json::json!({ "key": project_key, "name": project_name }),
    )
    .await;

    if request.wants_json() && request.header("x-inertia").is_none() {
        return Ok(Json(serde_json::json!({ "deleted": true })).into_response());
    }

    inertia::flash("toast", format!("Project {project_key} deleted."))?;
    Ok(Redirect::to("/projects").into_response())
}

pub async fn upload_avatar(
    Authenticated(user): Authenticated<User>,
    mut project: Project,
    Valid(input): Valid<UploadProjectAvatarInput>,
) -> laravel::Result<Redirect> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    let ext = input.avatar.extension().unwrap_or("png");
    let filename = format!("{}-{}.{ext}", project.id, laravel::str::random(8));
    let new_path = file_storage::store_upload_as("project-avatars", &input.avatar, &filename).await?;

    if let Some(old_path) = project.avatar_path.clone()
        && old_path != new_path
    {
        let _ = file_storage::delete_reference(&old_path).await;
    }

    update!(project {
        avatar_path: Some(new_path),
    })
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project.avatar_updated",
        Some("Project"),
        Some(project.id),
        format!("Updated avatar for project {}", project.key),
        serde_json::json!({}),
        None,
    )
    .await;

    inertia::flash("toast", "Project icon updated.")?;
    Ok(Redirect::back())
}

pub async fn avatar(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<FileResponse> {
    user.authorize(ProjectPolicy::view, &project).await?;
    let path = project.avatar_path.or_abort(404)?;
    file_storage::response_for_reference(&path).await
}

pub async fn upload_background(
    Authenticated(user): Authenticated<User>,
    mut project: Project,
    Valid(input): Valid<UploadProjectBackgroundInput>,
) -> laravel::Result<Redirect> {
    user.authorize(ProjectPolicy::administer, &project).await?;

    let ext = input.background.extension().unwrap_or("jpg");
    let filename = format!("{}-{}.{ext}", project.id, laravel::str::random(8));
    let new_file = file_storage::store_upload_as("project-backgrounds", &input.background, &filename).await?;

    if let Some(old_file) = custom_background_file(project.background.as_deref())
        && old_file != new_file
    {
        let _ = file_storage::delete_reference(&old_file).await;
    }

    let (disk_name, _) = file_storage::split_reference(&new_file);
    let bg_value = format!("custom:{}", file_storage::file_reference(disk_name, &filename));
    update!(project {
        background: Some(bg_value.as_str()),
    })
    .await?;

    let _ = AuditLogger::record(
        project.organization_id,
        Some(user.id),
        "projects",
        "project.background_updated",
        Some("Project"),
        Some(project.id),
        format!("Updated background for project {}", project.key),
        serde_json::json!({}),
        None,
    )
    .await;

    inertia::flash("toast", "Project background updated.")?;
    Ok(Redirect::back())
}

pub async fn background(Authenticated(user): Authenticated<User>, project: Project) -> laravel::Result<FileResponse> {
    user.authorize(ProjectPolicy::view, &project).await?;
    let file = custom_background_file(project.background.as_deref()).or_abort(404)?;
    file_storage::response_for_reference(&file).await
}

fn is_valid_layout_field_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b':'))
}

fn sanitize_layout_field_list(type_key: &str, field_name: &str, raw: &Value) -> laravel::Result<Vec<Value>> {
    let Some(items) = raw.as_array() else {
        invalid!(work_type_settings => format!("'{field_name}' for work type '{type_key}' must be an array."));
    };
    if items.len() > 100 {
        invalid!(work_type_settings => format!("'{field_name}' for work type '{type_key}' exceeds 100 entries."));
    }
    let mut out = Vec::with_capacity(items.len());
    let mut seen = std::collections::HashSet::with_capacity(items.len());
    for item in items {
        let Some(s) = item.as_str() else {
            invalid!(work_type_settings => format!("'{field_name}' for work type '{type_key}' must contain strings."));
        };
        let trimmed = s.trim();
        if !is_valid_layout_field_key(trimmed) {
            invalid!(work_type_settings => format!("Invalid field key '{trimmed}' in '{field_name}'."));
        }
        if seen.insert(trimmed.to_owned()) {
            out.push(Value::String(trimmed.to_owned()));
        }
    }
    Ok(out)
}

fn sanitize_work_type_entry(type_key: &str, cfg: &Value) -> laravel::Result<Value> {
    let Some(obj) = cfg.as_object() else {
        invalid!(work_type_settings => format!("Work type config for '{type_key}' must be an object."));
    };
    let mut next = obj.clone();
    for list_key in ["description_fields", "context_fields", "hidden_fields"] {
        if let Some(raw_list) = obj.get(list_key) {
            let cleaned = sanitize_layout_field_list(type_key, list_key, raw_list)?;
            next.insert(list_key.to_owned(), Value::Array(cleaned));
        }
    }
    if let Some(raw_roles) = obj.get("restricted_role_ids") {
        let Some(arr) = raw_roles.as_array() else {
            invalid!(work_type_settings => format!("'restricted_role_ids' for work type '{type_key}' must be an array."));
        };
        let mut cleaned_roles = Vec::with_capacity(arr.len());
        let mut seen = std::collections::HashSet::with_capacity(arr.len());
        for entry in arr {
            let Some(id) = entry.as_u64() else {
                invalid!(work_type_settings => format!("'restricted_role_ids' for work type '{type_key}' must contain positive integers."));
            };
            if seen.insert(id) {
                cleaned_roles.push(Value::from(id));
            }
        }
        next.insert("restricted_role_ids".to_owned(), Value::Array(cleaned_roles));
    }
    Ok(Value::Object(next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_work_type_entry_deduplicates_and_validates_field_lists() {
        let input = serde_json::json!({
            "context_fields": ["assignee", "priority", "assignee", "cf:client_code"],
            "hidden_fields": ["reporter", "components"],
            "restricted_role_ids": [2, 5, 2],
        });
        let cleaned = sanitize_work_type_entry("1", &input).expect("valid work type entry");
        assert_eq!(
            cleaned["context_fields"],
            serde_json::json!(["assignee", "priority", "cf:client_code"])
        );
        assert_eq!(cleaned["hidden_fields"], serde_json::json!(["reporter", "components"]));
        assert_eq!(cleaned["restricted_role_ids"], serde_json::json!([2, 5]));
    }

    #[test]
    fn sanitize_work_type_entry_rejects_invalid_field_keys() {
        let bad = serde_json::json!({
            "context_fields": ["assignee", "bad key!"],
        });
        assert!(sanitize_work_type_entry("1", &bad).is_err());

        let non_array = serde_json::json!({
            "hidden_fields": "reporter",
        });
        assert!(sanitize_work_type_entry("1", &non_array).is_err());
    }
}
