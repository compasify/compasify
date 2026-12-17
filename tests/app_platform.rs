#![recursion_limit = "256"]
//! The platform uses synthetic host attestations and the isolated test database.
#[path = "app_platform/development.rs"]
mod development;
#[path = "app_platform/egress.rs"]
mod egress;
#[path = "app_platform/extensions.rs"]
mod extensions;
#[path = "app_platform/lifecycle.rs"]
mod lifecycle;
#[path = "app_platform/package.rs"]
mod package;
#[path = "app_platform/package_cli.rs"]
mod package_cli;
#[path = "app_platform/races.rs"]
mod races;
#[path = "app_platform/wasm.rs"]
mod wasm;
use app::actions::apps::{
    Caller, SystemAction, TenantAction, authorize_call, authorize_system, authorize_tenant,
    namespace::{LegacyName, NamespaceError, check_new_name, legacy_names, validate_release},
    recheck_call,
};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{
    DefaultAssignee, OrgRole, OrganizationMember, PermissionScheme, PluginInstallation, Project, ProjectRole,
    ProjectRoleAssignment, ProjectTemplate, SubjectType, User,
};
use integration_sdk::{
    app_grants::{Installation, Invocation, Policy, ProjectOverride, Resource, Scope, Source, SystemPolicy},
    app_manifest::{AppManifest, Capability, HostSupport, ManifestError, Origin, Release, Runtime},
};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

fn sync_release() -> (Release, HostSupport) {
    let manifest = AppManifest::parse(
        &serde_json::to_vec(&json!({
            "manifest_version":1,"id":"fixture-sync","version":"1.0.0","targets":["native","wasm"],
            "contract":{"entry":"scan","input":"scan-v1","output":"report-v1"},"capabilities":["sync:read"]
        }))
        .unwrap(),
    )
    .unwrap();
    (
        Release {
            manifest,
            digest: "a".repeat(64),
            publisher_id: "compasify".into(),
            origin: Origin::OfficialBinary,
        },
        HostSupport {
            runtimes: [Runtime::Native, Runtime::Wasm].into(),
            capabilities: [Capability::SyncRead].into(),
            issue_panel: false,
        },
    )
}

#[test]
fn reserved_products_and_legacy_names_cannot_change_owners() {
    let (mut r, support) = sync_release();
    for id in ["sync-redmine", "sync-trello", "test-cases", "dev-github"] {
        r.manifest.id = id.into();
        let mut impostor = r.clone();
        impostor.origin = Origin::ReviewedPackage;
        impostor.publisher_id = "other".into();
        assert_eq!(
            validate_release(&impostor, &support, None),
            Err(ManifestError::OwnerMismatch)
        );
        impostor.origin = Origin::SelfBuild;
        assert_eq!(
            validate_release(&impostor, &support, None),
            Err(ManifestError::OwnerMismatch)
        );
        let mut updated = r.clone();
        updated.origin = Origin::ReviewedPackage;
        validate_release(&updated, &support, Some(&r)).unwrap();
    }
    let old = |org, id: &str| LegacyName {
        organization_id: org,
        project_id: None,
        plugin_id: id.to_owned(),
    };
    assert_eq!(
        check_new_name("new-app", &[old(1, "old"), old(1, "OLD")]),
        Err(NamespaceError::DuplicateScope)
    );
    assert_eq!(
        check_new_name("new-app", &[old(1, "old"), old(2, "Old")]),
        Err(NamespaceError::NameCollision)
    );
    check_new_name("new-app", &[old(1, "old"), old(2, "old")]).unwrap();
    assert_eq!(check_new_name("dev-github", &[]), Err(NamespaceError::AlreadyInstalled));
}

async fn join(user: &User, organization_id: u64, role: OrgRole) -> laravel::Result<()> {
    create!(OrganizationMember {
        organization_id: organization_id,
        user_id: user.id,
        role: role,
        joined_at: laravel::now()
    })
    .await?;
    Ok(())
}

async fn project(organization_id: u64, key: &str) -> laravel::Result<Project> {
    let scheme = PermissionScheme::first_where(
        PermissionScheme::organization_id.eq(organization_id) & PermissionScheme::is_default.eq(true),
    )
    .await?
    .unwrap();
    create!(Project {
        organization_id: organization_id,
        key: key,
        name: key,
        template: ProjectTemplate::Scrum,
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: scheme.id
    })
    .await
}

#[laravel::test]
async fn independent_roles_check_each_operation_and_the_exact_tenant(_app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let admin = User::factory().create().await?;
    let system = User::factory().super_admin().create().await?;
    let both = User::factory().super_admin().create().await?;
    let developer = User::factory().create().await?;
    let member = User::factory().create().await?;
    let manager = User::factory().create().await?;
    let a = create_organization_with_defaults(&owner, "Apps A", None).await?;
    let b = create_organization_with_defaults(&both, "Apps B", None).await?;
    join(&admin, a.id, OrgRole::Admin).await?;
    join(&both, a.id, OrgRole::Admin).await?;
    join(&member, a.id, OrgRole::Member).await?;
    join(&manager, a.id, OrgRole::Member).await?;
    let p = project(a.id, "APPONE").await?;
    let q = project(b.id, "APPTWO").await?;
    let administrators =
        ProjectRole::first_where(ProjectRole::organization_id.eq(a.id) & ProjectRole::name.eq("Administrators"))
            .await?
            .unwrap();
    create!(ProjectRoleAssignment {
        project_id: p.id,
        project_role_id: administrators.id,
        subject_type: SubjectType::User,
        subject_id: manager.id
    })
    .await?;
    let scope = Scope {
        organization_id: a.id,
        project_id: Some(p.id),
    };
    let install = |u| {
        authorize_tenant(
            u,
            Source::Session,
            scope,
            "test-cases",
            None,
            SystemPolicy::Normal,
            TenantAction::Install,
        )
    };
    for action in [
        SystemAction::Upload,
        SystemAction::Approve,
        SystemAction::Deploy,
        SystemAction::Upgrade,
        SystemAction::Rollback,
        SystemAction::InstallSystem,
        SystemAction::DropSchema,
    ] {
        for user in [&owner, &admin, &member, &manager, &developer] {
            assert!(authorize_system(user, Source::Session, action).await.is_err());
        }
        for user in [&system, &both] {
            authorize_system(user, Source::Session, action).await?;
            for source in [Source::Automation, Source::Mcp, Source::Schedule] {
                assert!(authorize_system(user, source, action).await.is_err());
            }
        }
    }
    for user in [&owner, &admin, &both] {
        install(user).await?;
    }
    for user in [&system, &member, &manager, &developer] {
        assert!(install(user).await.is_err());
    }
    assert!(
        authorize_tenant(
            &both,
            Source::Session,
            Scope {
                project_id: Some(q.id),
                ..scope
            },
            "test-cases",
            None,
            SystemPolicy::Normal,
            TenantAction::Install
        )
        .await
        .is_err()
    );
    let row = create!(PluginInstallation {
        organization_id: a.id,
        project_id: Some(p.id),
        plugin_id: "test-cases",
        display_name: "Test Cases",
        category: "app",
        enabled: false
    })
    .await?;
    let names = legacy_names().await?;
    assert_eq!(
        check_new_name("test-cases", &names),
        Err(NamespaceError::AlreadyInstalled)
    );
    let manage = |u, action| {
        authorize_tenant(
            u,
            Source::Session,
            scope,
            "test-cases",
            Some(row.id),
            SystemPolicy::Required { policy_id: 2 },
            action,
        )
    };
    manage(&admin, TenantAction::Configure).await?;
    assert!(manage(&system, TenantAction::Configure).await.is_err());
    for action in [
        TenantAction::Enable,
        TenantAction::Disable,
        TenantAction::Uninstall,
        TenantAction::RestoreInheritance,
    ] {
        assert!(manage(&both, action).await.is_err());
    }
    assert!(!PluginInstallation::find_or_fail(row.id).await?.enabled);
    Ok(())
}

#[laravel::test]
async fn worker_rechecks_permissions_and_generation_at_effect_time(_app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Apps worker", None).await?;
    let p = project(org.id, "APPJOB").await?;
    let scope = Scope {
        organization_id: org.id,
        project_id: Some(p.id),
    };
    let (release, support) = sync_release();
    let grants = &support.capabilities;
    let row = Installation {
        scope,
        id: 17,
        generation: 1,
        data_region_id: 21,
        app_id: release.manifest.id.clone(),
        publisher_id: release.publisher_id.clone(),
        release_digest: release.digest.clone(),
        policy_id: None,
        enabled: true,
        approved: grants.clone(),
    };
    let mut policy = Policy {
        release: &release,
        support: &support,
        scope,
        system: SystemPolicy::Normal,
        org_blocked: false,
        system_grants: grants,
        org_grants: grants,
        organization: None,
        project: ProjectOverride::Installed(&row),
    };
    let invocation = Invocation {
        actor_id: owner.id,
        token_id: None,
        scope,
        resource: Resource::Project(p.id),
        source: Source::Worker,
        app_id: row.app_id.clone(),
        installation_id: row.id,
        generation: row.generation,
        digest: row.release_digest.clone(),
        operation_id: "run-04".into(),
        deadline_ms: u64::MAX,
        required: grants.clone(),
    };
    let caller = Caller {
        user: &owner,
        source: Source::Worker,
        token_id: None,
    };
    let permit = authorize_call(&caller, &policy, &invocation).await?;
    recheck_call(&caller, &policy, &permit).await?;
    let mut updated = row.clone();
    updated.generation += 1;
    policy.project = ProjectOverride::Installed(&updated);
    assert!(recheck_call(&caller, &policy, &permit).await.is_err());
    policy.project = ProjectOverride::Installed(&row);
    let mut membership = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(owner.id),
    )
    .await?
    .unwrap();
    laravel::model::update!(membership { role: OrgRole::Member }).await?;
    assert!(recheck_call(&caller, &policy, &permit).await.is_err());
    Ok(())
}
