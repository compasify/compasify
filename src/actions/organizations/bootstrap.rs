use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::{
    GranteeType, Group, GroupMember, IssueType, NotificationChannel, NotificationEventType, NotificationRecipientType,
    NotificationScheme, NotificationSchemeRule, OrgRole, Organization, OrganizationMember, PermissionScheme,
    PermissionSchemeGrant, Priority, ProjectPermission, ProjectRole, Resolution, Status, StatusCategory, User,
    Workflow, WorkflowScheme, WorkflowSchemeEntry, WorkflowStatus, WorkflowTransition,
};

pub async fn find_user_active_organization(user: &User) -> laravel::Result<Option<Organization>> {
    if let Some(active_id) = user.active_organization_id
        && let Some(org) = Organization::find(active_id).await?
    {
        let is_member = OrganizationMember::query()
            .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id))
            .exists()
            .await?;
        if is_member {
            return Ok(Some(org));
        }
    }

    if let Some(membership) = OrganizationMember::first_where(OrganizationMember::user_id.eq(user.id)).await?
        && let Some(org) = Organization::find(membership.organization_id).await?
    {
        return Ok(Some(org));
    }

    Ok(None)
}

pub async fn ensure_user_has_organization(user: &mut User) -> laravel::Result<Organization> {
    sync_active_organization(user).await?.ok_or_else(|| laravel::abort(403))
}

pub async fn sync_active_organization(user: &mut User) -> laravel::Result<Option<Organization>> {
    if let Some(org) = find_user_active_organization(user).await? {
        if user.active_organization_id != Some(org.id) {
            update!(user {
                active_organization_id: Some(org.id),
            })
            .await?;
        }
        return Ok(Some(org));
    }

    Ok(None)
}

pub async fn ensure_organization_metadata_defaults(org_id: u64) -> laravel::Result<()> {
    Box::pin(ensure_organization_metadata_defaults_inner(org_id)).await
}

async fn ensure_organization_metadata_defaults_inner(org_id: u64) -> laravel::Result<()> {
    let has_issue_types = IssueType::query()
        .filter(IssueType::organization_id.eq(org_id))
        .exists()
        .await?;
    if !has_issue_types {
        let default_types = [
            ("Epic", "epic", "zap", "#904EE2", 2, false),
            ("Story", "story", "bookmark", "#1F845A", 1, false),
            ("Task", "task", "check-square", "#0C66E4", 1, false),
            ("Bug", "bug", "bug", "#C9372C", 1, false),
            ("Sub-task", "sub-task", "git-branch", "#4BADE8", 0, true),
        ];
        for (name, slug, icon, color, hierarchy_level, is_subtask) in default_types {
            create!(IssueType {
                organization_id: org_id,
                name,
                slug,
                icon,
                color,
                hierarchy_level,
                is_subtask,
                is_system: true,
            })
            .await?;
        }
    }

    let has_statuses = Status::query()
        .filter(Status::organization_id.eq(org_id))
        .exists()
        .await?;
    if !has_statuses {
        let default_statuses = [
            ("To Do", "to-do", StatusCategory::ToDo),
            ("In Progress", "in-progress", StatusCategory::InProgress),
            ("Done", "done", StatusCategory::Done),
        ];
        for (name, slug, category) in default_statuses {
            create!(Status {
                organization_id: org_id,
                name,
                slug,
                category,
                is_system: true,
            })
            .await?;
        }
    }

    let has_priorities = Priority::query()
        .filter(Priority::organization_id.eq(org_id))
        .exists()
        .await?;
    if !has_priorities {
        let default_priorities = [
            ("Highest", "highest", 1, "#C9372C", "chevrons-up", false),
            ("High", "high", 2, "#E56910", "chevron-up", false),
            ("Medium", "medium", 3, "#E2B203", "equal", true),
            ("Low", "low", 4, "#0C66E4", "chevron-down", false),
            ("Lowest", "lowest", 5, "#626F86", "chevrons-down", false),
        ];
        for (name, slug, rank, color, icon, is_default) in default_priorities {
            create!(Priority {
                organization_id: org_id,
                name,
                slug,
                rank,
                color,
                icon,
                is_default,
            })
            .await?;
        }
    }

    let has_resolutions = Resolution::query()
        .filter(Resolution::organization_id.eq(org_id))
        .exists()
        .await?;
    if !has_resolutions {
        let default_resolutions = [
            ("Done", "done", "Work has been completed.", true),
            ("Won't Do", "wont-do", "This issue will not be worked on.", false),
            ("Duplicate", "duplicate", "Duplicate of an existing issue.", false),
            (
                "Cannot Reproduce",
                "cannot-reproduce",
                "Unable to reproduce the reported behavior.",
                false,
            ),
        ];
        for (name, slug, description, is_default) in default_resolutions {
            create!(Resolution {
                organization_id: org_id,
                name,
                slug,
                description: Some(description),
                is_default,
            })
            .await?;
        }
    }

    let has_notification_scheme = NotificationScheme::query()
        .filter(NotificationScheme::organization_id.eq(org_id))
        .exists()
        .await?;
    if !has_notification_scheme {
        let scheme = create!(NotificationScheme {
            organization_id: org_id,
            name: "Default Notification Scheme",
            description: Some("Notifies assignees, reporters, watchers, and mentioned teammates."),
            is_default: true,
        })
        .await?;

        let rules = [
            (
                NotificationEventType::IssueCreated,
                NotificationRecipientType::CurrentAssignee,
            ),
            (
                NotificationEventType::IssueCreated,
                NotificationRecipientType::ProjectLead,
            ),
            (
                NotificationEventType::IssueAssigned,
                NotificationRecipientType::CurrentAssignee,
            ),
            (
                NotificationEventType::IssueUpdated,
                NotificationRecipientType::CurrentAssignee,
            ),
            (NotificationEventType::IssueUpdated, NotificationRecipientType::Reporter),
            (NotificationEventType::IssueUpdated, NotificationRecipientType::Watchers),
            (
                NotificationEventType::IssueCommented,
                NotificationRecipientType::CurrentAssignee,
            ),
            (
                NotificationEventType::IssueCommented,
                NotificationRecipientType::Reporter,
            ),
            (
                NotificationEventType::IssueCommented,
                NotificationRecipientType::Watchers,
            ),
            (
                NotificationEventType::UserMentioned,
                NotificationRecipientType::Mentioned,
            ),
            (NotificationEventType::IssueMoved, NotificationRecipientType::Watchers),
            (
                NotificationEventType::WorklogLogged,
                NotificationRecipientType::Watchers,
            ),
        ];
        for (event_type, recipient_type) in rules {
            create!(NotificationSchemeRule {
                notification_scheme_id: scheme.id,
                event_type,
                recipient_type,
                channel: NotificationChannel::Both,
            })
            .await?;
        }
    }

    let has_workflow = Workflow::query()
        .filter(Workflow::organization_id.eq(org_id))
        .exists()
        .await?;
    if !has_workflow {
        let workflow = create!(Workflow {
            organization_id: org_id,
            name: "Software Simplified Workflow",
            description: Some("Default flexible workflow allowing transitions between To Do, In Progress, and Done."),
            is_default: true,
        })
        .await?;

        let statuses = Status::query()
            .filter(Status::organization_id.eq(org_id))
            .order_by(Status::id)
            .get()
            .await?;

        let todo = statuses.iter().find(|s| s.slug == "to-do").or_else(|| statuses.first());
        let in_prog = statuses.iter().find(|s| s.slug == "in-progress");
        let done = statuses.iter().find(|s| s.slug == "done");

        if let Some(st) = todo {
            create!(WorkflowStatus {
                workflow_id: workflow.id,
                status_id: st.id,
                pos_x: 100,
                pos_y: 160,
                is_initial: true,
            })
            .await?;
            create!(WorkflowTransition {
                workflow_id: workflow.id,
                from_status_id: None,
                to_status_id: st.id,
                name: "To Do",
                description: Some("Move issue to To Do"),
                post_functions: serde_json::json!([{"type": "clear_resolution"}]),
            })
            .await?;
        }
        if let Some(st) = in_prog {
            create!(WorkflowStatus {
                workflow_id: workflow.id,
                status_id: st.id,
                pos_x: 380,
                pos_y: 160,
                is_initial: false,
            })
            .await?;
            create!(WorkflowTransition {
                workflow_id: workflow.id,
                from_status_id: None,
                to_status_id: st.id,
                name: "In Progress",
                description: Some("Move issue to In Progress"),
                post_functions: serde_json::json!([{"type": "clear_resolution"}]),
            })
            .await?;
        }
        if let Some(st) = done {
            create!(WorkflowStatus {
                workflow_id: workflow.id,
                status_id: st.id,
                pos_x: 660,
                pos_y: 160,
                is_initial: false,
            })
            .await?;
            create!(WorkflowTransition {
                workflow_id: workflow.id,
                from_status_id: None,
                to_status_id: st.id,
                name: "Done",
                description: Some("Complete issue"),
                post_functions: serde_json::json!([{"type": "set_resolved_at"}]),
            })
            .await?;
        }

        let has_workflow_scheme = WorkflowScheme::query()
            .filter(WorkflowScheme::organization_id.eq(org_id))
            .exists()
            .await?;
        if !has_workflow_scheme {
            let wf_scheme = create!(WorkflowScheme {
                organization_id: org_id,
                name: "Default Workflow Scheme",
                description: Some("Assigns Software Simplified Workflow to all issue types."),
                is_default: true,
            })
            .await?;
            create!(WorkflowSchemeEntry {
                workflow_scheme_id: wf_scheme.id,
                issue_type_id: None,
                workflow_id: workflow.id,
            })
            .await?;
        }
    } else {
        let has_workflow_scheme = WorkflowScheme::query()
            .filter(WorkflowScheme::organization_id.eq(org_id))
            .exists()
            .await?;
        if !has_workflow_scheme && let Some(wf) = Workflow::first_where(Workflow::organization_id.eq(org_id)).await? {
            let wf_scheme = create!(WorkflowScheme {
                organization_id: org_id,
                name: "Default Workflow Scheme",
                description: Some("Assigns default workflow to all issue types."),
                is_default: true,
            })
            .await?;
            create!(WorkflowSchemeEntry {
                workflow_scheme_id: wf_scheme.id,
                issue_type_id: None,
                workflow_id: wf.id,
            })
            .await?;
        }
    }

    Ok(())
}

pub async fn create_organization_with_defaults(
    user: &User,
    name: &str,
    requested_slug: Option<&str>,
) -> laravel::Result<Organization> {
    Box::pin(create_organization_with_defaults_inner(user, name, requested_slug)).await
}

async fn create_organization_with_defaults_inner(
    user: &User,
    name: &str,
    requested_slug: Option<&str>,
) -> laravel::Result<Organization> {
    let base_slug = requested_slug
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.ascii().slug())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| name.ascii().slug());
    let base_slug = if base_slug.is_empty() {
        "workspace".to_owned()
    } else {
        base_slug
    };

    let mut candidate_slug = base_slug.clone();
    let mut suffix = 1_u32;
    while Organization::query()
        .filter(Organization::slug.eq(&candidate_slug))
        .exists()
        .await?
    {
        candidate_slug = format!("{base_slug}-{suffix}");
        suffix += 1;
        if suffix > 50 {
            candidate_slug = format!("{base_slug}-{}", laravel::str::random(6).to_lowercase());
            break;
        }
    }

    let org_name = name.trim().to_owned();
    let owner_id = user.id;

    let org = db::transaction(async |_| {
        let org = create!(Organization {
            name: &org_name,
            slug: &candidate_slug,
            created_by: owner_id,
        })
        .await?;

        create!(OrganizationMember {
            organization_id: org.id,
            user_id: owner_id,
            role: OrgRole::Owner,
            joined_at: laravel::now(),
        })
        .await?;

        let site_admins = create!(Group {
            organization_id: org.id,
            name: "Site Administrators",
            slug: "site-admins",
            description: "Full administrative access across the organization",
            is_system: true,
        })
        .await?;

        let _developers_group = create!(Group {
            organization_id: org.id,
            name: "Developers",
            slug: "developers",
            description: "Software engineering contributors",
            is_system: true,
        })
        .await?;

        let users_group = create!(Group {
            organization_id: org.id,
            name: "Users",
            slug: "users",
            description: "Default organization members group",
            is_system: true,
        })
        .await?;

        create!(GroupMember {
            group_id: site_admins.id,
            user_id: owner_id,
            created_at: laravel::now(),
        })
        .await?;

        create!(GroupMember {
            group_id: users_group.id,
            user_id: owner_id,
            created_at: laravel::now(),
        })
        .await?;

        let admins_role = create!(ProjectRole {
            organization_id: org.id,
            name: "Administrators",
            description: "Project administrators who can configure settings, roles, and delete issues",
            is_system: true,
        })
        .await?;

        let devs_role = create!(ProjectRole {
            organization_id: org.id,
            name: "Developers",
            description: "Team members who create, edit, transition, and work on issues",
            is_system: true,
        })
        .await?;

        let viewers_role = create!(ProjectRole {
            organization_id: org.id,
            name: "Viewers",
            description: "Read-only access with ability to add comments",
            is_system: true,
        })
        .await?;

        let scheme = create!(PermissionScheme {
            organization_id: org.id,
            name: "Default Software Scheme",
            description: "Standard Jira Software permission scheme for Scrum and Kanban projects",
            is_default: true,
        })
        .await?;

        for &perm in ProjectPermission::ALL {
            create!(PermissionSchemeGrant {
                permission_scheme_id: scheme.id,
                permission: perm,
                grantee_type: GranteeType::ProjectRole,
                grantee_id: Some(admins_role.id),
            })
            .await?;
        }

        let developer_perms = [
            ProjectPermission::BrowseProjects,
            ProjectPermission::CreateIssues,
            ProjectPermission::EditIssues,
            ProjectPermission::TransitionIssues,
            ProjectPermission::AssignIssues,
            ProjectPermission::AssignableUser,
            ProjectPermission::ManageSprints,
            ProjectPermission::AddComments,
            ProjectPermission::EditOwnComments,
            ProjectPermission::DeleteOwnComments,
            ProjectPermission::WorkOnIssues,
            ProjectPermission::ManageWatchers,
            ProjectPermission::LinkIssues,
        ];
        for perm in developer_perms {
            create!(PermissionSchemeGrant {
                permission_scheme_id: scheme.id,
                permission: perm,
                grantee_type: GranteeType::ProjectRole,
                grantee_id: Some(devs_role.id),
            })
            .await?;
        }

        let viewer_perms = [
            ProjectPermission::BrowseProjects,
            ProjectPermission::AddComments,
            ProjectPermission::EditOwnComments,
            ProjectPermission::DeleteOwnComments,
        ];
        for perm in viewer_perms {
            create!(PermissionSchemeGrant {
                permission_scheme_id: scheme.id,
                permission: perm,
                grantee_type: GranteeType::ProjectRole,
                grantee_id: Some(viewers_role.id),
            })
            .await?;
        }

        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission: ProjectPermission::AdministerProjects,
            grantee_type: GranteeType::ProjectLead,
        })
        .await?;

        create!(PermissionSchemeGrant {
            permission_scheme_id: scheme.id,
            permission: ProjectPermission::BrowseProjects,
            grantee_type: GranteeType::ProjectLead,
        })
        .await?;

        ensure_organization_metadata_defaults(org.id).await?;
        crate::services::docs_spaces::ensure_default_workspace_space(org.id, owner_id).await?;
        Box::pin(crate::actions::apps::catalog::apply_new_organization(org.id)).await?;

        Ok(org)
    })
    .await?;

    Ok(org)
}
