use app::mail::SystemTestMail;
use app::models::{SystemSetting, User};
use app::services::file_storage::{StorageDriver, StorageEnvironment, merge_settings};
use laravel::http::client::Attachment;
use laravel::mail;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::json;

async fn create_super_admin(email: &str) -> laravel::Result<User> {
    let mut admin = User::factory().create().await?;
    update!(admin {
        email,
        is_super_admin: true,
    })
    .await?;
    Ok(admin)
}

#[laravel::test]
async fn system_settings_defaults_preserve_existing_behavior(app: Application) -> laravel::Result<()> {
    let settings = SystemSetting::current().await?;

    assert_eq!(settings.effective_app_name(), "Compasify");
    assert!(settings.logo_light_url().is_none());
    assert!(settings.logo_dark_url().is_none());
    assert!(settings.logo_mark_url().is_none());
    assert!(settings.favicon_url().is_none());
    assert!(settings.brand_accent_color.is_none());
    assert!(settings.show_powered_by);
    assert_eq!(settings.normalized_default_locale(), "en");
    assert_eq!(settings.normalized_default_theme(), "system");
    assert_eq!(settings.normalized_default_ui_density(), "comfortable");
    assert_eq!(settings.normalized_default_timezone(), "UTC");
    assert_eq!(settings.normalized_default_week_start(), "monday");
    assert!(!settings.announcement_enabled);
    assert!(!settings.allow_public_registration);
    assert!(settings.allowed_signup_domains.is_empty());
    assert!(settings.allow_password_login);
    assert!(!settings.maintenance_mode);
    assert_eq!(settings.mail_driver, "env");

    // Non-super-admin cannot access or mutate system settings
    let user = User::factory().create().await?;
    app.get("/admin/system-settings")
        .acting_as(&user)
        .await
        .assert_forbidden();
    app.patch("/admin/system-settings")
        .acting_as(&user)
        .json(json!({ "app_name": "Hacked" }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn super_admin_can_customize_branding_and_upload_logos(app: Application) -> laravel::Result<()> {
    let admin = create_super_admin("brand-admin@example.com").await?;

    // Invalid hex accent color is rejected
    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({ "brand_accent_color": "not-a-color" }))
        .await
        .assert_unprocessable();

    // Update branding identity fields
    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({
            "app_name": "Acme Workspace",
            "app_tagline": "Internal delivery platform",
            "brand_accent_color": "#4F46E5",
            "login_welcome_message": "Use your @acme.io account.",
            "show_powered_by": false,
        }))
        .await
        .assert_redirect_to("/admin/system-settings");

    let login = app.get("/login").await;
    login.assert_ok();
    login
        .assert_inertia()
        .equals("appName", "Acme Workspace")
        .equals("systemBranding.appName", "Acme Workspace")
        .equals("systemBranding.tagline", "Internal delivery platform")
        .equals("systemBranding.brandAccentColor", "#4F46E5")
        .equals("systemBranding.loginWelcomeMessage", "Use your @acme.io account.")
        .equals("systemBranding.showPoweredBy", false);

    // Unsafe SVG is rejected
    let evil_svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
    app.post("/admin/system-settings/branding-assets/logo-light")
        .acting_as(&admin)
        .attach(
            "file",
            Attachment::from_data(evil_svg.to_vec(), "evil.svg").mime("image/svg+xml"),
        )
        .await
        .assert_invalid(&["logo"]);

    // Upload valid PNG light logo + safe SVG favicon
    app.post("/admin/system-settings/branding-assets/logo-light")
        .acting_as(&admin)
        .attach("file", Attachment::fake_image("logo-light.png", 128, 32))
        .await
        .assert_redirect();

    let safe_svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="7" fill="#4F46E5"/></svg>"##;
    app.post("/admin/system-settings/branding-assets/favicon")
        .acting_as(&admin)
        .attach(
            "file",
            Attachment::from_data(safe_svg.to_vec(), "favicon.svg").mime("image/svg+xml"),
        )
        .await
        .assert_redirect();

    let updated = SystemSetting::current().await?;
    assert!(updated.logo_light_url().is_some());
    assert!(updated.favicon_url().is_some());

    // Public branding assets are served without authentication
    app.get("/system/branding/logo-light").await.assert_ok();
    app.get("/system/branding/favicon").await.assert_ok();
    app.get("/system/branding/logo-dark").await.assert_not_found();

    // Resetting logo deletes file and returns 404
    app.delete("/admin/system-settings/branding-assets/logo-light")
        .acting_as(&admin)
        .await
        .assert_redirect();
    app.get("/system/branding/logo-light").await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn defaults_announcements_and_custom_links_propagate_to_ui_and_new_users(
    app: Application,
) -> laravel::Result<()> {
    let admin = create_super_admin("defaults-admin@example.com").await?;

    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({
            "allow_public_registration": true,
            "default_locale": "vi",
            "default_theme": "dark",
            "default_ui_density": "compact",
            "default_timezone": "Asia/Ho_Chi_Minh",
            "default_week_start": "sunday",
            "announcement_enabled": true,
            "announcement_level": "warning",
            "announcement_message": "Scheduled maintenance tonight at 23:00.",
            "announcement_link_url": "https://status.acme.io",
            "announcement_link_label": "Status page",
            "announcement_dismissible": false,
            "guides_url": "https://wiki.acme.io",
            "support_url": "https://help.acme.io",
            "support_email": "it@acme.io",
            "terms_url": "https://acme.io/terms",
            "privacy_url": "https://acme.io/privacy",
        }))
        .await
        .assert_redirect_to("/admin/system-settings");

    let guest_login = app.get("/login").await;
    guest_login.assert_ok();
    guest_login
        .assert_inertia()
        .equals("locale", "vi")
        .equals("theme", "dark")
        .equals("uiDensity", "compact")
        .equals("guidesUrl", "https://wiki.acme.io")
        .equals("systemBranding.defaultTimezone", "Asia/Ho_Chi_Minh")
        .equals("systemBranding.defaultWeekStart", "sunday")
        .equals("systemBranding.supportUrl", "https://help.acme.io")
        .equals("systemBranding.supportEmail", "it@acme.io")
        .equals("systemAnnouncement.enabled", true)
        .equals("systemAnnouncement.level", "warning")
        .equals("systemAnnouncement.message", "Scheduled maintenance tonight at 23:00.")
        .equals("systemAnnouncement.dismissible", false);

    // Newly registered user inherits default timezone, theme, density, and locale
    app.post("/register")
        .json(json!({
            "name": "New Member",
            "email": "member-defaults@acme.io",
            "password": "Password123!",
            "password_confirmation": "Password123!",
        }))
        .await
        .assert_redirect();

    let created = User::first_where(User::email.eq("member-defaults@acme.io"))
        .await?
        .expect("registered user should exist");
    assert_eq!(created.locale, "vi");
    assert_eq!(created.theme, "dark");
    assert_eq!(created.ui_density, "compact");
    assert_eq!(created.timezone, "Asia/Ho_Chi_Minh");

    Ok(())
}

#[laravel::test]
async fn registration_domains_password_policy_and_maintenance_mode_are_enforced(
    app: Application,
) -> laravel::Result<()> {
    let admin = create_super_admin("policy-admin@acme.io").await?;
    let member = User::factory().create().await?;

    // 1. Restrict signup domains
    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({
            "allow_public_registration": true,
            "allowed_signup_domains": ["@acme.io", "subsidiary.vn"],
        }))
        .await
        .assert_redirect();

    app.post("/register")
        .json(json!({
            "name": "Blocked User",
            "email": "blocked@gmail.com",
            "password": "Password123!",
            "password_confirmation": "Password123!",
        }))
        .await
        .assert_unprocessable();

    app.post("/register")
        .json(json!({
            "name": "Allowed User",
            "email": "allowed@acme.io",
            "password": "Password123!",
            "password_confirmation": "Password123!",
        }))
        .await
        .assert_redirect();

    // 2. Disable public registration
    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({
            "allow_public_registration": false,
        }))
        .await
        .assert_redirect();

    let reg_page = app.get("/register").await;
    reg_page.assert_ok();
    reg_page.assert_inertia().equals("registrationOpen", false);

    app.post("/register")
        .json(json!({
            "name": "Closed User",
            "email": "closed@acme.io",
            "password": "Password123!",
            "password_confirmation": "Password123!",
        }))
        .await
        .assert_forbidden();

    // 3. Disable password login: regular users blocked, super-admin break-glass allowed
    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({
            "allow_password_login": false,
        }))
        .await
        .assert_redirect();

    app.post("/login")
        .json(json!({
            "email": member.email,
            "password": "password",
        }))
        .await
        .assert_unprocessable();

    app.post("/login")
        .json(json!({
            "email": admin.email,
            "password": "password",
        }))
        .await
        .assert_redirect();

    // 4. Maintenance mode: regular users & guests get 503 Maintenance, super-admin & /login bypass
    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({
            "maintenance_mode": true,
            "maintenance_message": "Upgrading database schema.",
        }))
        .await
        .assert_redirect();

    let blocked = app.get("/your-work").acting_as(&member).await;
    blocked.assert_status(503);
    blocked
        .assert_inertia()
        .component("Maintenance")
        .equals("maintenanceMessage", "Upgrading database schema.");

    app.get("/your-work")
        .acting_as(&member)
        .header("accept", "application/json")
        .await
        .assert_status(503);

    // /login and /up remain reachable for break-glass admin access & healthchecks
    app.get("/login").await.assert_ok();
    app.get("/up").await.assert_ok();

    // Super-admin retains full access
    app.get("/admin/system-settings").acting_as(&admin).await.assert_ok();

    Ok(())
}

#[test]
fn brand_mark_travels_inside_the_email() {
    let mime = "From: a@example.com\r\nContent-Type: multipart/alternative;\r\n boundary=\"alt\"\r\nSubject: Hi\r\n\r\n--alt\r\n\r\nHello\r\n--alt--\r\n";
    let sent = String::from_utf8(app::services::system_mail::embed_brand_mark(mime.as_bytes(), "1")).unwrap();
    let (headers, body) = sent.split_once("\r\n\r\n").unwrap();

    assert_eq!(
        headers,
        "From: a@example.com\r\nSubject: Hi\r\nContent-Type: multipart/related; boundary=\"related-1\""
    );
    assert!(body.starts_with(
        "--related-1\r\nContent-Type: multipart/alternative;\r\n boundary=\"alt\"\r\n\r\n--alt\r\n\r\nHello\r\n--alt--\r\n"
    ));
    assert!(body.contains("Content-ID: <compasify-mark>\r\n"));
    assert!(body.ends_with("--related-1--\r\n"));
}

#[laravel::test]
async fn super_admin_can_configure_outbound_mail_and_send_test_email(app: Application) -> laravel::Result<()> {
    let admin = create_super_admin("mail-admin@acme.io").await?;
    let mail_fake = mail::fake();

    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({
            "app_name": "Acme Tracker",
            "mail_driver": "smtp",
            "mail_from_address": "noreply@acme.io",
            "mail_from_name": "Acme Tracker Mailer",
            "mail_smtp_host": "smtp.acme.io",
            "mail_smtp_port": 587,
            "mail_smtp_username": "mailer@acme.io",
            "mail_smtp_password": "super-secret-smtp-password",
            "mail_smtp_encryption": "starttls",
        }))
        .await
        .assert_redirect_to("/admin/system-settings");

    let saved = SystemSetting::current().await?;
    assert_eq!(saved.mail_driver, "smtp");
    assert_eq!(saved.mail_from_address.as_deref(), Some("noreply@acme.io"));
    assert_eq!(saved.mail_smtp_host.as_deref(), Some("smtp.acme.io"));
    assert_eq!(saved.mail_smtp_port, 587);
    assert!(saved.mail_smtp_password_encrypted.is_some());
    assert_ne!(
        saved.mail_smtp_password_encrypted.as_deref(),
        Some("super-secret-smtp-password"),
        "SMTP password must be encrypted at rest"
    );

    // Send test email
    app.post("/admin/system-settings/test-mail")
        .acting_as(&admin)
        .json(json!({ "to": "ops@acme.io" }))
        .await
        .assert_redirect();

    mail_fake.assert_sent_where::<SystemTestMail>(|sent| {
        // A renamed installation is not branded as Compasify.
        sent.html().is_some_and(|html| !html.contains("cid:compasify-mark"))
    });
    mail_fake.assert_sent_where::<SystemTestMail>(|sent| {
        sent.has_to("ops@acme.io")
            && sent.subject() == "Test email from Acme Tracker"
            && sent.mailable().driver == "smtp"
    });

    Ok(())
}

#[laravel::test]
async fn saved_storage_settings_win_over_the_environment(app: Application) -> laravel::Result<()> {
    let admin = create_super_admin("storage-admin@example.com").await?;
    let env = || {
        StorageEnvironment::from_lookup(|key| {
            let value = match key {
                "FILESYSTEM_DISK" => "s3",
                "AWS_BUCKET" => "env-bucket",
                "AWS_DEFAULT_REGION" => "ap-southeast-1",
                _ => return None,
            };
            Some(value.to_owned())
        })
    };

    let untouched = SystemSetting::current().await?;
    let in_use = merge_settings(Some(&untouched), env());
    assert_eq!(in_use.driver, StorageDriver::S3);
    assert_eq!(in_use.s3_bucket.as_deref(), Some("env-bucket"));
    assert_eq!(in_use.s3_region, "ap-southeast-1");

    app.get("/admin/system-settings")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("storageSettings.storage_driver", json!(null))
        .equals("storageSettings.s3_region", json!(null))
        .has("storageSettings.env.storage_driver");

    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({ "storage_driver": "local", "s3_region": "eu-west-1" }))
        .await
        .assert_redirect();
    let in_use = merge_settings(Some(&SystemSetting::current().await?), env());
    assert_eq!(in_use.driver, StorageDriver::Local);
    assert_eq!(in_use.s3_region, "eu-west-1");

    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(json!({ "storage_driver": null, "s3_region": null }))
        .await
        .assert_redirect();
    let in_use = merge_settings(Some(&SystemSetting::current().await?), env());
    assert_eq!(in_use.driver, StorageDriver::S3);
    assert_eq!(in_use.s3_region, "ap-southeast-1");

    Ok(())
}
