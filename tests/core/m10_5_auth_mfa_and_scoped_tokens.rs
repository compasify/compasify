use app::actions::issues::create::{CreateIssueParams, create_issue};
use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::actions::projects::create::{CreateProjectParams, create_project};
use app::models::{
    DefaultAssignee, GranteeType, Issue, IssueType, OrgRole, Organization, OrganizationMember, PermissionScheme,
    PermissionSchemeGrant, PersonalApiToken, Project, ProjectPermission, ProjectTemplate, Status, User,
};
use laravel::auth::{TwoFactorAuthenticatable, TwoFactorCredentials};
use laravel::db::{self, col};
use laravel::model::{create, update};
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

    // The account changes only once a code confirms the setup
    assert!(!User::find_or_fail(user.id).await?.has_two_factor());

    // 2. Invalid TOTP code fails confirmation
    app.post("/profile/two-factor/confirm")
        .acting_as(&user)
        .with_cookies_from(&setup_res)
        .json(json!({ "code": "000000" }))
        .await
        .assert_unprocessable();

    // 3. Valid TOTP code confirms enrollment and returns 8 recovery codes
    let confirm_code = setup_res.two_factor_code();
    let confirm_res = app
        .post("/profile/two-factor/confirm")
        .acting_as(&user)
        .with_cookies_from(&setup_res)
        .json(json!({ "code": confirm_code }))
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
    assert_eq!(recovery_codes.len(), 8);

    // The secret and recovery codes are encrypted at rest
    assert!(User::find_or_fail(user.id).await?.has_two_factor());
    let stored: String = db::table("users")
        .filter(col("id").eq(user.id as i64))
        .value("two_factor")
        .await?
        .unwrap();
    assert!(!stored.contains(&secret));
    assert!(!stored.contains(&recovery_codes[0]));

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

    // Wrong code fails challenge, and so does the code that already confirmed the setup
    for code in ["000000", confirm_code.as_str()] {
        app.post("/two-factor-challenge")
            .with_cookies_from(&login_res)
            .json(json!({ "code": code }))
            .await
            .assert_unprocessable()
            .assert_guest();
    }

    // 5. Recovery code login succeeds once and cannot be reused
    let first_recovery = recovery_codes[0].clone();
    app.post("/two-factor-challenge")
        .with_cookies_from(&login_res)
        .form([("code", first_recovery.as_str())])
        .await
        .assert_redirect_to("/your-work")
        .assert_authenticated_as(&user);

    let after_recovery = User::find_or_fail(user.id).await?;
    assert_eq!(after_recovery.two_factor.as_ref().unwrap().recovery_codes().len(), 7);

    // Reusing consumed recovery code fails
    let login_res3 = app
        .post("/login")
        .form([("email", "mfa.user@example.com"), ("password", "Password123!")])
        .await;
    login_res3.assert_redirect_to("/two-factor-challenge");
    app.post("/two-factor-challenge")
        .with_cookies_from(&login_res3)
        .json(json!({ "code": first_recovery }))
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
    assert_eq!(regen_res.json()["recovery_codes_remaining"], 8);
    let after_recovery = User::find_or_fail(user.id).await?;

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
    assert!(!disabled_user.has_two_factor());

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
    let confirm_res = app
        .post("/profile/two-factor/confirm")
        .with_cookies_from(&setup_res)
        .json(json!({ "code": setup_res.two_factor_code() }))
        .await;
    confirm_res.assert_ok();

    // Once 2FA is enabled, member can access workspace pages normally
    app.get("/your-work").with_cookies_from(&confirm_res).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn an_account_without_a_password_manages_two_factor_with_codes(app: Application) -> laravel::Result<()> {
    let credentials = TwoFactorCredentials::generate()?;
    let user = create!(User::factory() { password: None, two_factor: &credentials }).await?;
    create_organization_with_defaults(&user, "SSO Org", Some("sso-org")).await?;
    let codes = credentials.recovery_codes();

    app.post("/profile/two-factor/recovery-codes")
        .acting_as(&user)
        .json(json!({}))
        .await
        .assert_unprocessable();

    let regenerated = app
        .post("/profile/two-factor/recovery-codes")
        .acting_as(&user)
        .json(json!({ "code": codes[0] }))
        .await;
    regenerated.assert_ok().assert_json_path("recovery_codes_remaining", 8);
    let new_codes = regenerated.json()["recovery_codes"].clone();

    let user = User::find_or_fail(user.id).await?;
    for (code, accepted) in [(json!(codes[1]), false), (new_codes[0].clone(), true)] {
        let response = app
            .delete("/profile/two-factor")
            .acting_as(&user)
            .json(json!({ "code": code }))
            .await;
        assert_eq!(response.status().is_success(), accepted);
    }
    assert!(!User::find_or_fail(user.id).await?.has_two_factor());

    Ok(())
}

#[laravel::test]
async fn enabling_two_factor_ends_other_sessions(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { email: "two.devices@example.com", password: "Password123!" }).await?;
    create_organization_with_defaults(&user, "Devices Org", Some("devices-org")).await?;
    let sign_in = || {
        app.post("/login")
            .form([("email", "two.devices@example.com"), ("password", "Password123!")])
    };
    let laptop = sign_in().await;
    let phone = sign_in().await;

    let setup = app
        .post("/profile/two-factor/setup")
        .with_cookies_from(&laptop)
        .json(json!({}))
        .await;
    let confirmed = app
        .post("/profile/two-factor/confirm")
        .with_cookies_from(&setup)
        .json(json!({ "code": setup.two_factor_code() }))
        .await;
    confirmed.assert_ok();

    app.get("/your-work")
        .with_cookies_from(&phone)
        .await
        .assert_redirect_to("/login");
    let sessions = app
        .get("/profile/sessions")
        .with_cookies_from(&confirmed)
        .header("accept", "application/json")
        .await
        .assert_ok()
        .json();
    assert_eq!(sessions["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(sessions["sessions"][0]["is_current"], true);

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
    app.get("/your-work").with_cookies_from(&device_a).await.assert_ok();
    app.get("/your-work").with_cookies_from(&device_c).await.assert_ok();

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
    app.get("/your-work").with_cookies_from(&device_a).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn api_issue_hierarchy_writes_require_scope_for_the_epic_project(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Epic project scopes", None).await?;
    for key in ["WORK", "EPIC"] {
        app.post("/projects")
            .acting_as(&owner)
            .json(json!({"key": key, "name": format!("{key} Project"), "template": "scrum"}))
            .await
            .assert_redirect();
    }
    let work = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("WORK"))
        .await?
        .unwrap();
    let epics = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("EPIC"))
        .await?
        .unwrap();
    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let in_progress = Status::first_where(Status::organization_id.eq(org.id) & Status::slug.eq("in-progress"))
        .await?
        .unwrap();
    let epic = app
        .post(format!("/projects/{}/issues", epics.id))
        .acting_as(&owner)
        .json(json!({"issue_type_id": epic_type.id, "summary": "Cross-project Epic"}))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap();

    let issue = app
        .post(format!("/projects/{}/issues", work.id))
        .acting_as(&owner)
        .json(json!({"issue_type_id": task.id, "summary": "Task to update"}))
        .await
        .assert_created()
        .json();
    let issue = Issue::find_or_fail(issue["id"].as_u64().unwrap()).await?;
    let issue_url = format!("/api/v1/issues/{}", issue.key);
    let transition_url = format!("{issue_url}/transitions");
    let create_payload = json!({
        "project_id": work.id, "issue_type_id": task.id, "summary": "Task under Epic", "parent_id": epic,
    });
    let transition_payload = json!({"to_status_id": in_progress.id, "fields": {"parent_id": epic.to_string()}});

    let restricted = app
        .post("/profile/api-tokens")
        .acting_as(&owner)
        .json(json!({"name": "Work only", "project_ids": [work.id], "scopes": ["write:issues"]}))
        .await
        .assert_created()
        .json();
    let restricted = restricted["plaintext_token"].as_str().unwrap();
    app.post("/api/v1/issues")
        .token(restricted)
        .json(create_payload.clone())
        .await
        .assert_not_found();
    app.patch(&issue_url)
        .token(restricted)
        .json(json!({"epic_id": epic}))
        .await
        .assert_not_found();
    app.post(&transition_url)
        .token(restricted)
        .json(transition_payload.clone())
        .await
        .assert_not_found();
    app.assert_database_missing("issues", json!({"project_id": work.id, "summary": "Task under Epic"}))
        .await;
    let unchanged = Issue::find_or_fail(issue.id).await?;
    assert_eq!(
        (unchanged.parent_id, unchanged.epic_id, unchanged.status_id),
        (None, None, issue.status_id)
    );

    let allowed = app
        .post("/profile/api-tokens")
        .acting_as(&owner)
        .json(json!({
            "name": "Work and Epics", "project_ids": [work.id, epics.id], "scopes": ["read:issues", "write:issues"],
        }))
        .await
        .assert_created()
        .json();
    let allowed = allowed["plaintext_token"].as_str().unwrap();
    let linked = app
        .post("/api/v1/issues")
        .token(allowed)
        .json(create_payload)
        .await
        .assert_created()
        .assert_json_path("epic_id", epic)
        .json();
    let subtasks_url = format!("/api/v1/issues/{}/subtasks", linked["key"].as_str().unwrap());
    let subtask_payload = json!({"summary": "Subtask inheriting the Epic"});
    app.post(&subtasks_url)
        .token(restricted)
        .json(subtask_payload.clone())
        .await
        .assert_not_found();
    app.post(&subtasks_url)
        .token(allowed)
        .json(subtask_payload)
        .await
        .assert_created()
        .assert_json_path("epic_id", epic);
    app.patch(&issue_url)
        .token(allowed)
        .json(json!({"epic_id": epic}))
        .await
        .assert_ok()
        .assert_json_path("epic_id", epic);
    app.post(&transition_url)
        .token(allowed)
        .json(transition_payload)
        .await
        .assert_ok()
        .assert_json_path("epic_id", epic)
        .assert_json_path("status_id", in_progress.id);

    let local_child = app
        .post(format!("/projects/{}/issues", epics.id))
        .acting_as(&owner)
        .json(json!({"issue_type_id": task.id, "summary": "Task in the Epic project", "parent_id": epic}))
        .await
        .assert_created()
        .json();
    let epic_reader = app
        .post("/profile/api-tokens")
        .acting_as(&owner)
        .json(json!({"name": "Epics only", "project_ids": [epics.id], "scopes": ["read:issues"]}))
        .await
        .assert_created()
        .json();
    let epic_reader = epic_reader["plaintext_token"].as_str().unwrap();
    let epic_children_url = format!("/api/v1/issues/{epic}/subtasks");
    let restricted_children = app.get(&epic_children_url).token(epic_reader).await.assert_ok().json();
    let restricted_ids: Vec<_> = restricted_children
        .as_array()
        .unwrap()
        .iter()
        .map(|child| &child["id"])
        .collect();
    assert_eq!(restricted_ids, vec![&local_child["id"]]);
    let all_children = app.get(&epic_children_url).token(allowed).await.assert_ok().json();
    let all_ids: Vec<_> = all_children
        .as_array()
        .unwrap()
        .iter()
        .map(|child| &child["id"])
        .collect();
    assert_eq!(all_ids, vec![&json!(issue.id), &linked["id"], &local_child["id"]]);

    Ok(())
}

#[laravel::test]
async fn api_epic_children_require_issue_specific_browse_permission(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let reader = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Epic child permissions", None).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: reader.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;
    let open_scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Open browsing",
    })
    .await?;
    create!(PermissionSchemeGrant {
        permission_scheme_id: open_scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::AnyLoggedIn,
    })
    .await?;
    for key in ["EPIC", "WORK"] {
        app.post("/projects")
            .acting_as(&owner)
            .json(json!({
                "key": key, "name": format!("{key} Project"), "template": "scrum",
                "permission_scheme_id": open_scheme.id,
            }))
            .await
            .assert_redirect();
    }
    let epics = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("EPIC"))
        .await?
        .unwrap();
    let mut work = Project::first_where(Project::organization_id.eq(org.id) & Project::key.eq("WORK"))
        .await?
        .unwrap();
    let epic_type = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("epic"))
        .await?
        .unwrap();
    let task = IssueType::first_where(IssueType::organization_id.eq(org.id) & IssueType::slug.eq("task"))
        .await?
        .unwrap();
    let epic = app
        .post(format!("/projects/{}/issues", epics.id))
        .acting_as(&owner)
        .json(json!({"issue_type_id": epic_type.id, "summary": "Visible Epic"}))
        .await
        .assert_created()
        .json();
    let epic_id = epic["id"].as_u64().unwrap();
    let mut child_ids = Vec::new();
    for assignee_id in [reader.id, owner.id] {
        let child = app
            .post(format!("/projects/{}/issues", work.id))
            .acting_as(&owner)
            .json(json!({
                "issue_type_id": task.id, "summary": "Epic child", "parent_id": epic_id,
                "assignee_id": assignee_id,
            }))
            .await
            .assert_created()
            .json();
        let child = Issue::find_or_fail(child["id"].as_u64().unwrap()).await?;
        assert_eq!(child.assignee_id, Some(assignee_id));
        assert_eq!(child.parent_id, Some(epic_id));
        child_ids.push(child.id);
    }
    let token = app
        .post("/profile/api-tokens")
        .acting_as(&reader)
        .json(json!({"name": "Read Epic children", "project_ids": [epics.id, work.id], "scopes": ["read:issues"]}))
        .await
        .assert_created()
        .json();
    let token = token["plaintext_token"].as_str().unwrap();
    let children_url = format!("/api/v1/issues/{epic_id}/subtasks");
    app.get(&children_url)
        .token(token)
        .await
        .assert_ok()
        .assert_json_count(2)
        .assert_json_path("0.id", child_ids[0])
        .assert_json_path("1.id", child_ids[1]);

    let restricted_scheme = create!(PermissionScheme {
        organization_id: org.id,
        name: "Assignee browsing",
    })
    .await?;
    create!(PermissionSchemeGrant {
        permission_scheme_id: restricted_scheme.id,
        permission: ProjectPermission::BrowseProjects,
        grantee_type: GranteeType::Assignee,
    })
    .await?;
    update!(work {
        permission_scheme_id: restricted_scheme.id
    })
    .await?;

    app.get(&children_url)
        .token(token)
        .await
        .assert_ok()
        .assert_json_count(1)
        .assert_json_path("0.id", child_ids[0]);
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

    let issue_type_a = IssueType::for_project(&project_a, &[])
        .await?
        .into_iter()
        .next()
        .unwrap();
    let issue_type_b = IssueType::for_project(&project_b, &[])
        .await?
        .into_iter()
        .next()
        .unwrap();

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

    app.post("/api/v1/issues")
        .token(&scoped_token)
        .json(json!({"project_id": project_b.id.to_string(), "summary": "Blocked JSON string project"}))
        .await
        .assert_forbidden();
    let project_b_id = project_b.id.to_string();
    app.post("/api/v1/issues")
        .token(&scoped_token)
        .header("Accept", "application/json")
        .form([
            ("project_id", project_b_id.as_str()),
            ("summary", "Blocked form project"),
        ])
        .await
        .assert_forbidden();
    for summary in ["Blocked JSON string project", "Blocked form project"] {
        app.assert_database_missing("issues", json!({"project_id": project_b.id, "summary": summary}))
            .await;
    }
    let project_a_id = project_a.id.to_string();
    app.post("/api/v1/issues")
        .token(&scoped_token)
        .header("Accept", "application/json")
        .form([
            ("project_id", project_a_id.as_str()),
            ("summary", "Allowed form project"),
        ])
        .await
        .assert_created()
        .assert_json_path("project_id", project_a.id);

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
