use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    DefaultAssignee, GranteeType, Group, GroupMember, OrgRole, OrganizationMember, PermissionScheme,
    PermissionSchemeGrant, Project, ProjectPermission, ProjectPolicy, ProjectRole, ProjectRoleAssignment,
    ProjectTemplate, SubjectType, User,
};
use app::services::permissions::{PermissionContext, PermissionService};
use laravel::auth::Access;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn cross_org_access_is_404_and_all_17_permission_variants_enforce_403(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org_member = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Shield Org", Some("shield-org")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: org_member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    // Empty custom permission scheme (grants nothing initially)
    let restricted_scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Strict Scheme",
        is_default: false,
    })
    .await?;

    let dev_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Developers"))
            .await?
            .expect("Developers role");

    let project = create!(Project {
        organization_id: org.id,
        key: "SEC",
        name: "Security Test",
        template: ProjectTemplate::Scrum,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: restricted_scheme.id,
    })
    .await?;

    // 1. Cross-organization outsider receives 404 (Access::deny_as_not_found)
    assert_eq!(
        ProjectPolicy::browse(&outsider, &project).await?,
        Access::deny_as_not_found()
    );
    app.get(format!("/projects/{}/settings", project.id))
        .acting_as(&outsider)
        .await
        .assert_not_found();

    // 2. Org owner bypasses scheme restrictions
    assert_eq!(ProjectPolicy::administer(&owner, &project).await?, Access::allow());

    // 3. Org member without grants gets 403 on every single ProjectPermission capability
    for &perm in ProjectPermission::ALL {
        let access = ProjectPolicy::has_permission(&org_member, &project, perm).await?;
        assert!(
            access != Access::allow() && access != Access::deny_as_not_found(),
            "Expected 403 deny for {perm:?}, got {access:?}"
        );
    }

    // Also verify HTTP 403 on project settings & role assignment for org_member with BrowseProjects only
    let browse_grant = create!(PermissionSchemeGrant {
        permission_scheme_id: restricted_scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::ProjectRole,
        grantee_id: Some(dev_role.id),
    })
    .await?;

    create!(ProjectRoleAssignment {
        project_id: project.id,
        project_role_id: dev_role.id,
        subject_type: SubjectType::User,
        subject_id: org_member.id,
    })
    .await?;

    app.get(format!("/projects/{}/settings", project.id))
        .acting_as(&org_member)
        .await
        .assert_ok();

    app.patch(format!("/projects/{}/settings", project.id))
        .acting_as(&org_member)
        .json(json!({ "name": "Hacked" }))
        .await
        .assert_forbidden();

    app.post(format!("/projects/{}/roles", project.id))
        .acting_as(&org_member)
        .json(json!({
            "project_role_id": dev_role.id,
            "subject_type": "user",
            "subject_id": org_member.id,
        }))
        .await
        .assert_forbidden();

    browse_grant.delete().await?;

    // 4. Grant each capability individually to Developers role and confirm only that capability passes
    for &perm in ProjectPermission::ALL {
        let grant = create!(PermissionSchemeGrant {
            permission_scheme_id: restricted_scheme.id,
            permission: perm,
            grantee_type: GranteeType::ProjectRole,
            grantee_id: Some(dev_role.id),
        })
        .await?;

        assert_eq!(
            ProjectPolicy::has_permission(&org_member, &project, perm).await?,
            Access::allow(),
            "Expected allow when {perm:?} is granted"
        );

        for &other in ProjectPermission::ALL {
            if other != perm {
                assert_ne!(
                    ProjectPolicy::has_permission(&org_member, &project, other).await?,
                    Access::allow(),
                    "Expected {other:?} to remain denied when only {perm:?} is granted"
                );
            }
        }

        grant.delete().await?;
    }

    // 5. Verify Reporter & Assignee context-sensitive grants
    let reporter_grant = create!(PermissionSchemeGrant {
        permission_scheme_id: restricted_scheme.id,
        permission: ProjectPermission::EditOwnComments,
        grantee_type: GranteeType::Reporter,
    })
    .await?;

    assert_eq!(
        PermissionService::authorize_project_with_context(
            &org_member,
            &project,
            ProjectPermission::EditOwnComments,
            PermissionContext {
                reporter_id: Some(org_member.id),
                assignee_id: None,
            },
        )
        .await?,
        Access::allow()
    );
    assert_ne!(
        PermissionService::authorize_project_with_context(
            &org_member,
            &project,
            ProjectPermission::EditOwnComments,
            PermissionContext {
                reporter_id: Some(owner.id),
                assignee_id: None,
            },
        )
        .await?,
        Access::allow()
    );
    reporter_grant.delete().await?;

    // 6. Verify site-admins group grants full access
    let site_admins = Group::first_where(Group::organization_id.eq(org.id) & Group::slug.eq("site-admins"))
        .await?
        .expect("site-admins group");
    create!(GroupMember {
        group_id: site_admins.id,
        user_id: org_member.id,
        created_at: laravel::now(),
    })
    .await?;

    assert_eq!(ProjectPolicy::administer(&org_member, &project).await?, Access::allow());

    Ok(())
}
