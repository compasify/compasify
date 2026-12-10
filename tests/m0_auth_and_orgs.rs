use app::models::{Group, Organization, OrganizationInvitation, OrganizationMember, PersonalApiToken, Team, User};
use app::seeders;
use laravel::auth::social::{self, Provider};
use laravel::auth::{ResetPasswordEmail, VerificationEmail};
use laravel::db::{self, col};
use laravel::http::client::Attachment;
use laravel::mail;
use laravel::model::create;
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
async fn user_registration_bootstraps_org_and_sends_verification(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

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
    assert!(user.active_organization_id.is_some());

    let org = Organization::find_or_fail(user.active_organization_id.unwrap()).await?;
    assert_eq!(org.name, "Alpha Studio");

    let emails = mail.queued::<VerificationEmail>();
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
async fn password_reset_flow_works(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = create!(User::factory() {
        email: "reset@example.com",
        password: "old-password1",
    })
    .await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect();

    let emails = mail.queued::<ResetPasswordEmail>();
    assert_eq!(emails.len(), 1);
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
async fn live_oauth_social_fake_signs_in_and_bootstraps_org(app: Application) -> laravel::Result<()> {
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
    assert!(user.active_organization_id.is_some());

    Ok(())
}

#[laravel::test]
async fn stub_oauth_flow_signs_in_user(app: Application) -> laravel::Result<()> {
    let redirect = app.get("/auth/github/redirect").await;
    redirect.assert_redirect();
    let location = redirect.header("location").expect("location header");
    assert!(location.starts_with("/auth/github/stub?state="));

    let state = location.split("state=").nth(1).unwrap().to_owned();

    app.get(location)
        .with_cookies_from(&redirect)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/OAuthStub");

    let submit = app
        .post("/auth/github/stub")
        .with_cookies_from(&redirect)
        .form([
            ("name", "Stub Developer"),
            ("email", "stub.dev@example.com"),
            ("provider_id", "gh-stub-42"),
            ("verified", "true"),
            ("state", state.as_str()),
        ])
        .await;
    submit.assert_redirect();
    let cb_location = submit.header("location").expect("callback location");

    let cb = app.get(cb_location).with_cookies_from(&submit).await;
    cb.assert_redirect_to("/your-work").assert_authenticated();

    Ok(())
}

#[laravel::test]
async fn org_switching_invitations_groups_teams_and_api_tokens(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let _disk = storage::fake("local")?;

    let mut owner = User::factory().create().await?;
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
