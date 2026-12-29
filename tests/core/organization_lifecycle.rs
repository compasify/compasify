use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::organizations::purge::purge_due;
use app::console::process_recurring_tasks;
use app::models::{
    OidcProvider, OrgRole, Organization, OrganizationDomain, OrganizationMember, Project, SystemSetting, User,
};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

struct Workspace {
    owner: User,
    admin: User,
    org: Organization,
    project: Project,
}

async fn workspace(app: &Application) -> laravel::Result<Workspace> {
    let owner = User::factory().create().await?;
    let admin = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Acme", None).await?;
    join(&org, &admin, OrgRole::Admin).await?;
    app.post("/projects")
        .acting_as(&owner)
        .form([("name", "Apollo"), ("key", "APO"), ("template", "kanban")])
        .await
        .assert_redirect();
    let project = Project::first_where(Project::organization_id.eq(org.id))
        .await?
        .expect("project created");
    Ok(Workspace {
        owner,
        admin,
        org,
        project,
    })
}

async fn join(org: &Organization, user: &User, role: OrgRole) -> laravel::Result<()> {
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: user.id,
        role,
        joined_at: laravel::now(),
    })
    .await?;
    Ok(())
}

async fn make_deletion_due(org: &Organization) -> laravel::Result<()> {
    let id = org.id as i64;
    db::query!("UPDATE organizations SET deletion_due_at = now() - interval '1 minute' WHERE id = {id}")
        .update()
        .await?;
    Ok(())
}

#[laravel::test]
async fn a_disabled_organization_is_closed_until_its_owner_enables_it(app: Application) -> laravel::Result<()> {
    let w = workspace(&app).await?;
    let (org_id, project_id) = (w.org.id as i64, w.project.id as i64);
    db::query!(
        "INSERT INTO public_boards (organization_id, project_id, slug, title, board_mode, is_published, created_at, updated_at)
         VALUES ({org_id}, {project_id}, 'acme-roadmap', 'Roadmap', 'roadmap', true, now(), now())"
    )
    .insert()
    .await?;
    let project_page = format!("/projects/{}/board", w.project.id);
    app.get(&project_page).acting_as(&w.admin).await.assert_ok();
    app.get("/public/boards/acme-roadmap").await.assert_ok();

    app.post(format!("/organizations/{}/disablement", w.org.id))
        .acting_as(&w.owner)
        .await
        .assert_redirect_to("/organizations/disabled");

    for user in [&w.owner, &w.admin] {
        app.get(&project_page).acting_as(user).await.assert_not_found();
        app.post(format!("/organizations/switch/{}", w.org.id))
            .acting_as(user)
            .await
            .assert_not_found();
    }
    app.get("/public/boards/acme-roadmap").await.assert_not_found();
    app.get("/organizations/disabled")
        .acting_as(&w.owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Organizations/Disabled")
        .equals("organizations.0.name", "Acme")
        .equals("auth.disabledOrganizationsCount", 1);
    app.get("/organizations/disabled")
        .acting_as(&w.admin)
        .await
        .assert_inertia()
        .equals("organizations", json!([]));

    app.delete(format!("/organizations/{}/disablement", w.org.id))
        .acting_as(&w.owner)
        .await
        .assert_redirect();
    app.get(&project_page).acting_as(&w.admin).await.assert_ok();
    app.get("/public/boards/acme-roadmap").await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn only_owners_and_super_admins_control_the_lifecycle(app: Application) -> laravel::Result<()> {
    let w = workspace(&app).await?;
    let outsider = User::factory().create().await?;
    let super_admin = create!(User::factory() { is_super_admin: true }).await?;
    let disablement = format!("/organizations/{}/disablement", w.org.id);
    let deletion = format!("/organizations/{}/deletion", w.org.id);

    for path in [&disablement, &deletion] {
        app.post(path)
            .acting_as(&w.admin)
            .form([("name", "Acme")])
            .await
            .assert_forbidden();
        app.post(path)
            .acting_as(&outsider)
            .form([("name", "Acme")])
            .await
            .assert_not_found();
    }

    app.post(&disablement)
        .acting_as(&super_admin)
        .from("/admin/system/overview?tab=organizations")
        .await
        .assert_redirect_to("/admin/system/overview?tab=organizations");
    app.delete(&disablement).acting_as(&w.admin).await.assert_not_found();
    app.get("/admin/system/overview")
        .acting_as(&super_admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("organizations.0.members_count", 2)
        .equals("deletionGraceDays", 30);
    app.delete(&disablement).acting_as(&super_admin).await.assert_redirect();
    assert!(Organization::find_or_fail(w.org.id).await?.disabled_at.is_none());
    Ok(())
}

#[laravel::test]
async fn deletion_needs_the_name_and_can_be_undone_until_it_is_due(app: Application) -> laravel::Result<()> {
    let w = workspace(&app).await?;
    let deletion = format!("/organizations/{}/deletion", w.org.id);
    app.post(&deletion)
        .acting_as(&w.owner)
        .form([("name", "Something else")])
        .await
        .assert_invalid(&["name"]);
    assert!(Organization::find_or_fail(w.org.id).await?.disabled_at.is_none());

    app.post(&deletion)
        .acting_as(&w.owner)
        .form([("name", "Acme")])
        .await
        .assert_redirect_to("/organizations/disabled");
    let scheduled = Organization::find_or_fail(w.org.id).await?;
    assert!(scheduled.disabled_at.is_some() && scheduled.deletion_due_at.is_some());
    purge_due().await?;
    assert!(
        Organization::find(w.org.id).await?.is_some(),
        "kept during the restore period"
    );

    app.delete(format!("/organizations/{}/disablement", w.org.id))
        .acting_as(&w.owner)
        .await
        .assert_redirect();
    let restored = Organization::find_or_fail(w.org.id).await?;
    assert!(restored.disabled_at.is_none() && restored.deletion_due_at.is_none());
    Ok(())
}

#[laravel::test]
async fn a_due_deletion_removes_only_that_organization(app: Application) -> laravel::Result<()> {
    let w = workspace(&app).await?;
    let other = create_organization_with_defaults(&w.owner, "Other", None).await?;
    let (org, project) = (w.org.id as i64, w.project.id as i64);
    // Each of these points at a row the same cascade removes.
    db::query!(
        "INSERT INTO recurring_task_rules
            (organization_id, project_id, created_by, issue_type_id, summary, schedule_mode, enabled, next_run_at)
         SELECT {org}, {project}, o.created_by, t.id, 'Weekly', 'weekly', true, now() - interval '1 day'
         FROM organizations o JOIN issue_types t ON t.organization_id = o.id WHERE o.id = {org} LIMIT 1"
    )
    .insert()
    .await?;
    app.post(format!("/organizations/{}/deletion", w.org.id))
        .acting_as(&w.owner)
        .form([("name", "Acme")])
        .await
        .assert_redirect();

    process_recurring_tasks().await?;
    assert_eq!(
        db::query!("SELECT count(*) FROM issues WHERE organization_id = {org}")
            .scalar::<i64>()
            .await?,
        Some(0),
        "scheduled work stops while the organization is closed"
    );

    make_deletion_due(&w.org).await?;
    purge_due().await?;
    assert!(Organization::find(w.org.id).await?.is_none());
    assert!(Project::find(w.project.id).await?.is_none());
    assert!(Organization::find(other.id).await?.is_some());
    assert!(User::find(w.admin.id).await?.is_some());
    Ok(())
}

#[laravel::test]
async fn a_disabled_organization_no_longer_forces_single_sign_on(app: Application) -> laravel::Result<()> {
    let w = workspace(&app).await?;
    SystemSetting::current().await?;
    let org = w.org.id as i64;
    db::query!(
        "INSERT INTO organization_domains (organization_id, domain, verification_token, verified_at, sso_enforced,
            created_at, updated_at)
         VALUES ({org}, 'acme.test', 'token', now(), true, now(), now())"
    )
    .insert()
    .await?;
    assert!(
        OrganizationDomain::query()
            .filter(OrganizationDomain::organization_id.eq(w.org.id))
            .exists()
            .await?
    );
    create!(OidcProvider::factory() {
        organization_id: w.org.id,
        slug: "acme-sso",
        is_active: true,
    })
    .await?;
    create!(User::factory() { email: "mai@acme.test" }).await?;
    let credentials = [("email", "mai@acme.test"), ("password", "password")];
    app.post("/login").form(credentials).await.assert_invalid(&["email"]);

    app.post(format!("/organizations/{}/disablement", w.org.id))
        .acting_as(&w.owner)
        .await
        .assert_redirect();
    app.post("/logout").await;
    app.get("/auth/oidc/acme-sso/redirect").await.assert_not_found();
    app.post("/login").form(credentials).await.assert_authenticated();
    Ok(())
}
