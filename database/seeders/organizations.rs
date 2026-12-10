use laravel::db::seeder;
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::actions::issues::create::{CreateIssueParams, create_issue};
use crate::actions::organizations::bootstrap::{
    create_organization_with_defaults, ensure_organization_metadata_defaults,
};
use crate::models::{
    DefaultAssignee, Group, GroupMember, Issue, IssueType, OrgRole, Organization, OrganizationMember, PermissionScheme,
    Priority, Project, ProjectRole, ProjectRoleAssignment, ProjectTemplate, Status, SubjectType, Team, TeamMember,
    TeamRole, User,
};

async fn ensure_user(
    name: &str,
    email: &str,
    job_title: &str,
    department: &str,
    locale: &str,
) -> laravel::Result<User> {
    if let Some(existing) = User::first_where(User::email.eq(email)).await? {
        return Ok(existing);
    }

    create!(User {
        name,
        email,
        email_verified_at: laravel::now(),
        password: "password",
        job_title: Some(job_title),
        department: Some(department),
        timezone: "UTC",
        locale,
        theme: "system",
    })
    .await
}

async fn ensure_org_member(org: &Organization, user: &User, role: OrgRole) -> laravel::Result<()> {
    let exists = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id))
        .exists()
        .await?;
    if !exists {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: user.id,
            role,
            joined_at: laravel::now(),
        })
        .await?;
    }
    Ok(())
}

async fn ensure_group_member(org: &Organization, slug: &str, user: &User) -> laravel::Result<()> {
    if let Some(group) = Group::first_where(Group::organization_id.eq(org.id) & Group::slug.eq(slug)).await? {
        let exists = GroupMember::query()
            .filter(GroupMember::group_id.eq(group.id) & GroupMember::user_id.eq(user.id))
            .exists()
            .await?;
        if !exists {
            create!(GroupMember {
                group_id: group.id,
                user_id: user.id,
                created_at: laravel::now(),
            })
            .await?;
        }
    }
    Ok(())
}

async fn ensure_project(
    org: &Organization,
    key: &str,
    name: &str,
    description: &str,
    template: ProjectTemplate,
    lead: &User,
    avatar_color: &str,
) -> laravel::Result<Project> {
    if let Some(existing) = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq(key)).await? {
        return Ok(existing);
    }

    let scheme = PermissionScheme::first_where(
        PermissionScheme::organization_id.eq(org.id) & PermissionScheme::is_default.eq(true),
    )
    .await?
    .or_abort(500)?;

    create!(Project {
        organization_id: org.id,
        key,
        name,
        description: Some(description),
        template,
        lead_id: Some(lead.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color,
        permission_scheme_id: scheme.id,
    })
    .await
}

async fn ensure_project_role(project: &Project, role_name: &str, user: &User) -> laravel::Result<()> {
    if let Some(role) = ProjectRole::first_where(
        ProjectRole::organization_id.eq(project.organization_id) & ProjectRole::name.eq(role_name),
    )
    .await?
    {
        let exists = ProjectRoleAssignment::query()
            .filter(
                ProjectRoleAssignment::project_id.eq(project.id)
                    & ProjectRoleAssignment::project_role_id.eq(role.id)
                    & ProjectRoleAssignment::subject_type.eq(SubjectType::User)
                    & ProjectRoleAssignment::subject_id.eq(user.id),
            )
            .exists()
            .await?;
        if !exists {
            create!(ProjectRoleAssignment {
                project_id: project.id,
                project_role_id: role.id,
                subject_type: SubjectType::User,
                subject_id: user.id,
            })
            .await?;
        }
    }
    Ok(())
}

#[seeder]
pub async fn organizations() -> laravel::Result<()> {
    let mut alex = ensure_user(
        "Alex Rivera",
        "admin@compasify.dev",
        "VP of Engineering",
        "Platform",
        "en",
    )
    .await?;
    let mut linh = ensure_user(
        "Linh Nguyen",
        "linh@compasify.dev",
        "Staff Engineer",
        "Core Product",
        "vi",
    )
    .await?;
    let mut sam = ensure_user("Sam Patel", "sam@compasify.dev", "QA Lead", "Quality", "en").await?;
    let mut jordan = ensure_user(
        "Jordan Kim",
        "viewer@compasify.dev",
        "Product Analyst",
        "Analytics",
        "en",
    )
    .await?;

    let acme = match Organization::first_where(Organization::slug.eq("acme-engineering")).await? {
        Some(org) => org,
        None => {
            Box::pin(create_organization_with_defaults(
                &alex,
                "Acme Engineering",
                Some("acme-engineering"),
            ))
            .await?
        }
    };

    let orion = match Organization::first_where(Organization::slug.eq("orion-labs")).await? {
        Some(org) => org,
        None => {
            Box::pin(create_organization_with_defaults(
                &linh,
                "Orion Labs",
                Some("orion-labs"),
            ))
            .await?
        }
    };

    ensure_org_member(&acme, &linh, OrgRole::Member).await?;
    ensure_org_member(&acme, &sam, OrgRole::Member).await?;
    ensure_org_member(&acme, &jordan, OrgRole::Member).await?;
    ensure_org_member(&orion, &alex, OrgRole::Admin).await?;

    ensure_group_member(&acme, "developers", &alex).await?;
    ensure_group_member(&acme, "developers", &linh).await?;
    ensure_group_member(&acme, "developers", &sam).await?;
    ensure_group_member(&acme, "users", &linh).await?;
    ensure_group_member(&acme, "users", &sam).await?;
    ensure_group_member(&acme, "users", &jordan).await?;

    for (u, org_id) in [
        (&mut alex, acme.id),
        (&mut linh, acme.id),
        (&mut sam, acme.id),
        (&mut jordan, acme.id),
    ] {
        if u.active_organization_id.is_none() {
            update!(u {
                active_organization_id: Some(org_id),
            })
            .await?;
        }
    }

    let backend_team =
        match Team::first_where(Team::organization_id.eq(acme.id) & Team::handle.eq("team-backend")).await? {
            Some(t) => t,
            None => {
                create!(Team {
                    organization_id: acme.id,
                    name: "Backend Platform",
                    handle: "team-backend",
                    description: Some("Core Rust services, APIs, and PostgreSQL infrastructure"),
                    avatar_color: "#0C66E4",
                })
                .await?
            }
        };

    for (member_user, role) in [
        (&linh, TeamRole::Lead),
        (&alex, TeamRole::Member),
        (&sam, TeamRole::Member),
    ] {
        let exists = TeamMember::query()
            .filter(TeamMember::team_id.eq(backend_team.id) & TeamMember::user_id.eq(member_user.id))
            .exists()
            .await?;
        if !exists {
            create!(TeamMember {
                team_id: backend_team.id,
                user_id: member_user.id,
                role,
                created_at: laravel::now(),
            })
            .await?;
        }
    }

    let design_team =
        match Team::first_where(Team::organization_id.eq(acme.id) & Team::handle.eq("team-design")).await? {
            Some(t) => t,
            None => {
                create!(Team {
                    organization_id: acme.id,
                    name: "Design Systems",
                    handle: "team-design",
                    description: Some("UI/UX architecture, accessibility, and localization"),
                    avatar_color: "#6554C0",
                })
                .await?
            }
        };

    for (member_user, role) in [(&jordan, TeamRole::Lead), (&linh, TeamRole::Member)] {
        let exists = TeamMember::query()
            .filter(TeamMember::team_id.eq(design_team.id) & TeamMember::user_id.eq(member_user.id))
            .exists()
            .await?;
        if !exists {
            create!(TeamMember {
                team_id: design_team.id,
                user_id: member_user.id,
                role,
                created_at: laravel::now(),
            })
            .await?;
        }
    }

    let kan = ensure_project(
        &acme,
        "KAN",
        "Kanban Core",
        "Continuous delivery workflow for core product requests",
        ProjectTemplate::Kanban,
        &alex,
        "#0C66E4",
    )
    .await?;

    let orion_proj = ensure_project(
        &acme,
        "ORION",
        "Orion Platform",
        "Flagship Scrum initiative for multi-tenant collaboration",
        ProjectTemplate::Scrum,
        &linh,
        "#1F845A",
    )
    .await?;

    let ops = ensure_project(
        &orion,
        "OPS",
        "Cloud Operations",
        "Infrastructure reliability and release automation",
        ProjectTemplate::Scrum,
        &linh,
        "#E56910",
    )
    .await?;

    for proj in [&kan, &orion_proj] {
        ensure_project_role(proj, "Administrators", &alex).await?;
        ensure_project_role(proj, "Developers", &linh).await?;
        ensure_project_role(proj, "Developers", &sam).await?;
        ensure_project_role(proj, "Viewers", &jordan).await?;
    }
    ensure_project_role(&ops, "Administrators", &linh).await?;
    ensure_project_role(&ops, "Administrators", &alex).await?;

    Box::pin(ensure_organization_metadata_defaults(acme.id)).await?;
    Box::pin(ensure_organization_metadata_defaults(orion.id)).await?;

    let has_orion_issues = Issue::query()
        .filter(Issue::project_id.eq(orion_proj.id))
        .exists()
        .await?;
    if !has_orion_issues {
        let epic_type = IssueType::first_where(IssueType::organization_id.eq(acme.id) & IssueType::slug.eq("epic"))
            .await?
            .or_abort(500)?;
        let story_type = IssueType::first_where(IssueType::organization_id.eq(acme.id) & IssueType::slug.eq("story"))
            .await?
            .or_abort(500)?;
        let subtask_type =
            IssueType::first_where(IssueType::organization_id.eq(acme.id) & IssueType::slug.eq("sub-task"))
                .await?
                .or_abort(500)?;
        let todo_status = Status::first_where(Status::organization_id.eq(acme.id) & Status::slug.eq("to-do"))
            .await?
            .or_abort(500)?;
        let in_progress_status =
            Status::first_where(Status::organization_id.eq(acme.id) & Status::slug.eq("in-progress"))
                .await?
                .or_abort(500)?;
        let high_prio = Priority::first_where(Priority::organization_id.eq(acme.id) & Priority::slug.eq("high"))
            .await?
            .or_abort(500)?;

        let epic = Box::pin(create_issue(CreateIssueParams {
            project: orion_proj.clone(),
            reporter: alex.clone(),
            issue_type_id: epic_type.id,
            status_id: Some(in_progress_status.id),
            priority_id: Some(high_prio.id),
            summary: "Multi-tenant Issue Collaboration Core".into(),
            description_json: Some(serde_json::json!({
                "type": "doc",
                "content": [{
                    "type": "paragraph",
                    "content": [{ "type": "text", "text": "Deliver unified issue tracking, TipTap rich collaboration, and Reverb real-time presence." }]
                }]
            })),
            assignee_id: Some(linh.id),
            team_id: Some(backend_team.id),
            parent_id: None,
            epic_id: None,
            story_points: Some(13.0),
            original_estimate_minutes: Some(1440),
            start_date: None,
            due_date: None,
            labels: vec!["platform".into(), "m1".into()],
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        }))
        .await?;

        let story = Box::pin(create_issue(CreateIssueParams {
            project: orion_proj.clone(),
            reporter: linh.clone(),
            issue_type_id: story_type.id,
            status_id: Some(todo_status.id),
            priority_id: Some(high_prio.id),
            summary: "Implement optimistic concurrency conflict detection on descriptions".into(),
            description_json: None,
            assignee_id: Some(sam.id),
            team_id: Some(backend_team.id),
            parent_id: None,
            epic_id: Some(epic.id),
            story_points: Some(5.0),
            original_estimate_minutes: Some(480),
            start_date: None,
            due_date: None,
            labels: vec!["realtime".into()],
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        }))
        .await?;

        let _subtask = Box::pin(create_issue(CreateIssueParams {
            project: orion_proj.clone(),
            reporter: sam.clone(),
            issue_type_id: subtask_type.id,
            status_id: Some(todo_status.id),
            priority_id: None,
            summary: "Add 409 Conflict banner with Reload and Overwrite actions".into(),
            description_json: None,
            assignee_id: Some(linh.id),
            team_id: None,
            parent_id: Some(story.id),
            epic_id: Some(epic.id),
            story_points: None,
            original_estimate_minutes: Some(120),
            start_date: None,
            due_date: None,
            labels: Vec::new(),
            component_ids: Vec::new(),
            fix_version_ids: Vec::new(),
            affects_version_ids: Vec::new(),
            automation_depth: 0,
        }))
        .await?;
    }

    Ok(())
}
