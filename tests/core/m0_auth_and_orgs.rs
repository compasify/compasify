use app::mail::{ResetPasswordMail, VerifyEmailMail};
use app::models::{
    Group, OrgRole, Organization, OrganizationInvitation, OrganizationMember, PersonalApiToken, SystemSetting, Team,
    User,
};
use app::seeders;
use laravel::auth::social::{self, Provider};
use laravel::db::{self, col};
use laravel::http::client::Attachment;
use laravel::mail;
use laravel::model::{create, update};
use laravel::storage;
use laravel::testing::prelude::*;

fn db_sessions_app() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

fn live_oauth_app() -> Application {
    app::testing::configure().with_env("OAUTH_MODE", "live").create()
}

#[laravel::test]
async fn user_registration_sends_verification_without_creating_org(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    create!(User::factory() { is_super_admin: true }).await?;
    let mut settings = SystemSetting::current().await?;
    update!(settings {
        allow_public_registration: true,
    })
    .await?;

    let response = app
        .post("/register")
        .form([
            ("name", "Alice Chen"),
            ("email", "Alice@Example.com"),
            ("password", "secret1234"),
            ("password_confirmation", "secret1234"),
            ("organization_name", "Alpha Studio"),
            ("locale", "vi"),
        ])
        .await;

    response.assert_redirect_to("/your-work").assert_authenticated();

    let user = User::first_where(User::email.eq("alice@example.com"))
        .await?
        .expect("registered user exists");
    assert_eq!(user.locale, "vi");
    assert!(user.active_organization_id.is_none());
    assert!(!Organization::query().exists().await?);

    app.get("/your-work")
        .acting_as(&user)
        .await
        .assert_redirect_to("/organizations/settings");
    app.get("/organizations/settings")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("canCreateOrganization", false);
    assert!(!Organization::query().exists().await?);

    let emails = mail.queued::<VerifyEmailMail>();
    assert_eq!(emails.len(), 1);
    let verify_url = emails[0].mailable().url.clone();

    app.get(&verify_url)
        .acting_as(&user)
        .await
        .assert_redirect_to("/your-work");

    let refreshed = User::find_or_fail(user.id).await?;
    assert!(refreshed.email_verified_at.is_some());

    Ok(())
}

#[laravel::test]
async fn super_admin_controls_self_service_organization_creation(app: Application) -> laravel::Result<()> {
    let super_admin = create!(User::factory() { is_super_admin: true }).await?;
    let user = User::factory().create().await?;
    let settings_path = "/admin/system-settings";
    let enable = serde_json::json!({ "allow_self_service_organizations": true });

    app.get(settings_path)
        .acting_as(&super_admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Admin/SystemSettings")
        .equals("allowSelfServiceOrganizations", false);
    app.get(settings_path).acting_as(&user).await.assert_forbidden();
    app.patch(settings_path)
        .acting_as(&user)
        .json(enable.clone())
        .await
        .assert_forbidden();

    app.post("/organizations")
        .acting_as(&user)
        .form([("name", "Blocked")])
        .await
        .assert_forbidden();
    app.post("/organizations")
        .acting_as(&super_admin)
        .form([("name", "Managed")])
        .await
        .assert_redirect();

    app.patch(settings_path)
        .acting_as(&super_admin)
        .json(enable)
        .await
        .assert_redirect_to(settings_path);
    app.get("/organizations/settings")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("canCreateOrganization", true);
    app.post("/organizations")
        .acting_as(&user)
        .form([("name", "Self-service")])
        .await
        .assert_redirect();
    let org = Organization::first_where(Organization::name.eq("Self-service"))
        .await?
        .unwrap();
    let membership = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(user.id),
    )
    .await?
    .unwrap();
    assert_eq!(membership.role, OrgRole::Owner);

    app.patch(settings_path)
        .acting_as(&super_admin)
        .json(serde_json::json!({ "allow_self_service_organizations": false }))
        .await
        .assert_redirect_to(settings_path);
    app.post("/organizations")
        .acting_as(&user)
        .form([("name", "Blocked again")])
        .await
        .assert_forbidden();
    assert!(Organization::find(org.id).await?.is_some());
    Ok(())
}

#[laravel::test]
async fn project_creation_requires_owner_or_admin_in_active_organization(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let user = User::factory().create().await?;
    let create_org = app::actions::organizations::bootstrap::create_organization_with_defaults;
    let allowed = create_org(&owner, "Admin workspace", None).await?;
    let denied = create_org(&owner, "Member workspace", None).await?;
    for (org_id, role) in [(allowed.id, OrgRole::Admin), (denied.id, OrgRole::Member)] {
        create!(OrganizationMember {
            organization_id: org_id,
            user_id: user.id,
            role
        })
        .await?;
    }

    app.post(format!("/organizations/switch/{}", denied.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    let user = User::find_or_fail(user.id).await?;
    app.get("/projects")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("canCreateProject", false);
    app.get("/projects/create").acting_as(&user).await.assert_forbidden();
    use app::models::{NotificationScheme, PermissionScheme, Project};
    let permission = PermissionScheme::first_where(
        PermissionScheme::organization_id.eq(allowed.id) & PermissionScheme::is_default.eq(true),
    )
    .await?
    .unwrap();
    let notification = NotificationScheme::first_where(
        NotificationScheme::organization_id.eq(allowed.id) & NotificationScheme::is_default.eq(true),
    )
    .await?
    .unwrap();
    let gallery = json!({"name":"Gallery", "key":"GAL", "template":"scrum", "blueprint_key":"blank",
        "permission_scheme_id":permission.id,"notification_scheme_id":notification.id});
    app.post("/projects")
        .acting_as(&user)
        .json(gallery.clone())
        .await
        .assert_forbidden();
    let project = [("name", "Admin project"), ("key", "ADM"), ("template", "scrum")];
    app.post("/projects")
        .acting_as(&user)
        .form(project)
        .await
        .assert_forbidden();

    app.post(format!("/organizations/switch/{}", allowed.id))
        .acting_as(&user)
        .await
        .assert_redirect();
    let user = User::find_or_fail(user.id).await?;
    app.get("/projects/create")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("canCreateProject", true)
        .equals("canManageSchemes", true);
    app.post("/projects")
        .acting_as(&user)
        .json(gallery)
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    let created = Project::first_where(Project::organization_id.eq(allowed.id) & Project::key.eq("GAL"))
        .await?
        .unwrap();
    assert_eq!(created.permission_scheme_id, permission.id);
    assert_eq!(created.notification_scheme_id, Some(notification.id));
    let foreign = PermissionScheme::first_where(
        PermissionScheme::organization_id.eq(denied.id) & PermissionScheme::is_default.eq(true),
    )
    .await?
    .unwrap();
    app.post("/projects")
        .acting_as(&user)
        .json(json!({"name":"Invalid", "key":"INV", "template":"scrum", "permission_scheme_id":foreign.id}))
        .await
        .assert_unprocessable();
    app.post("/projects")
        .acting_as(&user)
        .form(project)
        .await
        .assert_redirect()
        .assert_session_missing("errors");
    Ok(())
}

#[laravel::test]
async fn password_reset_flow_works(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = create!(User::factory() {
        email: "reset@example.com",
        password: "old-password1",
        locale: "vi",
    })
    .await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();

    let emails = mail.queued::<ResetPasswordMail>();
    assert_eq!(emails.len(), 1);
    assert_eq!(emails[0].subject(), "Đặt lại mật khẩu");
    assert!(
        emails[0]
            .html()
            .is_some_and(|html| html.contains("hết hạn sau 60 phút"))
    );
    let token = emails[0].mailable().token.clone();

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "new-password1"),
            ("password_confirmation", "new-password1"),
        ])
        .await
        .assert_redirect_to("/login");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "new-password1")])
        .await
        .assert_redirect_to("/your-work")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test(app = db_sessions_app)]
async fn database_sessions_can_be_revoked(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() {
        email: "sessions@example.com",
        password: "password123",
    })
    .await?;

    let login_res = app
        .post("/login")
        .form([("email", "sessions@example.com"), ("password", "password123")])
        .await;
    login_res.assert_redirect_to("/your-work");

    let count: u64 = db::table("sessions")
        .filter(col("user_id").eq(user.id as i64))
        .count()
        .await?;
    assert!(count >= 1);

    let session_id: String = db::table("sessions")
        .filter(col("user_id").eq(user.id as i64))
        .value("id")
        .await?
        .expect("session row exists");

    app.delete(format!("/profile/sessions/{session_id}"))
        .with_cookies_from(&login_res)
        .await
        .assert_redirect();

    let remaining: u64 = db::table("sessions").filter(col("id").eq(&session_id)).count().await?;
    assert_eq!(remaining, 0);

    Ok(())
}

#[laravel::test(app = live_oauth_app)]
async fn live_oauth_social_fake_signs_in_without_creating_org(app: Application) -> laravel::Result<()> {
    create!(User::factory() { is_super_admin: true }).await?;
    let mut settings = SystemSetting::current().await?;
    update!(settings {
        allow_public_registration: true,
    })
    .await?;
    let social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-999")
            .name("Grace Hopper")
            .verified_email("grace@example.com"),
    );

    app.get("/auth/google/redirect").await.assert_redirect();
    social.assert_redirected(Provider::GOOGLE);

    let response = app.get("/auth/google/callback").await;
    response.assert_redirect_to("/your-work");

    let user = User::first_where(User::email.eq("grace@example.com"))
        .await?
        .expect("oauth user created");
    assert!(user.active_organization_id.is_none());
    assert!(!Organization::query().exists().await?);

    Ok(())
}

#[laravel::test]
async fn unconfigured_oauth_provider_returns_404_without_stub(app: Application) -> laravel::Result<()> {
    create!(User::factory() { is_super_admin: true }).await?;
    app.get("/auth/github/redirect").await.assert_not_found();
    app.get("/auth/github/stub?state=test").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn org_switching_invitations_groups_teams_and_api_tokens(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let _disk = storage::fake("local")?;

    let mut owner = create!(User::factory() { is_super_admin: true }).await?;
    let mut invitee = User::factory().create().await?;

    // Owner creates an organization via web endpoint
    app.post("/organizations")
        .acting_as(&owner)
        .form([("name", "Nova Corp"), ("slug", "nova-corp")])
        .await
        .assert_redirect();

    owner.refresh().await?;

    let nova = Organization::first_where(Organization::slug.eq("nova-corp"))
        .await?
        .expect("Nova Corp created");

    // Owner sends email invitation to invitee
    let invite_res = app
        .post("/organizations/invitations")
        .acting_as(&owner)
        .form([
            ("email", invitee.email.as_str()),
            ("role", "member"),
            ("is_link_invite", "false"),
        ])
        .await;
    invite_res.assert_redirect().assert_session_missing("errors");

    let inv = OrganizationInvitation::first_where(
        OrganizationInvitation::organization_id.eq(nova.id) & OrganizationInvitation::email.eq(&invitee.email),
    )
    .await?
    .expect("invitation stored");
    assert!(!inv.is_link_invite);

    // Owner creates a reusable invite link and invitee accepts it
    let link_res = app
        .post("/organizations/invitations")
        .acting_as(&owner)
        .form([("role", "member"), ("is_link_invite", "true")])
        .await;
    link_res.assert_redirect();

    let dev_items = app.get("/_dev/mailbox").await.json();
    let invite_link = dev_items["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["to"] == invitee.email.as_str() && item["kind"] == "organization_invite")
        .and_then(|item| item["url"].as_str())
        .expect("dev mailbox recorded invite url")
        .to_owned();

    let path = invite_link
        .split("://")
        .nth(1)
        .and_then(|s| s.find('/').map(|idx| &s[idx..]))
        .unwrap_or(&invite_link);

    app.post(path)
        .acting_as(&invitee)
        .await
        .assert_redirect_to("/your-work");

    invitee.refresh().await?;

    let is_member = OrganizationMember::query()
        .filter(OrganizationMember::organization_id.eq(nova.id) & OrganizationMember::user_id.eq(invitee.id))
        .exists()
        .await?;
    assert!(is_member);

    // Owner creates a group and adds invitee
    app.post("/organizations/groups")
        .acting_as(&owner)
        .form([("name", "QA Engineers")])
        .await
        .assert_redirect();

    let qa_group = Group::first_where(Group::organization_id.eq(nova.id) & Group::slug.eq("qa-engineers"))
        .await?
        .expect("group created");

    app.post(format!("/organizations/groups/{}/members", qa_group.id))
        .acting_as(&owner)
        .form([("user_id", invitee.id.to_string().as_str())])
        .await
        .assert_redirect();

    // Owner creates a team and adds invitee
    app.post("/teams")
        .acting_as(&owner)
        .form([("name", "Core Platform"), ("handle", "core")])
        .await
        .assert_redirect();

    let team = Team::first_where(Team::organization_id.eq(nova.id) & Team::handle.eq("team-core"))
        .await?
        .expect("team created");

    app.post(format!("/teams/{}/members", team.id))
        .acting_as(&owner)
        .form([("user_id", invitee.id.to_string().as_str()), ("role", "lead")])
        .await
        .assert_redirect();

    // Quick search finds team & member
    app.get("/search/quick?q=Core")
        .acting_as(&invitee)
        .await
        .assert_ok()
        .assert_json_path("teams.0.handle", "team-core");

    // Locale & theme cookies
    app.patch("/profile/locale")
        .acting_as(&invitee)
        .form([("locale", "vi")])
        .await
        .assert_cookie("locale", "vi");

    app.patch("/profile/theme")
        .acting_as(&invitee)
        .form([("theme", "dark")])
        .await
        .assert_cookie("theme", "dark");

    // Avatar upload & auth-served route
    app.post("/profile/avatar")
        .acting_as(&invitee)
        .attach("avatar", Attachment::fake_image("avatar.png", 64, 64))
        .await
        .assert_redirect();

    app.get(format!("/profile/avatar/{}", invitee.id))
        .acting_as(&owner)
        .await
        .assert_ok();

    // Personal API Token + /api/v1/me
    let tok_res = app
        .post("/profile/api-tokens")
        .acting_as(&owner)
        .json(json!({ "name": "CI Token" }))
        .await;
    tok_res.assert_created();
    let plaintext = tok_res.json()["plaintext_token"]
        .as_str()
        .expect("plaintext token")
        .to_owned();

    app.get("/api/v1/me")
        .token(&plaintext)
        .await
        .assert_ok()
        .assert_json_path("user.email", owner.email.as_str());

    let token_record = PersonalApiToken::first_where(PersonalApiToken::user_id.eq(owner.id))
        .await?
        .expect("token record");

    let suspension = format!("/profile/api-tokens/{}/suspend", token_record.id);
    app.post(&suspension)
        .acting_as(&invitee)
        .json(json!({}))
        .await
        .assert_not_found();
    app.get("/api/v1/me").token(&plaintext).await.assert_ok();

    app.post(&suspension)
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok();
    app.get("/api/v1/me").token(&plaintext).await.assert_unauthorized();
    app.delete(&suspension)
        .acting_as(&invitee)
        .json(json!({}))
        .await
        .assert_not_found();
    app.get("/api/v1/me").token(&plaintext).await.assert_unauthorized();

    app.delete(&suspension)
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_ok();
    app.get("/api/v1/me").token(&plaintext).await.assert_ok();

    app.delete(format!("/profile/api-tokens/{}", token_record.id))
        .acting_as(&owner)
        .json(json!({}))
        .await
        .assert_no_content();

    app.get("/api/v1/me").token(&plaintext).await.assert_unauthorized();

    Ok(())
}

#[laravel::test]
async fn organizations_seeder_populates_multi_org_workspace(app: Application) -> laravel::Result<()> {
    app.seed(seeders::organizations).await;

    let admin = User::first_where(User::email.eq("admin@compasify.dev"))
        .await?
        .expect("seeded admin user");

    app.get("/your-work")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("YourWork/Index");

    Ok(())
}

#[laravel::test]
async fn org_global_project_creation_permissions_and_member_role_updates(app: Application) -> laravel::Result<()> {
    use app::actions::organizations::bootstrap::create_organization_with_defaults;
    use app::models::{Group, GroupMember, OrgRole, OrganizationMember};

    let mut owner = create!(User::factory() { is_super_admin: true }).await?;
    let mut member = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Perm Org", Some("perm-org")).await?;
    laravel::model::update!(owner {
        active_organization_id: Some(org.id),
    })
    .await?;

    let membership = create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    laravel::model::update!(member {
        active_organization_id: Some(org.id),
    })
    .await?;

    // 1. By default, a regular member cannot create projects.
    app.get("/your-work")
        .acting_as(&member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("canCreateProject", false);
    app.get("/projects/create").acting_as(&member).await.assert_forbidden();

    // 2. Owner grants direct project creation permission to member without promoting to org admin.
    app.patch(format!("/organizations/members/{}", membership.id))
        .acting_as(&owner)
        .json(json!({ "can_create_projects": true }))
        .await
        .assert_redirect();

    app.get("/your-work")
        .acting_as(&member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("canCreateProject", true);
    app.get("/projects/create").acting_as(&member).await.assert_ok();

    // Member still cannot manage org global permissions.
    app.patch("/organizations/global-permissions")
        .acting_as(&member)
        .json(json!({ "create_project_mode": "all_members", "create_project_group_ids": [] }))
        .await
        .assert_forbidden();

    // 3. Revoke direct grant and grant via a User Group.
    app.patch(format!("/organizations/members/{}", membership.id))
        .acting_as(&owner)
        .json(json!({ "can_create_projects": false }))
        .await
        .assert_redirect();
    app.get("/projects/create").acting_as(&member).await.assert_forbidden();

    let pm_group = create!(Group {
        organization_id: org.id,
        name: "Project Leads",
        slug: "project-leads",
        is_system: false,
    })
    .await?;
    create!(GroupMember {
        group_id: pm_group.id,
        user_id: member.id,
        created_at: laravel::now(),
    })
    .await?;

    app.patch("/organizations/global-permissions")
        .acting_as(&owner)
        .json(json!({
            "create_project_mode": "selected",
            "create_project_group_ids": [pm_group.id],
        }))
        .await
        .assert_redirect();
    app.get("/projects/create").acting_as(&member).await.assert_ok();

    // 4. Owner can promote member to admin, and owner cannot be demoted.
    app.patch(format!("/organizations/members/{}", membership.id))
        .acting_as(&owner)
        .json(json!({ "role": "admin" }))
        .await
        .assert_redirect();
    let updated_membership = OrganizationMember::find_or_fail(membership.id).await?;
    assert_eq!(updated_membership.role, OrgRole::Admin);

    let owner_membership = OrganizationMember::first_where(
        OrganizationMember::organization_id.eq(org.id) & OrganizationMember::user_id.eq(owner.id),
    )
    .await?
    .expect("owner membership");
    app.patch(format!("/organizations/members/{}", owner_membership.id))
        .acting_as(&member)
        .json(json!({ "role": "member" }))
        .await
        .assert_forbidden();

    Ok(())
}
