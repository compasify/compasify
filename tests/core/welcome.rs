use app::actions::organizations::bootstrap::create_organization_with_defaults;
use app::models::{SystemSetting, User};
use laravel::model::update;
use laravel::testing::prelude::*;

#[laravel::test]
async fn smart_root_routes_by_setup_and_auth_state(app: Application) -> laravel::Result<()> {
    // 1. Empty DB -> / and /home redirect to /setup, /setup renders Setup/Wizard
    app.get("/").await.assert_redirect_to("/setup");
    app.get("/home").await.assert_redirect_to("/setup");
    let setup = app.get("/setup").await;
    setup.assert_ok();
    assert_eq!(setup.assert_inertia().page().component, "Setup/Wizard");

    // 2. Initialized DB (guest, public home page enabled by default) -> / renders Home/Index
    let user = User::factory().create().await?;
    let home = app.get("/").await;
    home.assert_ok();
    let home_page = home.assert_inertia();
    assert_eq!(home_page.page().component, "Home/Index");
    assert!(
        home_page.page().props["guidesUrl"]
            .as_str()
            .is_some_and(|url| url.starts_with("http"))
    );

    // 3. Authenticated -> / redirects to /your-work, which needs an organization; /home still renders Home/Index
    app.get("/").acting_as(&user).await.assert_redirect_to("/your-work");
    app.get("/your-work")
        .acting_as(&user)
        .await
        .assert_redirect_to("/organizations/settings");
    create_organization_with_defaults(&user, "Smart Root Org", None).await?;
    app.get("/your-work")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("YourWork/Index");
    app.get("/home")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Home/Index");

    // 4. When super-admin disables public home page -> guest / redirects to /login
    let mut settings = SystemSetting::current().await?;
    update!(settings {
        show_public_home_page: false,
    })
    .await?;

    app.get("/").await.assert_redirect_to("/login");
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/Login");

    Ok(())
}

#[laravel::test]
async fn super_admin_can_toggle_public_home_page_setting(app: Application) -> laravel::Result<()> {
    let mut admin = User::factory().create().await?;
    update!(admin { is_super_admin: true }).await?;

    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(serde_json::json!({
            "show_public_home_page": false,
        }))
        .await
        .assert_redirect_to("/admin/system-settings");

    assert!(!SystemSetting::current().await?.show_public_home_page);
    app.get("/").await.assert_redirect_to("/login");

    app.patch("/admin/system-settings")
        .acting_as(&admin)
        .json(serde_json::json!({
            "show_public_home_page": true,
        }))
        .await
        .assert_redirect_to("/admin/system-settings");

    assert!(SystemSetting::current().await?.show_public_home_page);
    app.get("/").await.assert_ok().assert_inertia().component("Home/Index");

    Ok(())
}
