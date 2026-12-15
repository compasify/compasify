use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{DirectoryConfig, OidcProvider, OrgRole, OrganizationDomain, OrganizationMember, User};
use laravel::db::Json;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::testing::prelude::*;
use serde_json::json;

async fn create_active_oidc(org_id: u64, name: &str, slug: &str) -> laravel::Result<OidcProvider> {
    create!(OidcProvider {
        organization_id: org_id,
        name,
        slug,
        provider_preset: "generic",
        issuer_url: format!("https://idp.{slug}.test"),
        discovery_url: format!("https://idp.{slug}.test/.well-known/openid-configuration"),
        client_id: format!("client-{slug}"),
        client_secret_ciphertext: None,
        custom_ca_pem: None,
        allow_insecure_tls: false,
        ssrf_allowlist: Json(vec![]),
        scopes: Json(vec!["openid".to_owned(), "profile".to_owned(), "email".to_owned()]),
        group_claim: "groups",
        group_mapping: json!({}),
        auto_provision: true,
        is_active: true,
    })
    .await
}

#[laravel::test]
async fn login_hides_org_oidc_list_by_default_and_scopes_by_org_url(app: Application) -> laravel::Result<()> {
    let super_admin = create!(User::factory() { is_super_admin: true }).await?;
    let org_a = create_organization_with_defaults(&super_admin, "Acme Corp", Some("acme")).await?;
    let org_b = create_organization_with_defaults(&super_admin, "Beta Labs", Some("beta")).await?;

    create_active_oidc(org_a.id, "Acme GitLab", "acme-gitlab").await?;
    create_active_oidc(org_b.id, "Beta Okta", "beta-okta").await?;

    // Default sso_button mode: /login shows single Continue with SSO button and never leaks org OIDC list.
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("hasSsoProviders", true)
        .equals("oidcProviders", json!([]))
        .equals("ldapEnabled", false);

    // Org-scoped login page shows ONLY Acme's OIDC provider.
    app.get("/login/org/acme")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("hasSsoProviders", false)
        .equals("orgContext.slug", "acme")
        .equals(
            "oidcProviders",
            json!([{ "slug": "acme-gitlab", "name": "Acme GitLab", "provider_preset": "generic" }]),
        );

    // Org-scoped login page for Beta shows ONLY Beta's OIDC provider.
    app.get("/login/org/beta")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("orgContext.slug", "beta")
        .equals(
            "oidcProviders",
            json!([{ "slug": "beta-okta", "name": "Beta Okta", "provider_preset": "generic" }]),
        );

    // Switching System Settings to direct_buttons (self-hosted) exposes all active OIDC buttons on /login.
    app.patch("/admin/system-settings")
        .acting_as(&super_admin)
        .json(json!({ "oidc_login_display_mode": "direct_buttons" }))
        .await
        .assert_redirect_to("/admin/system-settings");

    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("hasSsoProviders", false)
        .equals(
            "oidcProviders",
            json!([
                { "slug": "acme-gitlab", "name": "Acme GitLab", "provider_preset": "generic" },
                { "slug": "beta-okta", "name": "Beta Okta", "provider_preset": "generic" }
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn sso_discovery_routes_verified_domain_and_prevents_hijacking(app: Application) -> laravel::Result<()> {
    let super_admin = create!(User::factory() { is_super_admin: true }).await?;
    let owner_b = User::factory().create().await?;

    let org_a = create_organization_with_defaults(&super_admin, "Acme Corp", Some("acme")).await?;
    let org_b = create_organization_with_defaults(&owner_b, "Beta Labs", Some("beta")).await?;
    create_active_oidc(org_a.id, "Acme GitLab", "acme-gitlab").await?;

    // Ensure super_admin's active org is org_a.
    let mut admin_ref = super_admin.clone();
    update!(admin_ref {
        active_organization_id: Some(org_a.id),
    })
    .await?;

    // Add domain to Acme (unverified initially).
    app.post("/admin/organization-domains")
        .acting_as(&admin_ref)
        .json(json!({ "domain": "acme.test" }))
        .await
        .assert_redirect_to("/admin/integrations");

    let domain = OrganizationDomain::first_where(
        OrganizationDomain::organization_id.eq(org_a.id) & OrganizationDomain::domain.eq("acme.test"),
    )
    .await?
    .expect("domain created");
    assert!(domain.verified_at.is_none());

    // Unverified domain does NOT route via /login/sso/discover.
    app.post("/login/sso/discover")
        .json(json!({ "identifier": "alice@acme.test" }))
        .await
        .assert_unprocessable();

    // Super-admin manually verifies the domain.
    app.post(format!("/admin/organization-domains/{}/verify", domain.id))
        .acting_as(&admin_ref)
        .json(json!({ "force_verify": true }))
        .await
        .assert_redirect_to("/admin/integrations");

    // Org B cannot claim an already verified domain.
    let mut owner_b_ref = owner_b.clone();
    update!(owner_b_ref {
        active_organization_id: Some(org_b.id),
    })
    .await?;
    app.post("/admin/organization-domains")
        .acting_as(&owner_b_ref)
        .json(json!({ "domain": "acme.test" }))
        .await
        .assert_unprocessable();

    // Verified domain routes directly to Acme's single OIDC provider with login_hint.
    let discover = app
        .post("/login/sso/discover")
        .json(json!({ "identifier": "alice@acme.test" }))
        .await;
    discover.assert_redirect();
    let loc = discover.header("location").expect("redirect location");
    assert_eq!(loc, "/auth/oidc/acme-gitlab/redirect?login_hint=alice%40acme.test");

    // When org also has LDAP active, discovery routes to the org-scoped login page with email prefilled.
    create!(DirectoryConfig {
        organization_id: org_a.id,
        name: "Acme LDAP",
        provider_type: "ldap",
        ldap_url: "ldap://ldap.acme.test:389",
        tls_mode: "none",
        custom_ca_pem: None,
        allow_insecure_tls: false,
        ssrf_allowlist: Json(vec![]),
        bind_dn: "cn=admin,dc=acme,dc=test",
        bind_password_ciphertext: None,
        base_dn: "dc=acme,dc=test",
        user_search_base: None,
        user_filter: "(uid={username})",
        group_search_base: None,
        group_filter: "(objectClass=groupOfNames)",
        directory_flavor: "open_ldap",
        page_size: 200,
        attribute_map: json!({}),
        group_mapping: json!({}),
        sync_cron: "0 * * * *",
        auto_provision: true,
        auto_suspend: false,
        is_active: true,
    })
    .await?;

    let discover_multi = app
        .post("/login/sso/discover")
        .json(json!({ "identifier": "alice@acme.test" }))
        .await;
    discover_multi.assert_redirect();
    assert_eq!(
        discover_multi.header("location").unwrap(),
        "/login/org/acme?email=alice%40acme.test"
    );

    Ok(())
}

#[laravel::test]
async fn sso_enforcement_blocks_member_password_login_but_allows_owner_break_glass(
    app: Application,
) -> laravel::Result<()> {
    let owner = create!(User::factory() {
        email: "owner@enforced.test",
        password: "password123",
        is_super_admin: false,
    })
    .await?;
    let member = create!(User::factory() {
        email: "member@enforced.test",
        password: "password123",
        is_super_admin: false,
    })
    .await?;

    let org = create_organization_with_defaults(&owner, "Enforced Org", Some("enforced")).await?;
    create!(OrganizationMember {
        organization_id: org.id,
        user_id: member.id,
        role: OrgRole::Member,
        joined_at: laravel::now(),
    })
    .await?;

    create_active_oidc(org.id, "Enforced IdP", "enforced-idp").await?;
    create!(OrganizationDomain {
        organization_id: org.id,
        domain: "enforced.test",
        verification_token: "tok-verified",
        verified_at: Some(laravel::now()),
        sso_enforced: true,
    })
    .await?;

    // Regular member on enforced domain is blocked from password login.
    app.post("/login")
        .form([("email", "member@enforced.test"), ("password", "password123")])
        .await
        .assert_redirect()
        .assert_guest();

    // Organization Owner retains break-glass password login.
    app.post("/login")
        .form([("email", "owner@enforced.test"), ("password", "password123")])
        .await
        .assert_redirect_to("/your-work")
        .assert_authenticated_as(&owner);

    Ok(())
}
