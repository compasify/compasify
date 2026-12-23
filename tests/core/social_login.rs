use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{OidcProvider, Organization, User, UserSession, UserSocialAccount};
use app::services::oauth::{MICROSOFT_CONSUMERS_TENANT, ProviderRuntimeMode, resolve_runtime_mode};
use app::services::two_factor;
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

const ORG_TENANT_A: &str = "11111111-2222-3333-4444-555555555555";
const ORG_TENANT_B: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

const TEST_RSA_PKCS1_DER_B64: &str = "MIIEowIBAAKCAQEAl/aq3CF7bo6bolaSJqz7PSvPcEcZGfI8pEnxtV3k58FhOvd64GkwHjbLRgU3lqUrUdVDFWHbu+yP4Fx/F1/QNQ/TZWPYhjRJQyc5S9MT4nMsXSf97MSyyz0xNzK9aOWrT0tnrK6SV6cfn+h0xlvf8//k1VRA3sqtV9oZgGz95jLmMbzReyi5lxSOgXRvp3Rs6j0j8hkU22PEUKOFE4vC3n8Fdu140mY1APZSQcnBSRXvHwD3i6KNv5OuU0+xxbALOSBYp21uWwEPixcQAEoXW1XwCpg/GVb5NjgqQEVIktpr62ee6r4vhSGjdKn/iQl+Pkprzykg3eKkaLe6wpPqXwIDAQABAoIBAAkdI5kpLuhuCBp/26sTI8xC5OGEehZqx0VJJARvGavmlqi9L/LmjBq7yYwtAuz3gfYZ9riBEnceVHCty3eA6RFNni2OA+3kk+JBp3eLNL2Xj7kUjW+WSmzTAjEfy2lPoOsUCCc8nw0/ui9SdzJwTymolrZOo8dY23WR4Iapwr58BlXcGqPfGgUhHk6/RNak3DDf9bdmPM58j46wmzDHIUSBVs5lvdVvFy4Iw70kagtyrLwFFM2kYUOz2Fvd9FtKS6qC9fHIDulQPg5gSCd5UuG6lWNsOaakhMkeyjhki3NhbjVfqpJR7RuYJlsRR6l9nhcErsQY0xg9dhKFqcCXCd0CgYEAyIW+UbCzeSHk/jSrikAUZQEIu+PokG3AqJ/Gu4SBmJdrr4bALZREKH/DBiKy3WQhX3WvbHHs4A+jQpUldbI+mK9QLHdAVfZsf6TcdJEucnLUJjPZQk+cO9gBkt6K0m7Uo3/3LFP//uQyxF6zAGNV6AiDjPreJiEC1AJNAJBOd4sCgYEAwgGtxLv7qHU97eckTYW/AO0zU2r4+qkDZwgpKXkBG9/uvnWH6NmTHCklX7ttkXqtwE1VAcF6Fs3s1apo4HPLqFmCgYcHb8Z+6hD/mI0zQ4hwprMtQCSLZMeoD6KuEGjwi05uZkekAwCo7FvG8nYnSbQ+qV7axxWMIdDTovXgEv0CgYAUX9qFrGGgBjyhQ7LGWlp4JNHBXZfszOoNeCaWORF98qzDafqu5ujCALFNN0tbSWhGrcuERlMeNRiOlF75BYJsuyt3SSqlUWOW2KZ5xaKliFtcAlqp7TLftcP7K1eJqC886aywuVxChudNop2nhXBeIjdTpM3bq/EAn7c5PnBqnwKBgQCdDDbal0H08FOdjgr5JlekLF/sGyBJ6R9z/Es141pecjwVuZa3i8lmdnhmspbTuXeFwBQcQ77NTw11OWmEqLgoI61dpS0D8q8yU2hU2ZiyBnUKvOjYj7y3bFhDr/EwH4L5ghgke8HtHE+iZfj6tWLAa0R+XubDWlIB3cY0mM03EQKBgChx1T9/q6hFcfWmZNqHqjfV35pVM1/r8qk/YLUicxHaDq0W/qR6Lksol+/QgUY7OQGxeyLcot38h7DXGIKFPxvQbeGpWQ5IKUES9D+9sJucpca9w16VNKSwpMU96QrXgFVGg9XvU+3yDIGiV4aN9cHdt39TmzuW+hmCeLVy190c";
const TEST_RSA_N_B64U: &str = "l_aq3CF7bo6bolaSJqz7PSvPcEcZGfI8pEnxtV3k58FhOvd64GkwHjbLRgU3lqUrUdVDFWHbu-yP4Fx_F1_QNQ_TZWPYhjRJQyc5S9MT4nMsXSf97MSyyz0xNzK9aOWrT0tnrK6SV6cfn-h0xlvf8__k1VRA3sqtV9oZgGz95jLmMbzReyi5lxSOgXRvp3Rs6j0j8hkU22PEUKOFE4vC3n8Fdu140mY1APZSQcnBSRXvHwD3i6KNv5OuU0-xxbALOSBYp21uWwEPixcQAEoXW1XwCpg_GVb5NjgqQEVIktpr62ee6r4vhSGjdKn_iQl-Pkprzykg3eKkaLe6wpPqXw";
const TEST_RSA_E_B64U: &str = "AQAB";

fn disabled_oauth_app() -> Application {
    app::testing::configure().with_env("OAUTH_MODE", "disabled").create()
}

fn unsigned_jwt(claims: Value) -> String {
    let encode_part = |v: Value| URL_SAFE_NO_PAD.encode(v.to_string());
    format!(
        "{}.{}.signature",
        encode_part(json!({ "alg": "RS256" })),
        encode_part(claims)
    )
}

fn parse_query_map(location: &str) -> HashMap<String, String> {
    Url::parse(location)
        .expect("valid redirect URL")
        .query_pairs()
        .into_owned()
        .collect()
}

async fn configure_provider_as_super_admin(app: &Application, super_admin: &User, provider: &str, payload: Value) {
    // First-time social sign-ins create accounts only while registration is open.
    app.patch("/admin/system-settings")
        .acting_as(super_admin)
        .json(json!({ "allow_public_registration": true }))
        .await
        .assert_redirect_to("/admin/system-settings");
    app.patch(format!("/admin/system-settings/social-providers/{provider}"))
        .acting_as(super_admin)
        .json(payload)
        .await
        .assert_redirect_to("/admin/system-settings");
}

#[laravel::test]
async fn system_settings_social_config_applies_system_wide_and_switches_login_to_live(
    app: Application,
) -> laravel::Result<()> {
    let super_admin = create!(User::factory() { is_super_admin: true }).await?;
    let member = User::factory().create().await?;

    // Initially, unconfigured providers are disabled and hidden from /login.
    let login_before = app.get("/login").await;
    login_before
        .assert_ok()
        .assert_inertia()
        .equals("oauthProviders.google", false)
        .equals("oauthProviders.microsoft", false)
        .equals("oauthProviders.github", false)
        .equals("oauthProviders.providers.google.mode", "disabled")
        .equals("oauthProviders.providers.microsoft.mode", "disabled")
        .equals("oauthProviders.providers.github.mode", "disabled");

    // Non-super-admin cannot update system-wide social provider config.
    app.patch("/admin/system-settings/social-providers/google")
        .acting_as(&member)
        .json(json!({
            "enabled": true,
            "client_id": "bad",
            "client_secret": "bad",
        }))
        .await
        .assert_forbidden();

    // Super-admin configures Google, Microsoft, and GitHub system-wide.
    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "google",
        json!({
            "enabled": true,
            "client_id": "google-sys-client-id",
            "client_secret": "google-super-secret",
        }),
    )
    .await;
    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "microsoft",
        json!({
            "enabled": true,
            "client_id": "ms-sys-client-id",
            "client_secret": "ms-super-secret",
            "tenant": "common",
        }),
    )
    .await;
    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "github",
        json!({
            "enabled": true,
            "client_id": "gh-sys-client-id",
            "client_secret": "gh-super-secret",
        }),
    )
    .await;

    // Secrets are never exposed in Inertia props on /admin/system-settings.
    let settings_res = app.get("/admin/system-settings").acting_as(&super_admin).await;
    settings_res
        .assert_ok()
        .assert_dont_see("google-super-secret")
        .assert_dont_see("ms-super-secret")
        .assert_dont_see("gh-super-secret");

    // Login page immediately switches to live OAuth without server restart.
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("oauthProviders.google", true)
        .equals("oauthProviders.microsoft", true)
        .equals("oauthProviders.github", true)
        .equals("oauthProviders.providers.google.mode", "live")
        .equals("oauthProviders.providers.microsoft.mode", "live")
        .equals("oauthProviders.providers.github.mode", "live")
        .equals("oauthProviders.providers.microsoft.tenant", "common");

    // Disabling GitHub hides it from /login and returns 404 on /auth/github/redirect.
    configure_provider_as_super_admin(&app, &super_admin, "github", json!({ "enabled": false })).await;
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("oauthProviders.github", false)
        .equals("oauthProviders.providers.github.enabled", false);
    app.get("/auth/github/redirect").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn live_google_microsoft_personal_and_org_and_github_work_simultaneously(
    app: Application,
) -> laravel::Result<()> {
    let super_admin = create!(User::factory() { is_super_admin: true }).await?;

    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "google",
        json!({
            "enabled": true,
            "client_id": "google-client-1",
            "client_secret": "google-secret-1",
        }),
    )
    .await;
    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "microsoft",
        json!({
            "enabled": true,
            "client_id": "ms-client-1",
            "client_secret": "ms-secret-1",
            "tenant": "common",
        }),
    )
    .await;
    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "github",
        json!({
            "enabled": true,
            "client_id": "gh-client-1",
            "client_secret": "gh-secret-1",
        }),
    )
    .await;

    let now_secs = laravel::now().timestamp().as_second();

    // 1. Google Workspace user signs in (creates user without auto-creating an org)
    app.scope(async || -> laravel::Result<()> {
        let redir = app.get("/auth/google/redirect").await;
        redir.assert_redirect();
        let query = parse_query_map(redir.header("location").unwrap());
        assert_eq!(query["client_id"], "google-client-1");
        let nonce = query["nonce"].clone();
        let state = query["state"].clone();

        let _http = client::fake()
            .with(
                "oauth2.googleapis.com/token",
                json!({
                    "access_token": "ya29.test",
                    "id_token": unsigned_jwt(json!({
                        "iss": "https://accounts.google.com",
                        "aud": "google-client-1",
                        "sub": "g-user-100",
                        "nonce": nonce,
                        "exp": now_secs + 3600,
                        "email": "alex@acme.dev",
                        "email_verified": true,
                        "name": "Alex Rivera",
                        "hd": "acme.dev",
                    })),
                }),
            )
            .prevent_stray_requests();

        let cb = app
            .get(format!("/auth/google/callback?code=g-code&state={state}"))
            .with_cookies_from(&redir)
            .await;
        cb.assert_redirect_to("/your-work").assert_authenticated();
        Ok(())
    })
    .await?;

    let alex = User::first_where(User::email.eq("alex@acme.dev"))
        .await?
        .expect("Google user created");
    assert!(!Organization::query().exists().await?);

    // 2. Same user signs in with Microsoft Organizational (Entra ID) account using `preferred_username` + `xms_edov: 1`
    app.scope(async || -> laravel::Result<()> {
        let redir = app.get("/auth/microsoft/redirect").await;
        redir.assert_redirect();
        let query = parse_query_map(redir.header("location").unwrap());
        let nonce = query["nonce"].clone();
        let state = query["state"].clone();

        let _http = client::fake()
            .with(
                "login.microsoftonline.com/common/oauth2/v2.0/token",
                json!({
                    "access_token": "ms.at",
                    "id_token": unsigned_jwt(json!({
                        "iss": format!("https://login.microsoftonline.com/{ORG_TENANT_A}/v2.0"),
                        "aud": "ms-client-1",
                        "tid": ORG_TENANT_A,
                        "oid": "ms-oid-alex",
                        "nonce": nonce,
                        "exp": now_secs + 3600,
                        "preferred_username": "alex@acme.dev",
                        "xms_edov": 1,
                        "name": "Alex Rivera (Org)",
                    })),
                }),
            )
            .prevent_stray_requests();

        let cb = app
            .get(format!("/auth/microsoft/callback?code=ms-code&state={state}"))
            .with_cookies_from(&redir)
            .await;
        cb.assert_redirect_to("/your-work").assert_authenticated_as(&alex);
        Ok(())
    })
    .await?;

    // 3. Same user signs in with GitHub using primary verified email from /user/emails
    app.scope(async || -> laravel::Result<()> {
        let redir = app.get("/auth/github/redirect").await;
        redir.assert_redirect();
        let query = parse_query_map(redir.header("location").unwrap());
        let state = query["state"].clone();

        let _http = client::fake()
            .with(
                "github.com/login/oauth/access_token",
                json!({ "access_token": "gho_123", "token_type": "bearer" }),
            )
            .with(
                "api.github.com/user",
                json!({
                    "id": 987654,
                    "login": "alexr",
                    "name": "Alex Rivera",
                    "email": null,
                    "avatar_url": "https://avatars.githubusercontent.com/u/987654",
                }),
            )
            .with(
                "api.github.com/user/emails",
                json!([
                    { "email": "alex@acme.dev", "primary": true, "verified": true },
                ]),
            )
            .prevent_stray_requests();

        let cb = app
            .get(format!("/auth/github/callback?code=gh-code&state={state}"))
            .with_cookies_from(&redir)
            .await;
        cb.assert_redirect_to("/your-work").assert_authenticated_as(&alex);
        Ok(())
    })
    .await?;

    // User now has all 3 providers linked simultaneously in user_social_accounts.
    let links = UserSocialAccount::query()
        .filter(UserSocialAccount::user_id.eq(alex.id))
        .get()
        .await?;
    assert_eq!(links.len(), 3);
    let ms_link = links.iter().find(|l| l.provider == "microsoft").unwrap();
    assert_eq!(ms_link.account_type.as_deref(), Some("organization"));
    assert_eq!(ms_link.tenant_id.as_deref(), Some(ORG_TENANT_A));

    // 4. Personal Microsoft account user also signs in cleanly under `common`
    app.scope(async || -> laravel::Result<()> {
        let redir = app.get("/auth/microsoft/redirect").await;
        redir.assert_redirect();
        let query = parse_query_map(redir.header("location").unwrap());
        let nonce = query["nonce"].clone();
        let state = query["state"].clone();

        let _http = client::fake()
            .with(
                "login.microsoftonline.com/common/oauth2/v2.0/token",
                json!({
                    "access_token": "ms.personal.at",
                    "id_token": unsigned_jwt(json!({
                        "iss": format!("https://login.microsoftonline.com/{MICROSOFT_CONSUMERS_TENANT}/v2.0"),
                        "aud": "ms-client-1",
                        "tid": MICROSOFT_CONSUMERS_TENANT,
                        "oid": "ms-oid-personal-1",
                        "nonce": nonce,
                        "exp": now_secs + 3600,
                        "email": "personal.user@outlook.com",
                        "name": "Personal User",
                    })),
                }),
            )
            .prevent_stray_requests();

        let cb = app
            .get(format!("/auth/microsoft/callback?code=ms-pers&state={state}"))
            .with_cookies_from(&redir)
            .await;
        cb.assert_redirect_to("/your-work").assert_authenticated();
        Ok(())
    })
    .await?;

    let personal = User::first_where(User::email.eq("personal.user@outlook.com"))
        .await?
        .expect("personal microsoft user created");
    let personal_link = UserSocialAccount::first_where(
        UserSocialAccount::user_id.eq(personal.id) & UserSocialAccount::provider.eq("microsoft"),
    )
    .await?
    .unwrap();
    assert_eq!(personal_link.account_type.as_deref(), Some("personal"));

    Ok(())
}

#[laravel::test]
async fn microsoft_tenant_policies_and_xms_edov_verification_are_enforced(app: Application) -> laravel::Result<()> {
    let super_admin = create!(User::factory() { is_super_admin: true }).await?;
    let now_secs = laravel::now().timestamp().as_second();

    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "microsoft",
        json!({
            "enabled": true,
            "client_id": "ms-client-policy",
            "client_secret": "ms-secret-policy",
            "tenant": "common",
        }),
    )
    .await;

    // 1. Multi-tenant `common` organizational account WITHOUT `xms_edov` and NOT in `trusted_tenants` -> rejected!
    app.scope(async || -> laravel::Result<()> {
        let redir = app.get("/auth/microsoft/redirect").await;
        let query = parse_query_map(redir.header("location").unwrap());
        let _http = client::fake()
            .with(
                "login.microsoftonline.com/common/oauth2/v2.0/token",
                json!({
                    "access_token": "ms.at",
                    "id_token": unsigned_jwt(json!({
                        "iss": format!("https://login.microsoftonline.com/{ORG_TENANT_A}/v2.0"),
                        "aud": "ms-client-policy",
                        "tid": ORG_TENANT_A,
                        "oid": "ms-unverified-1",
                        "nonce": query["nonce"],
                        "exp": now_secs + 3600,
                        "email": "unverified.org@example.com",
                    })),
                }),
            )
            .prevent_stray_requests();

        app.get(format!("/auth/microsoft/callback?code=c1&state={}", query["state"]))
            .with_cookies_from(&redir)
            .await
            .assert_redirect_to("/login")
            .assert_guest();
        Ok(())
    })
    .await?;

    // 2. Adding ORG_TENANT_A to `trusted_tenants` and `allowed_tenants` allows ORG_TENANT_A, blocks ORG_TENANT_B
    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "microsoft",
        json!({
            "tenant": "organizations",
            "allowed_tenants": [ORG_TENANT_A],
            "trusted_tenants": [ORG_TENANT_A],
        }),
    )
    .await;

    // ORG_TENANT_B (even with xms_edov=true) is blocked by `allowed_tenants`
    app.scope(async || -> laravel::Result<()> {
        let redir = app.get("/auth/microsoft/redirect").await;
        let query = parse_query_map(redir.header("location").unwrap());
        let _http = client::fake()
            .with(
                "login.microsoftonline.com/organizations/oauth2/v2.0/token",
                json!({
                    "access_token": "ms.at",
                    "id_token": unsigned_jwt(json!({
                        "iss": format!("https://login.microsoftonline.com/{ORG_TENANT_B}/v2.0"),
                        "aud": "ms-client-policy",
                        "tid": ORG_TENANT_B,
                        "oid": "ms-tenant-b-1",
                        "nonce": query["nonce"],
                        "exp": now_secs + 3600,
                        "email": "user@tenant-b.com",
                        "xms_edov": true,
                    })),
                }),
            )
            .prevent_stray_requests();

        app.get(format!("/auth/microsoft/callback?code=c2&state={}", query["state"]))
            .with_cookies_from(&redir)
            .await
            .assert_redirect_to("/login")
            .assert_guest();
        Ok(())
    })
    .await?;

    // ORG_TENANT_A succeeds via trusted_tenants even without `xms_edov`
    app.scope(async || -> laravel::Result<()> {
        let redir = app.get("/auth/microsoft/redirect").await;
        let query = parse_query_map(redir.header("location").unwrap());
        let _http = client::fake()
            .with(
                "login.microsoftonline.com/organizations/oauth2/v2.0/token",
                json!({
                    "access_token": "ms.at",
                    "id_token": unsigned_jwt(json!({
                        "iss": format!("https://login.microsoftonline.com/{ORG_TENANT_A}/v2.0"),
                        "aud": "ms-client-policy",
                        "tid": ORG_TENANT_A,
                        "oid": "ms-tenant-a-1",
                        "nonce": query["nonce"],
                        "exp": now_secs + 3600,
                        "preferred_username": "staff@tenant-a.com",
                    })),
                }),
            )
            .prevent_stray_requests();

        app.get(format!("/auth/microsoft/callback?code=c3&state={}", query["state"]))
            .with_cookies_from(&redir)
            .await
            .assert_redirect_to("/your-work")
            .assert_authenticated();
        Ok(())
    })
    .await?;

    Ok(())
}

#[laravel::test]
async fn profile_connect_and_disconnect_prevents_lockout_and_supports_different_emails(
    app: Application,
) -> laravel::Result<()> {
    let super_admin = create!(User::factory() { is_super_admin: true }).await?;
    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "google",
        json!({
            "enabled": true,
            "client_id": "g-link",
            "client_secret": "g-link-sec",
        }),
    )
    .await;
    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "github",
        json!({
            "enabled": true,
            "client_id": "gh-link",
            "client_secret": "gh-link-sec",
        }),
    )
    .await;

    let now_secs = laravel::now().timestamp().as_second();

    // Passwordless user signs up via Google
    let mut cookie_source = None;
    app.scope(async || -> laravel::Result<()> {
        let redir = app.get("/auth/google/redirect").await;
        let query = parse_query_map(redir.header("location").unwrap());
        let _http = client::fake()
            .with(
                "oauth2.googleapis.com/token",
                json!({
                    "access_token": "ya29.l",
                    "id_token": unsigned_jwt(json!({
                        "iss": "https://accounts.google.com",
                        "aud": "g-link",
                        "sub": "g-sub-link-1",
                        "nonce": query["nonce"],
                        "exp": now_secs + 3600,
                        "email": "primary.dev@example.com",
                        "email_verified": true,
                    })),
                }),
            )
            .prevent_stray_requests();

        let cb = app
            .get(format!("/auth/google/callback?code=gc&state={}", query["state"]))
            .with_cookies_from(&redir)
            .await;
        cb.assert_redirect_to("/your-work").assert_authenticated();
        cookie_source = Some(cb);
        Ok(())
    })
    .await?;

    let user = User::first_where(User::email.eq("primary.dev@example.com"))
        .await?
        .unwrap();
    let session_res = cookie_source.unwrap();

    // Attempting to disconnect the ONLY login method (no password) is refused.
    app.delete("/profile/social/google")
        .with_cookies_from(&session_res)
        .await
        .assert_redirect_to("/profile");
    assert_eq!(
        UserSocialAccount::query()
            .filter(UserSocialAccount::user_id.eq(user.id))
            .count()
            .await?,
        1
    );

    // Connect GitHub with a DIFFERENT email while signed in.
    app.scope(async || -> laravel::Result<()> {
        let connect_redir = app
            .get("/profile/social/github/connect")
            .with_cookies_from(&session_res)
            .await;
        connect_redir.assert_redirect();
        let query = parse_query_map(connect_redir.header("location").unwrap());

        let _http = client::fake()
            .with(
                "github.com/login/oauth/access_token",
                json!({ "access_token": "gho_link", "token_type": "bearer" }),
            )
            .with(
                "api.github.com/user",
                json!({ "id": 55501, "login": "oss-handle", "name": "Dev Handle" }),
            )
            .with(
                "api.github.com/user/emails",
                json!([{ "email": "different.oss@example.org", "primary": true, "verified": true }]),
            )
            .prevent_stray_requests();

        app.get(format!("/auth/github/callback?code=ghc&state={}", query["state"]))
            .with_cookies_from(&connect_redir)
            .await
            .assert_redirect_to("/profile");
        Ok(())
    })
    .await?;

    assert_eq!(
        UserSocialAccount::query()
            .filter(UserSocialAccount::user_id.eq(user.id))
            .count()
            .await?,
        2
    );

    // Now disconnecting Google succeeds because GitHub remains connected.
    app.delete("/profile/social/google")
        .with_cookies_from(&session_res)
        .await
        .assert_redirect_to("/profile");
    assert_eq!(
        UserSocialAccount::query()
            .filter(UserSocialAccount::user_id.eq(user.id))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn social_login_respects_two_factor_challenge_and_records_session(app: Application) -> laravel::Result<()> {
    let super_admin = create!(User::factory() { is_super_admin: true }).await?;
    configure_provider_as_super_admin(
        &app,
        &super_admin,
        "google",
        json!({
            "enabled": true,
            "client_id": "g-2fa",
            "client_secret": "g-2fa-sec",
        }),
    )
    .await;

    let mut user = create!(User::factory() {
        email: "mfa.social@example.com",
        password: "Password123!",
    })
    .await?;
    let secret = two_factor::generate_secret();
    let encrypted = two_factor::encrypt_secret(user.id, &secret)?;
    update!(user {
        two_factor_secret: Some(encrypted),
        two_factor_confirmed_at: Some(laravel::now()),
    })
    .await?;

    let now_secs = laravel::now().timestamp().as_second();
    let mut challenge_res = None;
    app.scope(async || -> laravel::Result<()> {
        let redir = app.get("/auth/google/redirect").await;
        let query = parse_query_map(redir.header("location").unwrap());
        let _http = client::fake()
            .with(
                "oauth2.googleapis.com/token",
                json!({
                    "access_token": "ya29.2fa",
                    "id_token": unsigned_jwt(json!({
                        "iss": "https://accounts.google.com",
                        "aud": "g-2fa",
                        "sub": "g-2fa-sub",
                        "nonce": query["nonce"],
                        "exp": now_secs + 3600,
                        "email": "mfa.social@example.com",
                        "email_verified": true,
                    })),
                }),
            )
            .prevent_stray_requests();

        let cb = app
            .get(format!("/auth/google/callback?code=g2fa&state={}", query["state"]))
            .with_cookies_from(&redir)
            .await;
        cb.assert_redirect_to("/two-factor-challenge").assert_guest();
        challenge_res = Some(cb);
        Ok(())
    })
    .await?;

    let code = two_factor::totp_code_at(&secret, two_factor::current_unix_secs()).unwrap();
    let verified_res = app
        .post("/two-factor-challenge")
        .with_cookies_from(&challenge_res.unwrap())
        .json(json!({ "code": code }))
        .await;
    verified_res
        .assert_redirect_to("/your-work")
        .assert_authenticated_as(&user);

    assert!(
        UserSession::query()
            .filter(UserSession::user_id.eq(user.id))
            .exists()
            .await?
    );

    Ok(())
}

#[laravel::test(app = disabled_oauth_app)]
async fn unconfigured_and_disabled_oauth_providers_are_hidden(app: Application) -> laravel::Result<()> {
    create!(User::factory() { is_super_admin: true }).await?;

    // Unconfigured or disabled providers never expose stub routes.
    assert_eq!(
        resolve_runtime_mode(true, "auto", "none"),
        ProviderRuntimeMode::Disabled
    );
    assert_eq!(
        resolve_runtime_mode(true, "disabled", "database"),
        ProviderRuntimeMode::Disabled
    );
    assert_eq!(
        resolve_runtime_mode(true, "auto", "database"),
        ProviderRuntimeMode::LiveDynamic
    );

    // Disabled OAUTH_MODE hides all providers on /login and returns 404 on redirect/legacy stub routes.
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("oauthProviders.google", false)
        .equals("oauthProviders.microsoft", false)
        .equals("oauthProviders.github", false);

    app.get("/auth/google/redirect").await.assert_not_found();
    app.get("/auth/google/stub?state=abc").await.assert_not_found();

    Ok(())
}

async fn spawn_entra_style_oidc_idp(tid: String, nonce_slot: Arc<Mutex<Option<String>>>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind mock Entra IdP");
    let addr = listener.local_addr().unwrap();
    let base = format!("http://127.0.0.1:{}", addr.port());

    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let base = base.clone();
            let tid = tid.clone();
            let nonce_slot = Arc::clone(&nonce_slot);
            tokio::spawn(async move {
                let mut buf = vec![0_u8; 16384];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                let raw = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = raw.lines().next().unwrap_or("");
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("GET");
                let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/");

                let (status, json_body) = match (method, path) {
                    ("GET", "/organizations/v2.0/.well-known/openid-configuration") => (
                        "200 OK",
                        json!({
                            "issuer": format!("{base}/{{tenantid}}/v2.0"),
                            "authorization_endpoint": format!("{base}/organizations/oauth2/v2.0/authorize"),
                            "token_endpoint": format!("{base}/organizations/oauth2/v2.0/token"),
                            "jwks_uri": format!("{base}/common/discovery/v2.0/keys"),
                            "scopes_supported": ["openid", "profile", "email"],
                        })
                        .to_string(),
                    ),
                    ("GET", "/common/discovery/v2.0/keys") => (
                        "200 OK",
                        json!({
                            "keys": [{
                                "kty": "RSA",
                                "kid": "entra-key-1",
                                "alg": "RS256",
                                "use": "sig",
                                "n": TEST_RSA_N_B64U,
                                "e": TEST_RSA_E_B64U,
                            }]
                        })
                        .to_string(),
                    ),
                    ("POST", "/organizations/oauth2/v2.0/token") => {
                        let now_secs = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap()
                            .as_secs()
                            + 3600;
                        let nonce = nonce_slot.lock().unwrap().clone().unwrap_or_default();
                        let claims = json!({
                            "iss": format!("{base}/{tid}/v2.0"),
                            "sub": "entra-sub-1",
                            "aud": "entra-oidc-client",
                            "tid": tid,
                            "exp": now_secs,
                            "nonce": nonce,
                            "preferred_username": "entra.member@corp.example",
                            "xms_edov": true,
                            "name": "Entra Corp User",
                        });
                        let der = STANDARD.decode(TEST_RSA_PKCS1_DER_B64).unwrap();
                        let mut header = Header::new(Algorithm::RS256);
                        header.kid = Some("entra-key-1".to_owned());
                        let jwt = encode(&header, &claims, &EncodingKey::from_rsa_der(&der)).unwrap();
                        (
                            "200 OK",
                            json!({
                                "access_token": "entra-at",
                                "token_type": "Bearer",
                                "id_token": jwt,
                            })
                            .to_string(),
                        )
                    }
                    _ => ("404 Not Found", "{\"error\":\"not_found\"}".to_owned()),
                };

                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json_body}",
                    json_body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });

    addr
}

#[laravel::test]
async fn enterprise_oidc_supports_microsoft_entra_tenantid_template_and_xms_edov(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let _org = create_organization_with_defaults(&owner, "Entra Org", Some("entra-org")).await?;

    let nonce_slot = Arc::new(Mutex::new(None));
    let idp_addr = spawn_entra_style_oidc_idp(ORG_TENANT_A.to_owned(), Arc::clone(&nonce_slot)).await;
    let base = format!("http://127.0.0.1:{}", idp_addr.port());

    app.post("/admin/oidc-providers")
        .acting_as(&owner)
        .json(json!({
            "name": "Corp Entra ID",
            "slug": "corp-entra",
            "provider_preset": "entra_id",
            "issuer_url": format!("{base}/organizations/v2.0"),
            "discovery_url": format!("{base}/organizations/v2.0/.well-known/openid-configuration"),
            "client_id": "entra-oidc-client",
            "client_secret": "entra-secret",
            "ssrf_allowlist": ["127.0.0.1"],
            "auto_provision": true,
            "is_active": true,
        }))
        .await
        .assert_status(201);

    let _provider = OidcProvider::first_where(OidcProvider::slug.eq("corp-entra"))
        .await?
        .expect("OIDC provider saved");

    let redir = app.get("/auth/oidc/corp-entra/redirect").await;
    redir.assert_redirect();
    let query = parse_query_map(redir.header("location").unwrap());
    *nonce_slot.lock().unwrap() = Some(query["nonce"].clone());

    let cb = app
        .get(format!(
            "/auth/oidc/corp-entra/callback?code=e-code&state={}",
            query["state"]
        ))
        .with_cookies_from(&redir)
        .await;
    cb.assert_redirect_to("/your-work").assert_authenticated();

    let created = User::first_where(User::email.eq("entra.member@corp.example"))
        .await?
        .expect("Entra OIDC user provisioned");
    assert_eq!(created.auth_source, "oidc");

    Ok(())
}
