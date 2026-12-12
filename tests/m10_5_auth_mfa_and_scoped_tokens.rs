use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    DefaultAssignee, IssueType, OrgRole, Organization, OrganizationMember, PersonalApiToken, ProjectTemplate, User,
};
use app::services::two_factor;
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn totp_enroll_confirm_login_recovery_and_disable(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() {
        email: "mfa.user@example.com",
        password: "Password123!",
    })
    .await?;
    create_organization_with_defaults(&user, "MFA Org", Some("mfa-org")).await?;

    // 1. Setup TOTP
    let setup_res = app
        .post("/profile/two-factor/setup")
        .acting_as(&user)
        .json(json!({}))
        .await;
    setup_res.assert_ok();
    let setup_json = setup_res.json();
    let secret = setup_json["secret"].as_str().expect("base32 secret").to_owned();
    let uri = setup_json["otpauth_uri"].as_str().expect("otpauth URI").to_owned();
    assert!(uri.starts_with("otpauth://totp/"));
    assert!(uri.contains(&secret));

    // Secret must be encrypted at rest and not yet confirmed
    let pending_user = User::find_or_fail(user.id).await?;
    let stored_secret = pending_user.two_factor_secret.as_deref().expect("encrypted secret");
    assert!(stored_secret.starts_with("v1:"));
    assert_ne!(stored_secret, secret);
    assert!(pending_user.two_factor_confirmed_at.is_none());
    assert!(!pending_user.has_two_factor_enabled());

    // 2. Invalid TOTP code fails confirmation
    app.post("/profile/two-factor/confirm")
        .acting_as(&pending_user)
        .json(json!({ "code": "000000" }))
        .await
        .assert_unprocessable();

    // 3. Valid TOTP code confirms enrollment and returns 8 recovery codes
    let valid_code = two_factor::totp_code_at(&secret, two_factor::current_unix_secs()).unwrap();
    let confirm_res = app
        .post("/profile/two-factor/confirm")
        .acting_as(&pending_user)
        .json(json!({ "code": valid_code }))
        .await;
    confirm_res.assert_ok();
    let confirm_json = confirm_res.json();
    assert_eq!(confirm_json["enabled"], true);
    let recovery_codes: Vec<String> = confirm_json["recovery_codes"]
        .as_array()
        .expect("recovery codes array")
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(recovery_codes.len(), two_factor::RECOVERY_CODE_COUNT);

    let confirmed_user = User::find_or_fail(user.id).await?;
    assert!(confirmed_user.has_two_factor_enabled());
    let stored_hashes = confirmed_user
        .two_factor_recovery_codes
        .as_ref()
        .expect("hashed recovery codes");
    assert_eq!(stored_hashes.0.len(), two_factor::RECOVERY_CODE_COUNT);
    assert!(!stored_hashes.0.contains(&recovery_codes[0]));

    // 4. Password login stops at 2FA challenge and stays guest until verified
    let login_res = app
        .post("/login")
        .form([("email", "mfa.user@example.com"), ("password", "Password123!")])
        .await;
    login_res.assert_redirect_to("/two-factor-challenge").assert_guest();

    app.get("/two-factor-challenge")
        .with_cookies_from(&login_res)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/TwoFactorChallenge");

    // Wrong code fails challenge
    app.post("/two-factor-challenge")
        .with_cookies_from(&login_res)
        .json(json!({ "code": "000000" }))
        .await
        .assert_unprocessable()
        .assert_guest();

    // Valid TOTP code completes login
    let totp_code = two_factor::totp_code_at(&secret, two_factor::current_unix_secs()).unwrap();
    let verified_res = app
        .post("/two-factor-challenge")
        .with_cookies_from(&login_res)
        .form([("code", totp_code.as_str())])
        .await;
    verified_res
        .assert_redirect_to("/your-work")
        .assert_authenticated_as(&user);

    // 5. Recovery code login succeeds once and cannot be reused
    let login_res2 = app
        .post("/login")
        .form([("email", "mfa.user@example.com"), ("password", "Password123!")])
        .await;
    login_res2.assert_redirect_to("/two-factor-challenge");

    let first_recovery = recovery_codes[0].clone();
    app.post("/two-factor-challenge")
        .with_cookies_from(&login_res2)
        .form([("recovery_code", first_recovery.as_str())])
        .await
        .assert_redirect_to("/your-work")
        .assert_authenticated_as(&user);

    let after_recovery = User::find_or_fail(user.id).await?;
    assert_eq!(
        after_recovery.two_factor_recovery_codes.as_ref().unwrap().0.len(),
        two_factor::RECOVERY_CODE_COUNT - 1
    );

    // Reusing consumed recovery code fails
    let login_res3 = app
        .post("/login")
        .form([("email", "mfa.user@example.com"), ("password", "Password123!")])
        .await;
    login_res3.assert_redirect_to("/two-factor-challenge");
    app.post("/two-factor-challenge")
        .with_cookies_from(&login_res3)
        .json(json!({ "recovery_code": first_recovery }))
        .await
        .assert_unprocessable()
        .assert_guest();

    // 6. Regenerate recovery codes
    let regen_res = app
        .post("/profile/two-factor/recovery-codes")
        .acting_as(&after_recovery)
        .json(json!({ "password": "Password123!" }))
        .await;
    regen_res.assert_ok();
    assert_eq!(
        regen_res.json()["recovery_codes_remaining"],
        two_factor::RECOVERY_CODE_COUNT
    );

    // 7. Disable 2FA requires valid password
    app.delete("/profile/two-factor")
        .acting_as(&after_recovery)
        .json(json!({ "password": "wrong-password" }))
        .await
        .assert_unprocessable();

    app.delete("/profile/two-factor")
        .acting_as(&after_recovery)
        .json(json!({ "password": "Password123!" }))
        .await
        .assert_ok()
        .assert_json_path("enabled", false);

    let disabled_user = User::find_or_fail(user.id).await?;
    assert!(!disabled_user.has_two_factor_enabled());

    // Subsequent login skips 2FA challenge
    app.post("/login")
        .form([("email", "mfa.user@example.com"), ("password", "Password123!")])
        .await
        .assert_redirect_to("/your-work")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn organization_require_two_factor_enforces_setup_until_confirmed(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory() {
        email: "org.admin@example.com",
        password: "Password123!",
    })
    .await?;
    let member = create!(User::factory() {
        email: "org.member@example.com",
        password: "Password123!",
    })
    .await?;

    let org = create_organization_with_defaults(&admin, "Secure Corp", Some("secure-corp")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
    })
    .await?;

    // Admin enables org-level 2FA requirement
    app.patch("/organizations/settings")
        .acting_as(&admin)
        .json(json!({ "require_two_factor": true }))
        .await
        .assert_redirect();

    let updated_org = Organization::find_or_fail(org.id).await?;
    assert!(updated_org.require_two_factor);

    // Member without 2FA is redirected to /profile upon login and when accessing workspace pages
    let login_res = app
        .post("/login")
        .form([("email", "org.member@example.com"), ("password", "Password123!")])
        .await;
    login_res.assert_redirect_to("/profile");

    app.get("/your-work")
        .with_cookies_from(&login_res)
        .await
        .assert_redirect_to("/profile");

    app.get("/projects")
        .with_cookies_from(&login_res)
        .header("accept", "application/json")
        .await
        .assert_forbidden()
        .assert_json_path("requires_two_factor_setup", true);

    // Member can open /profile and enroll 2FA
    app.get("/profile")
        .with_cookies_from(&login_res)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Profile/Settings")
        .equals("twoFactor.required_by_org", true);

    let setup_res = app
        .post("/profile/two-factor/setup")
        .with_cookies_from(&login_res)
        .json(json!({}))
        .await;
    setup_res.assert_ok();
    let secret = setup_res.json()["secret"].as_str().unwrap().to_owned();
    let code = two_factor::totp_code_at(&secret, two_factor::current_unix_secs()).unwrap();

    app.post("/profile/two-factor/confirm")
        .with_cookies_from(&login_res)
        .json(json!({ "code": code }))
        .await
        .assert_ok();

    // Once 2FA is enabled, member can access workspace pages normally
    app.get("/your-work")
        .with_cookies_from(&login_res)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn active_sessions_list_revoke_single_and_revoke_all_others(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() {
        email: "sessions.multi@example.com",
        password: "Password123!",
    })
    .await?;
    create_organization_with_defaults(&user, "Sessions Org", Some("sessions-org")).await?;

    // Sign in from three distinct devices
    let device_a = app
        .post("/login")
        .header("user-agent", "Compasify-Device-A")
        .form([("email", "sessions.multi@example.com"), ("password", "Password123!")])
        .await;
    device_a.assert_redirect_to("/your-work");

    let device_b = app
        .post("/login")
        .header("user-agent", "Compasify-Device-B")
        .form([("email", "sessions.multi@example.com"), ("password", "Password123!")])
        .await;
    device_b.assert_redirect_to("/your-work");

    let device_c = app
        .post("/login")
        .header("user-agent", "Compasify-Device-C")
        .form([("email", "sessions.multi@example.com"), ("password", "Password123!")])
        .await;
    device_c.assert_redirect_to("/your-work");

    // List active sessions from Device A
    let list_res = app
        .get("/profile/sessions")
        .with_cookies_from(&device_a)
        .header("accept", "application/json")
        .await;
    list_res.assert_ok();
    let sessions = list_res.json()["sessions"].as_array().unwrap().clone();
    assert_eq!(sessions.len(), 3);
    assert_eq!(
        sessions.iter().filter(|s| s["is_current"] == true).count(),
        1,
        "exactly one session should be marked current"
    );

    let device_b_id = sessions
        .iter()
        .find(|s| s["user_agent"] == "Compasify-Device-B")
        .and_then(|s| s["id"].as_str())
        .expect("device B session tracked")
        .to_owned();

    // Revoke single session (Device B) from Device A
    app.delete(format!("/profile/sessions/{device_b_id}"))
        .with_cookies_from(&device_a)
        .header("accept", "application/json")
        .await
        .assert_no_content();

    // Device B is now rejected; Device A & Device C remain active
    app.get("/your-work")
        .with_cookies_from(&device_b)
        .await
        .assert_redirect_to("/login");
    app.get("/your-work")
        .with_cookies_from(&device_a)
        .await
        .assert_ok();
    app.get("/your-work")
        .with_cookies_from(&device_c)
        .await
        .assert_ok();

    // Revoke all other sessions from Device A (terminates Device C, keeps Device A)
    let revoke_others_res = app
        .post("/profile/sessions/revoke-others")
        .with_cookies_from(&device_a)
        .json(json!({}))
        .await;
    revoke_others_res.assert_ok();
    assert_eq!(revoke_others_res.json()["revoked_count"], 1);

    app.get("/your-work")
        .with_cookies_from(&device_c)
        .await
        .assert_redirect_to("/login");
    app.get("/your-work")
        .with_cookies_from(&device_a)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn project_scoped_and_capability_scoped_api_tokens_enforce_boundaries(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let outsider = User::factory().create().await?;

    let org = create_organization_with_defaults(&owner, "Scoped API Org", Some("scoped-api-org")).await?;
    let outsider_org = create_organization_with_defaults(&outsider, "Other Org", Some("other-org")).await?;

    let project_a = create_project(CreateProjectParams {
        organization: &org,
        creator: &owner,
        key: "ALFA",
        name: "Alpha Project",
        description: None,
        template: ProjectTemplate::Scrum,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;

    let project_b = create_project(CreateProjectParams {
        organization: &org,
        creator: &owner,
        key: "BETA",
        name: "Beta Project",
        description: None,
        template: ProjectTemplate::Kanban,
        lead_id: Some(owner.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;

    let foreign_project = create_project(CreateProjectParams {
        organization: &outsider_org,
        creator: &outsider,
        key: "EXT",
        name: "Foreign Project",
        description: None,
        template: ProjectTemplate::Kanban,
        lead_id: Some(outsider.id),
        default_assignee: DefaultAssignee::Unassigned,
        avatar_color: None,
        permission_scheme_id: None,
        category_id: None,
        notification_scheme_id: None,
    })
    .await?;

    let issue_type_a = IssueType::for_project(&project_a, &[]).await?.into_iter().next().unwrap();
    let issue_type_b = IssueType::for_project(&project_b, &[]).await?.into_iter().next().unwrap();

    let issue_a = create_issue(CreateIssueParams {
        project: project_a.clone(),
        reporter: owner.clone(),
        issue_type_id: issue_type_a.id,
        status_id: None,
        priority_id: None,
        summary: "Alpha task".to_owned(),
        description_json: None,
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec![],
        component_ids: vec![],
        fix_version_ids: vec![],
        affects_version_ids: vec![],
        automation_depth: 0,
    })
    .await?;

    let issue_b = create_issue(CreateIssueParams {
        project: project_b.clone(),
        reporter: owner.clone(),
        issue_type_id: issue_type_b.id,
        status_id: None,
        priority_id: None,
        summary: "Beta task".to_owned(),
        description_json: None,
        assignee_id: None,
        team_id: None,
        parent_id: None,
        epic_id: None,
        story_points: None,
        original_estimate_minutes: None,
        start_date: None,
        due_date: None,
        labels: vec![],
        component_ids: vec![],
        fix_version_ids: vec![],
        affects_version_ids: vec![],
        automation_depth: 0,
    })
    .await?;

    // Cannot create a token scoped to an inaccessible foreign project
    app.post("/profile/api-tokens")
        .acting_as(&owner)
        .json(json!({
            "name": "Bad Scope Token",
            "project_ids": [foreign_project.id],
            "scopes": ["read:issues"],
        }))
        .await
        .assert_unprocessable();

    // 1. Create a token strictly scoped to Project A with read:projects, read:issues, write:issues
    let scoped_res = app
        .post("/profile/api-tokens")
        .acting_as(&owner)
        .json(json!({
            "name": "Alpha CI Token",
            "project_ids": [project_a.id],
            "scopes": ["read:projects", "read:issues", "write:issues"],
        }))
        .await;
    scoped_res.assert_created();
    let scoped_token = scoped_res.json()["plaintext_token"].as_str().unwrap().to_owned();

    // Allowed: Project A read, Issue A read, Issue A creation
    let list_projects_res = app.get("/api/v1/projects").token(&scoped_token).await;
    list_projects_res.assert_ok();
    let listed_projects = list_projects_res.json();
    let project_keys: Vec<&str> = listed_projects
        .as_array()
        .expect("projects array")
        .iter()
        .filter_map(|p| p["key"].as_str())
        .collect();
    assert_eq!(project_keys, vec!["ALFA"]);

    let search_res = app.get("/api/v1/issues/search").token(&scoped_token).await;
    search_res.assert_ok();
    let search_json = search_res.json();
    let search_keys: Vec<&str> = search_json["data"]
        .as_array()
        .expect("issues data array")
        .iter()
        .filter_map(|i| i["key"].as_str())
        .collect();
    assert!(search_keys.contains(&issue_a.key.as_str()));
    assert!(!search_keys.contains(&issue_b.key.as_str()));

    app.get(format!("/api/v1/projects/{}", project_a.id))
        .token(&scoped_token)
        .await
        .assert_ok()
        .assert_json_path("key", "ALFA");

    app.get(format!("/api/v1/issues/{}", issue_a.key))
        .token(&scoped_token)
        .await
        .assert_ok()
        .assert_json_path("key", issue_a.key.as_str());

    app.post("/api/v1/issues")
        .token(&scoped_token)
        .json(json!({
            "project_id": project_a.id,
            "summary": "Created via scoped token",
        }))
        .await
        .assert_created();

    // Rejected (403): Project B read, Issue B read, Issue B creation
    app.get(format!("/api/v1/projects/{}", project_b.id))
        .token(&scoped_token)
        .await
        .assert_forbidden();

    app.get(format!("/api/v1/issues/{}", issue_b.key))
        .token(&scoped_token)
        .await
        .assert_forbidden();

    app.post("/api/v1/issues")
        .token(&scoped_token)
        .json(json!({
            "project_id": project_b.id,
            "summary": "Should be blocked",
        }))
        .await
        .assert_forbidden();

    // Rejected (403): missing write:projects capability & creating new project with project-scoped token
    app.patch(format!("/api/v1/projects/{}", project_a.id))
        .token(&scoped_token)
        .json(json!({ "name": "Renamed" }))
        .await
        .assert_forbidden();

    app.post("/api/v1/projects")
        .token(&scoped_token)
        .json(json!({ "key": "NEWP", "name": "New Project" }))
        .await
        .assert_forbidden();

    // 2. Fine-grained read-only token (all projects, only read:issues)
    let ro_res = app
        .post("/profile/api-tokens")
        .acting_as(&owner)
        .json(json!({
            "name": "Issues Read-Only",
            "scopes": ["read:issues"],
        }))
        .await;
    ro_res.assert_created();
    let ro_token = ro_res.json()["plaintext_token"].as_str().unwrap().to_owned();

    app.get(format!("/api/v1/issues/{}", issue_a.key))
        .token(&ro_token)
        .await
        .assert_ok();
    app.get(format!("/api/v1/issues/{}", issue_b.key))
        .token(&ro_token)
        .await
        .assert_ok();

    // Blocked by missing write:issues and read:projects scopes
    app.post("/api/v1/issues")
        .token(&ro_token)
        .json(json!({
            "project_id": project_a.id,
            "summary": "Blocked write",
        }))
        .await
        .assert_forbidden();

    app.get(format!("/api/v1/projects/{}", project_a.id))
        .token(&ro_token)
        .await
        .assert_forbidden();

    // 3. Default unscoped token (project_ids = null) retains access to all projects
    let default_res = app
        .post("/profile/api-tokens")
        .acting_as(&owner)
        .json(json!({ "name": "Full Access" }))
        .await;
    default_res.assert_created();
    let default_token = default_res.json()["plaintext_token"].as_str().unwrap().to_owned();

    let saved = PersonalApiToken::first_where(PersonalApiToken::name.eq("Full Access"))
        .await?
        .expect("saved token");
    assert!(saved.project_ids.is_none());

    app.get(format!("/api/v1/projects/{}", project_b.id))
        .token(&default_token)
        .await
        .assert_ok();

    Ok(())
}
