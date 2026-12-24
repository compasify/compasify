use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::mail::VerifyEmailMail;
use app::models::{
    DefaultAssignee, Group, GroupMember, OrgRole, OrganizationInvitation, OrganizationMember, PermissionScheme,
    PersonalApiToken, Project, ProjectPermission, ProjectPolicy, ProjectRole, ProjectTemplate, SystemSetting, Team,
    User,
};
use app::services::permissions::{PermissionContext, PermissionService};
use laravel::auth::Access;
use laravel::auth::social::{self, Provider};
use laravel::db::{self, col};
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use sha2::{Digest, Sha256};

fn db_sessions_app() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

fn live_oauth_app() -> Application {
    app::testing::configure().with_env("OAUTH_MODE", "live").create()
}

/// M0-GAP-01: Org switching updates active_organization_id, Inertia shared props, and blocks non-members.
#[laravel::test]
async fn org_switching_updates_active_org_and_blocks_non_members(app: Application) -> laravel::Result<()> {
    let mut user = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org_a = create_organization_with_defaults(&user, "Alpha Org", Some("alpha-switch")).await?;
    let org_b = create_organization_with_defaults(&user, "Beta Org", Some("beta-switch")).await?;
    let secret_org = create_organization_with_defaults(&outsider, "Secret Org", Some("secret-switch")).await?;

    update!(user {
        active_organization_id: Some(org_a.id),
    })
    .await?;

    app.post("/projects")
        .acting_as(&user)
        .json(json!({ "key": "ALPH", "name": "Alpha Project", "template": "scrum" }))
        .await
        .assert_redirect();

    // Switch to Org B
    app.post(format!("/organizations/switch/{}", org_b.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    user.refresh().await?;
    assert_eq!(user.active_organization_id, Some(org_b.id));

    app.get("/your-work")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("YourWork/Index")
        .equals("auth.activeOrganization.id", org_b.id)
        .equals("navProjects", json!([]));

    // Switch back to Org A -> Alpha Project reappears in shared navProjects
    app.post(format!("/organizations/switch/{}", org_a.id))
        .acting_as(&user)
        .await
        .assert_redirect();

    user.refresh().await?;
    assert_eq!(user.active_organization_id, Some(org_a.id));

    app.get("/your-work")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("auth.activeOrganization.id", org_a.id)
        .equals("navProjects.0.key", "ALPH");

    // Attempting to switch to a non-member org returns 404 (Access::deny_as_not_found)
    app.post(format!("/organizations/switch/{}", secret_org.id))
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}

/// M0-GAP-02: Reusable link invites (max_uses, use_count, expiry, revocation) and email mismatch.
#[laravel::test]
async fn reusable_link_invites_enforce_max_uses_expiry_revocation_and_email_matching(
    app: Application,
) -> laravel::Result<()> {
    let _mail = mail::fake();
    let owner = User::factory().create().await?;
    let user_1 = User::factory().create().await?;
    let user_2 = User::factory().create().await?;
    let user_3 = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Invite Org", Some("invite-org")).await?;

    // 1. Create reusable link invite with max_uses = 2
    let link_res = app
        .post("/organizations/invitations")
        .acting_as(&owner)
        .json(json!({
            "role": "member",
            "is_link_invite": true,
            "max_uses": 2,
        }))
        .await;
    link_res.assert_redirect();

    let inv = OrganizationInvitation::first_where(
        OrganizationInvitation::organization_id.eq(org.id) & OrganizationInvitation::is_link_invite.eq(true),
    )
    .await?
    .expect("link invitation stored");
    assert_eq!(inv.max_uses, Some(2));
    assert_eq!(inv.use_count, 0);

    // Read flashed invite_token from session via GET or construct known raw token for deterministic tests
    let raw_link_token = "reusable-link-token-001".to_owned();
    let link_hash = hex::encode(Sha256::digest(raw_link_token.as_bytes()));
    let mut link_inv = create!(OrganizationInvitation {
        organization_id: org.id,
        email: None,
        role: OrgRole::Member,
        token_hash: link_hash,
        is_link_invite: true,
        max_uses: Some(2),
        invited_by: owner.id,
        expires_at: laravel::now().plus(7.days()).timestamp(),
    })
    .await?;

    // User 1 & User 2 accept reusable link invite
    app.get(format!("/invitations/{raw_link_token}/accept"))
        .acting_as(&user_1)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Organizations/AcceptInvite");

    app.post(format!("/invitations/{raw_link_token}/accept"))
        .acting_as(&user_1)
        .await
        .assert_redirect_to("/your-work");

    app.post(format!("/invitations/{raw_link_token}/accept"))
        .acting_as(&user_2)
        .await
        .assert_redirect_to("/your-work");

    link_inv.refresh().await?;
    assert_eq!(link_inv.use_count, 2);

    // User 3 exceeds max_uses -> 410 Gone
    app.post(format!("/invitations/{raw_link_token}/accept"))
        .acting_as(&user_3)
        .await
        .assert_status(410);

    // 2. Expired invitation -> 410 Gone
    let expired_token = "expired-invite-token-002";
    create!(OrganizationInvitation {
        organization_id: org.id,
        email: None,
        role: OrgRole::Member,
        token_hash: hex::encode(Sha256::digest(expired_token.as_bytes())),
        is_link_invite: true,
        invited_by: owner.id,
        expires_at: laravel::now().minus(1.days()).timestamp(),
    })
    .await?;

    app.post(format!("/invitations/{expired_token}/accept"))
        .acting_as(&user_3)
        .await
        .assert_status(410);

    // 3. Revoked invitation via DELETE /organizations/invitations/{id} -> 410 Gone
    let revokable_token = "revokable-invite-token-003";
    let revokable = create!(OrganizationInvitation {
        organization_id: org.id,
        email: None,
        role: OrgRole::Member,
        token_hash: hex::encode(Sha256::digest(revokable_token.as_bytes())),
        is_link_invite: true,
        invited_by: owner.id,
        expires_at: laravel::now().plus(7.days()).timestamp(),
    })
    .await?;

    app.delete(format!("/organizations/invitations/{}", revokable.id))
        .acting_as(&owner)
        .await
        .assert_redirect();

    app.post(format!("/invitations/{revokable_token}/accept"))
        .acting_as(&user_3)
        .await
        .assert_status(410);

    // 4. Email-targeted invite rejected for a different user's email -> 403 Forbidden
    let email_token = "email-targeted-token-004";
    create!(OrganizationInvitation {
        organization_id: org.id,
        email: Some(user_3.email.clone()),
        role: OrgRole::Member,
        token_hash: hex::encode(Sha256::digest(email_token.as_bytes())),
        is_link_invite: false,
        invited_by: owner.id,
        expires_at: laravel::now().plus(7.days()).timestamp(),
    })
    .await?;

    app.post(format!("/invitations/{email_token}/accept"))
        .acting_as(&user_1)
        .await
        .assert_forbidden();

    // Accepted email invite cannot be reused -> 410 Gone
    app.post(format!("/invitations/{email_token}/accept"))
        .acting_as(&user_3)
        .await
        .assert_redirect_to("/your-work");

    app.post(format!("/invitations/{email_token}/accept"))
        .acting_as(&user_3)
        .await
        .assert_status(410);

    Ok(())
}

/// M0-GAP-03: Session revocation and logout-other-devices actually invalidate other session cookies.
#[laravel::test(app = db_sessions_app)]
async fn session_revocation_and_logout_other_devices_invalidate_other_sessions(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(User::factory() {
        email: "multidevice@example.com",
        password: "password123",
    })
    .await?;
    create_organization_with_defaults(&user, "Multi-device workspace", None).await?;

    // Device A & Device B both log in
    let device_a = app
        .post("/login")
        .form([("email", "multidevice@example.com"), ("password", "password123")])
        .await;
    device_a.assert_redirect_to("/your-work");

    let device_b = app
        .post("/login")
        .form([("email", "multidevice@example.com"), ("password", "password123")])
        .await;
    device_b.assert_redirect_to("/your-work");

    // Both devices are initially authenticated
    app.get("/your-work").with_cookies_from(&device_a).await.assert_ok();
    app.get("/your-work").with_cookies_from(&device_b).await.assert_ok();

    let session_count: u64 = db::table("sessions")
        .filter(col("user_id").eq(user.id as i64))
        .count()
        .await?;
    assert_eq!(session_count, 2);

    // Device A runs logout-other-devices with current password
    let logout_others = app
        .post("/profile/logout-other-devices")
        .with_cookies_from(&device_a)
        .json(json!({ "password": "password123" }))
        .await;
    logout_others.assert_redirect();

    // Device A stays authenticated (using updated cookies from logout_others)
    app.get("/your-work")
        .with_cookies_from(&logout_others)
        .await
        .assert_ok();

    // Device B's session is invalidated on next request (redirected to /login)
    app.get("/your-work")
        .with_cookies_from(&device_b)
        .await
        .assert_redirect_to("/login");

    // Deleting Device A's own remaining session revokes it on follow-up request
    let remaining_id: String = db::table("sessions")
        .filter(col("user_id").eq(user.id as i64))
        .value("id")
        .await?
        .expect("one session remains");

    app.delete(format!("/profile/sessions/{remaining_id}"))
        .with_cookies_from(&logout_others)
        .await
        .assert_redirect();

    app.get("/your-work")
        .with_cookies_from(&logout_others)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

/// M0-GAP-04: Suspended user denial, bad login, logout, RedirectIfAuthenticated, and invalid reset token.
#[laravel::test]
async fn suspended_users_and_auth_guards_are_enforced(app: Application) -> laravel::Result<()> {
    let mut suspended = create!(User::factory() {
        email: "suspended@example.com",
        password: "password123",
    })
    .await?;

    // Create an API token before suspension
    let tok_res = app
        .post("/profile/api-tokens")
        .acting_as(&suspended)
        .json(json!({ "name": "Pre-Suspend Token" }))
        .await
        .assert_created()
        .json();
    let plaintext = tok_res["plaintext_token"].as_str().unwrap().to_owned();

    // Suspend user
    update!(suspended {
        suspended_at: Some(laravel::now().timestamp()),
    })
    .await?;

    // Login rejected for suspended user
    app.post("/login")
        .form([("email", "suspended@example.com"), ("password", "password123")])
        .await
        .assert_invalid(&["email"]);

    // API token rejected for suspended user
    app.get("/api/v1/me").token(&plaintext).await.assert_unauthorized();

    // Active user auth guards: bad password, RedirectIfAuthenticated, POST /logout, invalid reset token
    let active = create!(User::factory() {
        email: "activeguard@example.com",
        password: "password123",
    })
    .await?;

    app.post("/login")
        .form([("email", "activeguard@example.com"), ("password", "wrong-pass")])
        .await
        .assert_invalid(&["email"]);

    let logged_in = app
        .post("/login")
        .form([("email", "activeguard@example.com"), ("password", "password123")])
        .await;
    logged_in.assert_redirect_to("/your-work");

    // RedirectIfAuthenticated bounces authenticated users away from /login and /register
    app.get("/login")
        .with_cookies_from(&logged_in)
        .await
        .assert_redirect_to("/your-work");
    app.get("/register")
        .with_cookies_from(&logged_in)
        .await
        .assert_redirect_to("/your-work");

    // POST /logout signs out
    let after_logout = app.post("/logout").with_cookies_from(&logged_in).await;
    after_logout.assert_redirect_to("/login");
    app.get("/your-work")
        .with_cookies_from(&after_logout)
        .await
        .assert_redirect_to("/login");

    // Invalid password reset token fails
    app.post("/reset-password")
        .form([
            ("token", "totally-invalid-reset-token"),
            ("email", active.email.as_str()),
            ("password", "new-password123"),
            ("password_confirmation", "new-password123"),
        ])
        .await
        .assert_invalid(&["email"]);

    Ok(())
}

/// M0-GAP-05: Email verification notice, resend queuing, and invalid/tampered link handling.
#[laravel::test]
async fn email_verification_notice_resend_and_tampered_link_work(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let mut unverified = create!(User::factory() {
        email: "unverified@example.com",
        password: "password123",
        locale: "vi",
    })
    .await?;
    update!(unverified {
        email_verified_at: None,
    })
    .await?;

    // Notice page renders Auth/VerifyEmail
    app.get("/verify-email")
        .acting_as(&unverified)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/VerifyEmail");

    // Resend queues the verification email in the language of the account
    app.post("/verify-email").acting_as(&unverified).await.assert_redirect();
    let emails = mail.queued::<VerifyEmailMail>();
    assert_eq!(emails.len(), 1);
    assert_eq!(emails[0].subject(), "Xác minh địa chỉ email");
    assert!(
        emails[0]
            .html()
            .is_some_and(|html| html.contains("hết hạn sau 60 phút"))
    );

    // Tampered verification link does not verify user and redirects back to notice
    app.get(format!("/verify-email/{}/tampered-hash-value", unverified.id))
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");

    unverified.refresh().await?;
    assert!(unverified.email_verified_at.is_none());

    Ok(())
}

/// M0-GAP-06: Profile update (name, job_title, department, timezone) and password update.
#[laravel::test]
async fn profile_update_and_password_change_work(app: Application) -> laravel::Result<()> {
    let mut user = create!(User::factory() {
        email: "profile.edit@example.com",
        password: "old-password123",
    })
    .await?;

    app.get("/profile")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Profile/Settings");

    app.patch("/profile")
        .acting_as(&user)
        .json(json!({
            "name": "Updated Display Name",
            "job_title": "Staff QA Engineer",
            "department": "Platform Quality",
            "timezone": "Asia/Ho_Chi_Minh",
        }))
        .await
        .assert_redirect();

    user.refresh().await?;
    assert_eq!(user.name, "Updated Display Name");
    assert_eq!(user.job_title.as_deref(), Some("Staff QA Engineer"));
    assert_eq!(user.department.as_deref(), Some("Platform Quality"));
    assert_eq!(user.timezone, "Asia/Ho_Chi_Minh");

    // Wrong current_password rejected
    app.put("/profile/password")
        .acting_as(&user)
        .json(json!({
            "current_password": "wrong-password",
            "password": "new-password123",
            "password_confirmation": "new-password123",
        }))
        .await
        .assert_unprocessable();

    // Valid password update allows login with new password
    app.put("/profile/password")
        .acting_as(&user)
        .json(json!({
            "current_password": "old-password123",
            "password": "new-password123",
            "password_confirmation": "new-password123",
        }))
        .await
        .assert_redirect();

    app.post("/login")
        .form([("email", "profile.edit@example.com"), ("password", "new-password123")])
        .await
        .assert_redirect_to("/your-work")
        .assert_authenticated_as(&user);

    Ok(())
}

/// M0-GAP-07: Microsoft live OAuth account linking with existing local user and CSRF/verification checks.
#[laravel::test]
async fn microsoft_oauth_and_security_checks_work(app: Application) -> laravel::Result<()> {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use laravel::http::client;

    let super_admin = create!(User::factory() { is_super_admin: true }).await?;
    let existing = create!(User::factory() {
        email: "existing.ms@example.com",
        password: "password123",
    })
    .await?;

    // Configure Microsoft OAuth via System Settings
    app.patch("/admin/system-settings/social-providers/microsoft")
        .acting_as(&super_admin)
        .json(json!({
            "enabled": true,
            "client_id": "ms-test-client",
            "client_secret": "ms-test-secret",
            "tenant": "common",
        }))
        .await
        .assert_redirect_to("/admin/system-settings");

    let extract_param = |url: &str, key: &str| -> String {
        url.split('?')
            .nth(1)
            .unwrap_or("")
            .split('&')
            .find_map(|pair| pair.strip_prefix(&format!("{key}=")))
            .expect("query param")
            .to_owned()
    };
    let make_jwt = |claims: serde_json::Value| -> String {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","typ":"JWT"}"#);
        let payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap());
        format!("{header}.{payload}.sig")
    };

    // 1. Tampered state rejected with 403
    let redirect = app.get("/auth/microsoft/redirect").await;
    redirect.assert_redirect();
    let location = redirect.header("location").expect("microsoft redirect");
    assert!(location.starts_with("https://login.microsoftonline.com/common/oauth2/v2.0/authorize?"));
    let state = extract_param(location, "state");

    app.get("/auth/microsoft/callback?code=ms-code-1&state=tampered-state")
        .with_cookies_from(&redirect)
        .await
        .assert_forbidden();

    // The failed attempt used up the pending sign-in, so even its real state is refused now
    app.get(format!("/auth/microsoft/callback?code=ms-code-1&state={state}"))
        .with_cookies_from(&redirect)
        .await
        .assert_forbidden();

    // 2. Unverified Microsoft org email (no xms_edov, non-consumer tenant) rejected -> /login + guest
    let redirect = app.get("/auth/microsoft/redirect").await;
    redirect.assert_redirect();
    let location = redirect.header("location").expect("microsoft redirect");
    let state = extract_param(location, "state");
    let nonce = extract_param(location, "nonce");
    let exp = laravel::now().timestamp().as_second() + 3600;
    let unverified_id_token = make_jwt(json!({
        "iss": "https://login.microsoftonline.com/11111111-1111-1111-1111-111111111111/v2.0",
        "aud": "ms-test-client",
        "exp": exp,
        "nonce": nonce,
        "sub": "ms-unverified-99",
        "tid": "11111111-1111-1111-1111-111111111111",
        "name": "Unverified MS",
        "preferred_username": "existing.ms@example.com",
    }));
    {
        let _http = client::fake()
            .with(
                "login.microsoftonline.com/*",
                json!({
                    "access_token": "ms-access-1",
                    "id_token": unverified_id_token,
                }),
            )
            .with("graph.microsoft.com/*", 403);

        app.get(format!("/auth/microsoft/callback?code=ms-code-1&state={state}"))
            .with_cookies_from(&redirect)
            .await
            .assert_redirect_to("/login")
            .assert_guest();
    }

    // 3. Verified Microsoft account links to existing local user
    let redirect2 = app.get("/auth/microsoft/redirect").await;
    redirect2.assert_redirect();
    let loc2 = redirect2.header("location").unwrap();
    let state2 = extract_param(loc2, "state");
    let nonce2 = extract_param(loc2, "nonce");
    let verified_id_token = make_jwt(json!({
        "iss": "https://login.microsoftonline.com/9188040d-6c67-4c5b-b112-36a304b66dad/v2.0",
        "aud": "ms-test-client",
        "exp": exp,
        "nonce": nonce2,
        "sub": "ms-linked-1",
        "tid": "9188040d-6c67-4c5b-b112-36a304b66dad",
        "name": "Existing MS",
        "email": "existing.ms@example.com",
    }));
    {
        let _http = client::fake()
            .with(
                "login.microsoftonline.com/*",
                json!({
                    "access_token": "ms-access-2",
                    "id_token": verified_id_token,
                }),
            )
            .with("graph.microsoft.com/*", 403);

        app.get(format!("/auth/microsoft/callback?code=ms-code-2&state={state2}"))
            .with_cookies_from(&redirect2)
            .await
            .assert_redirect_to("/your-work")
            .assert_authenticated_as(&existing);
    }

    Ok(())
}

#[laravel::test(app = live_oauth_app)]
async fn live_microsoft_oauth_social_fake_works(app: Application) -> laravel::Result<()> {
    User::factory().super_admin().create().await?;
    let mut settings = SystemSetting::current().await?;
    update!(settings {
        allow_public_registration: true,
    })
    .await?;
    let social = social::fake().with(
        Provider::MICROSOFT,
        social::User::fake("ms-live-777")
            .name("Ada Lovelace")
            .verified_email("ada.ms@example.com"),
    );

    app.get("/auth/microsoft/redirect").await.assert_redirect();
    social.assert_redirected(Provider::MICROSOFT);

    app.get("/auth/microsoft/callback")
        .await
        .assert_redirect_to("/your-work")
        .assert_authenticated();

    assert!(User::first_where(User::email.eq("ada.ms@example.com")).await?.is_some());
    Ok(())
}

/// M0-GAP-08: Remaining GranteeType variants, Group role assignment, OrgRole::Admin bypass, OrgRole::Member 403s, and project key uniqueness.
#[laravel::test]
async fn permission_scheme_remaining_grantees_and_org_admin_routes_enforce_403(
    app: Application,
) -> laravel::Result<()> {
    let mut owner = User::factory().create().await?;
    let org_admin = User::factory().create().await?;
    let lead_user = User::factory().create().await?;
    let member = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Grantee Org", Some("grantee-org")).await?;
    let other_org = create_organization_with_defaults(&owner, "Other Org", Some("other-grantee-org")).await?;

    create!(OrganizationMember {
        organization_id: org.id,
        user_id: org_admin.id,
        role: OrgRole::Admin,
        joined_at: laravel::now(),
    })
    .await?;
    for u in [&lead_user, &member] {
        create!(OrganizationMember {
            organization_id: org.id,
            user_id: u.id,
            role: OrgRole::Member,
            joined_at: laravel::now(),
        })
        .await?;
    }

    // OrgRole::Member gets 403 on org-admin management endpoints
    app.patch("/organizations/settings")
        .acting_as(&member)
        .json(json!({ "name": "Hijacked" }))
        .await
        .assert_forbidden();
    app.post("/organizations/invitations")
        .acting_as(&member)
        .json(json!({ "role": "member", "is_link_invite": true }))
        .await
        .assert_forbidden();
    app.post("/organizations/groups")
        .acting_as(&member)
        .json(json!({ "name": "Unauthorized Group" }))
        .await
        .assert_forbidden();
    app.post("/organizations/permission-schemes")
        .acting_as(&member)
        .json(json!({ "name": "Unauthorized Scheme", "grants": [] }))
        .await
        .assert_forbidden();
    app.post("/organizations/project-roles")
        .acting_as(&member)
        .json(json!({ "name": "Unauthorized Role" }))
        .await
        .assert_forbidden();

    // OrgRole::Admin can create custom PermissionScheme + ProjectRole via HTTP
    app.post("/organizations/project-roles")
        .acting_as(&org_admin)
        .json(json!({ "name": "Security Lead" }))
        .await
        .assert_redirect();
    let custom_role =
        ProjectRole::first_where(ProjectRole::organization_id.eq(org.id) & ProjectRole::name.eq("Security Lead"))
            .await?
            .expect("custom role created");

    let custom_group = create!(Group {
        organization_id: org.id,
        name: "Backend Guild",
        slug: "backend-guild",
        is_system: false,
    })
    .await?;
    create!(GroupMember {
        group_id: custom_group.id,
        user_id: member.id,
        created_at: laravel::now(),
    })
    .await?;

    // Create a scheme exercising AnyLoggedIn, User, Group, ProjectLead, Assignee, and ProjectRole (via SubjectType::Group)
    app.post("/organizations/permission-schemes")
        .acting_as(&org_admin)
        .json(json!({
            "name": "Matrix Scheme",
            "grants": [
                { "permission": "browse_projects", "grantee_type": "any_logged_in", "grantee_id": null },
                { "permission": "create_issues", "grantee_type": "user", "grantee_id": member.id },
                { "permission": "add_comments", "grantee_type": "group", "grantee_id": custom_group.id },
                { "permission": "administer_projects", "grantee_type": "project_lead", "grantee_id": null },
                { "permission": "work_on_issues", "grantee_type": "assignee", "grantee_id": null },
                { "permission": "link_issues", "grantee_type": "project_role", "grantee_id": custom_role.id }
            ]
        }))
        .await
        .assert_redirect();

    let scheme = PermissionScheme::first_where(
        PermissionScheme::organization_id.eq(org.id) & PermissionScheme::name.eq("Matrix Scheme"),
    )
    .await?
    .expect("scheme created");

    let project = create!(Project {
        organization_id: org.id,
        key: "MTX",
        name: "Matrix Project",
        template: ProjectTemplate::Scrum,
        lead_id: Some(lead_user.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: "#0C66E4",
        permission_scheme_id: scheme.id,
    })
    .await?;

    // Assign ProjectRole via SubjectType::Group
    app.post(format!("/projects/{}/roles", project.id))
        .acting_as(&org_admin)
        .json(json!({
            "project_role_id": custom_role.id,
            "subject_type": "group",
            "subject_id": custom_group.id,
        }))
        .await
        .assert_created();

    // OrgRole::Admin bypasses scheme restrictions
    assert_eq!(
        ProjectPolicy::delete_issues(&org_admin, &project).await?,
        Access::allow()
    );

    // AnyLoggedIn -> member & lead_user both get BrowseProjects
    assert_eq!(ProjectPolicy::browse(&member, &project).await?, Access::allow());
    assert_eq!(ProjectPolicy::browse(&lead_user, &project).await?, Access::allow());

    // User grant -> member gets CreateIssues, lead_user does not
    assert_eq!(ProjectPolicy::create_issues(&member, &project).await?, Access::allow());
    assert_ne!(
        ProjectPolicy::create_issues(&lead_user, &project).await?,
        Access::allow()
    );

    // Group grant -> member gets AddComments, lead_user does not
    assert_eq!(ProjectPolicy::add_comments(&member, &project).await?, Access::allow());
    assert_ne!(
        ProjectPolicy::add_comments(&lead_user, &project).await?,
        Access::allow()
    );

    // ProjectLead grant -> lead_user gets AdministerProjects, member does not
    assert_eq!(ProjectPolicy::administer(&lead_user, &project).await?, Access::allow());
    assert_ne!(ProjectPolicy::administer(&member, &project).await?, Access::allow());

    // SubjectType::Group -> ProjectRole grant -> member gets LinkIssues, lead_user does not
    assert_eq!(ProjectPolicy::link_issues(&member, &project).await?, Access::allow());
    assert_ne!(ProjectPolicy::link_issues(&lead_user, &project).await?, Access::allow());

    // Assignee context grant -> matches only when assignee_id == user.id
    assert_eq!(
        PermissionService::authorize_project_with_context(
            &member,
            &project,
            ProjectPermission::WorkOnIssues,
            PermissionContext {
                reporter_id: None,
                assignee_id: Some(member.id),
            },
        )
        .await?,
        Access::allow()
    );
    assert_ne!(
        PermissionService::authorize_project_with_context(
            &member,
            &project,
            ProjectPermission::WorkOnIssues,
            PermissionContext {
                reporter_id: None,
                assignee_id: Some(lead_user.id),
            },
        )
        .await?,
        Access::allow()
    );

    // Project key uniqueness: duplicate within same org fails, same key in different org succeeds
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "MTX", "name": "Dup Key", "template": "scrum" }))
        .await
        .assert_invalid(&["key"]);

    app.post(format!("/organizations/switch/{}", other_org.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    owner.refresh().await?;
    app.post("/projects")
        .acting_as(&owner)
        .json(json!({ "key": "MTX", "name": "Cross Org Same Key", "template": "kanban" }))
        .await
        .assert_redirect();

    // Cannot delete scheme currently used by a project -> 422
    app.post(format!("/organizations/switch/{}", org.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    owner.refresh().await?;
    app.delete(format!("/organizations/permission-schemes/{}", scheme.id))
        .acting_as(&owner)
        .await
        .assert_status(422);

    Ok(())
}

/// M0-GAP-09: Quick Search cross-org isolation, expired API tokens, and token ownership.
#[laravel::test]
async fn quick_search_and_api_tokens_enforce_isolation_and_expiry(app: Application) -> laravel::Result<()> {
    let mut user_a = User::factory().create().await?;
    let mut user_b = User::factory().create().await?;

    let org_a = create_organization_with_defaults(&user_a, "Search Org A", Some("search-a")).await?;
    let org_b = create_organization_with_defaults(&user_b, "Search Org B", Some("search-b")).await?;

    update!(user_a {
        active_organization_id: Some(org_a.id),
    })
    .await?;
    update!(user_b {
        active_organization_id: Some(org_b.id),
    })
    .await?;

    create!(Team {
        organization_id: org_a.id,
        name: "Secret Alpha Team",
        handle: "team-secret-alpha",
        avatar_color: "#0C66E4",
    })
    .await?;

    // User B searching "Secret Alpha" must receive zero teams from Org A
    let res = app
        .get("/search/quick?q=Secret")
        .acting_as(&user_b)
        .await
        .assert_ok()
        .json();
    assert_eq!(res["teams"].as_array().unwrap().len(), 0);
    assert_eq!(res["projects"].as_array().unwrap().len(), 0);

    // Expired API token is rejected (401)
    let expired_plaintext = "jc_expired_token_1234567890abcdef";
    create!(PersonalApiToken {
        user_id: user_a.id,
        name: "Expired Token",
        token_prefix: "jc_expired_t",
        token_hash: hex::encode(Sha256::digest(expired_plaintext.as_bytes())),
        scopes: laravel::db::Json(vec!["read".to_owned()]),
        expires_at: Some(laravel::now().minus(1.hours()).timestamp()),
    })
    .await?;

    app.get("/api/v1/me")
        .token(expired_plaintext)
        .await
        .assert_unauthorized();

    // User B cannot delete User A's API token (404)
    let token_a = PersonalApiToken::first_where(PersonalApiToken::user_id.eq(user_a.id))
        .await?
        .unwrap();
    app.delete(format!("/profile/api-tokens/{}", token_a.id))
        .acting_as(&user_b)
        .json(json!({}))
        .await
        .assert_not_found();

    Ok(())
}
