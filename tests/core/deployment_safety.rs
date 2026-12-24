use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::config::deployment::{MailRecipientConfig, may_email, refuse_placeholder_secrets};
use app::models::{DevIntegration, OrganizationInvitation, SystemSetting, User};
use compasify_core::support::webhook_signatures::{verify_github_signature, verify_gitlab_token};
use hmac::{Hmac, KeyInit, Mac};
use laravel::config::{Config, Env};
use laravel::mail;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use serde_json::json;
use sha2::{Digest, Sha256};

const PLACEHOLDER_KEY: &str = "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
const PRIVATE_KEY: &str = "base64:J63qRTDLub5NuZvP+kb8YIorGS6qFYHKVo6u7179stY=";

fn config(env: &str, key: &str, reverb_secret: &str) -> Config {
    Config::from_env(&Env::from_iter([
        ("APP_ENV", env),
        ("APP_KEY", key),
        ("REVERB_APP_ID", "compasify-app"),
        ("REVERB_APP_KEY", "compasify-key"),
        ("REVERB_APP_SECRET", reverb_secret),
    ]))
}

#[test]
fn production_refuses_published_placeholder_secrets() {
    let key_error = refuse_placeholder_secrets(&config("production", PLACEHOLDER_KEY, "private")).unwrap_err();
    assert!(key_error.to_string().contains("APP_KEY"));

    let reverb_error = refuse_placeholder_secrets(&config("production", PRIVATE_KEY, "compasify-secret")).unwrap_err();
    assert!(reverb_error.to_string().contains("REVERB_APP_SECRET"));

    assert!(refuse_placeholder_secrets(&config("staging", PLACEHOLDER_KEY, "private")).is_err());
    assert!(refuse_placeholder_secrets(&config("production", PRIVATE_KEY, "private")).is_ok());
    assert!(refuse_placeholder_secrets(&config("local", PLACEHOLDER_KEY, "compasify-secret")).is_ok());
}

#[test]
fn development_emails_only_listed_recipients() {
    let config = |env: &str, allowed: &str| {
        let mut config = Config::from_env(&Env::from_iter([("APP_ENV", env)]));
        config.set(MailRecipientConfig {
            allowed: allowed.split(',').map(str::to_owned).collect(),
        });
        config
    };

    assert!(!may_email(&config("local", ""), "colleague@example.com"));
    assert!(!may_email(&config("local", " , "), "colleague@example.com"));
    assert!(may_email(&config("production", ""), "colleague@example.com"));

    for env in ["local", "production"] {
        let config = config(env, "dev@example.com, Lead@example.com");
        assert!(may_email(&config, "DEV@example.com"));
        assert!(may_email(&config, "lead@example.com"));
        assert!(!may_email(&config, "colleague@example.com"));
        assert!(!may_email(&config, "notdev@example.com"));
    }
}

/// Port 1 refuses connections, so a message that reaches the SMTP server fails and a held one succeeds.
#[laravel::test]
async fn an_unlisted_recipient_never_reaches_the_smtp_server(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory() { is_super_admin: true }).await?;
    let mut settings = SystemSetting::current().await?;
    update!(settings {
        mail_driver: "smtp",
        mail_smtp_host: Some("127.0.0.1"),
        mail_smtp_port: 1,
        mail_smtp_encryption: "none",
    })
    .await?;

    app.post("/admin/system-settings/test-mail")
        .acting_as(&admin)
        .json(json!({ "to": "colleague@example.com" }))
        .await
        .assert_session_has(
            "status",
            "Test email not sent: colleague@example.com is not in MAIL_ALLOWED_RECIPIENTS.",
        );

    Ok(())
}

#[laravel::test]
async fn a_fresh_installation_keeps_public_registration_closed(app: Application) -> laravel::Result<()> {
    assert!(!SystemSetting::current().await?.allow_public_registration);
    create!(User::factory() { is_super_admin: true }).await?;

    app.post("/register")
        .json(json!({
            "name": "Uninvited",
            "email": "uninvited@example.com",
            "password": "Password123!",
            "password_confirmation": "Password123!",
        }))
        .await
        .assert_forbidden();
    assert!(
        User::first_where(User::email.eq("uninvited@example.com"))
            .await?
            .is_none()
    );

    Ok(())
}

#[test]
fn an_empty_webhook_secret_never_verifies() {
    let body = b"{}";
    let mut mac = Hmac::<Sha256>::new_from_slice(b"").unwrap();
    mac.update(body);
    let signature = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));

    assert!(!verify_github_signature("", body, Some(&signature)));
    assert!(!verify_gitlab_token("", Some("")));
    assert!(!verify_gitlab_token("  ", Some("  ")));
    assert!(verify_gitlab_token("private", Some("private")));
}

#[laravel::test]
async fn a_blank_webhook_secret_is_rejected(app: Application) -> laravel::Result<()> {
    let mut owner = User::factory().create().await?;
    let org = create_organization_with_defaults(&owner, "Acme Corp", Some("acme")).await?;
    update!(owner {
        active_organization_id: Some(org.id),
    })
    .await?;

    app.post("/admin/integrations")
        .acting_as(&owner)
        .json(json!({ "provider": "gitlab", "name": "GitLab", "webhook_secret": "   " }))
        .await
        .assert_invalid(&["webhook_secret"]);
    assert!(!DevIntegration::query().exists().await?);

    Ok(())
}

#[laravel::test]
async fn smtp_settings_reject_plaintext_sign_in_and_invalid_ca(app: Application) -> laravel::Result<()> {
    let admin = create!(User::factory() { is_super_admin: true }).await?;

    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({ "mail_smtp_encryption": "none", "mail_smtp_username": "mailer" }))
        .await
        .assert_invalid(&["mail_smtp_encryption"]);
    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({ "mail_smtp_custom_ca_pem": "not a certificate" }))
        .await
        .assert_invalid(&["mail_smtp_custom_ca_pem"]);

    let settings = SystemSetting::current().await?;
    assert_eq!(settings.mail_smtp_encryption, "starttls");
    assert!(settings.mail_smtp_username.is_none());
    assert!(settings.mail_smtp_custom_ca_pem.is_none());

    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({ "mail_smtp_encryption": "none", "mail_smtp_username": null }))
        .await
        .assert_redirect_to("/admin/system-settings");

    Ok(())
}

#[laravel::test]
async fn an_invitation_opens_registration_only_for_its_recipient(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let admin = User::factory().super_admin().create().await?;
    let org = create_organization_with_defaults(&admin, "Invite Org", Some("invite-org")).await?;
    let token = "registration-invitation-token";
    create!(OrganizationInvitation {
        organization_id: org.id,
        email: Some("new.person@example.com"),
        token_hash: hex::encode(Sha256::digest(token.as_bytes())),
        invited_by: admin.id,
        expires_at: laravel::now() + 1.days(),
    })
    .await?;
    let form = |email: &'static str| {
        [
            ("name", "New Person"),
            ("email", email),
            ("password", "A-long-passphrase-42"),
            ("password_confirmation", "A-long-passphrase-42"),
        ]
    };

    app.post("/register")
        .form(form("new.person@example.com"))
        .await
        .assert_status(403);

    let accept_path = format!("/invitations/{token}/accept");
    app.post("/register")
        .with_session(json!({ "url": { "intended": accept_path } }))
        .form(form("someone.else@example.com"))
        .await
        .assert_invalid(&["email"]);
    app.post("/register")
        .with_session(json!({ "url": { "intended": accept_path } }))
        .form(form("new.person@example.com"))
        .await
        .assert_redirect_to(&accept_path);
    assert!(
        User::first_where(User::email.eq("new.person@example.com"))
            .await?
            .is_some()
    );
    Ok(())
}

fn with_only_goals() -> Application {
    app::testing::configure().with_env("OPTIONAL_MODULES", "goals").create()
}

#[laravel::test(app = with_only_goals)]
async fn only_the_modules_an_installation_asks_for_answer(app: Application) -> laravel::Result<()> {
    let admin = User::factory().super_admin().create().await?;
    create_organization_with_defaults(&admin, "Modules Org", Some("modules-org")).await?;

    app.get("/crm").acting_as(&admin).await.assert_not_found();
    app.get("/mission-control").acting_as(&admin).await.assert_not_found();
    app.get("/goals").acting_as(&admin).await.assert_ok();
    let page = app.get("/your-work").acting_as(&admin).await.assert_inertia();
    assert_eq!(page.page().props["enabledModules"], json!(["goals"]));

    #[cfg(feature = "agent-runtime")]
    {
        let profile = app.get("/profile").acting_as(&admin).await.assert_inertia();
        let tools = profile.page().props["assistantTools"].to_string();
        assert!(
            tools.contains("\"create_goal\"") && !tools.contains("\"capacity\""),
            "{tools}"
        );
    }
    Ok(())
}
