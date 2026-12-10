use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn smart_root_routes_by_setup_and_auth_state(app: Application) -> laravel::Result<()> {
    // 1. Empty DB -> / redirects to /setup, /setup renders Setup/Wizard
    app.get("/").await.assert_redirect_to("/setup");
    let setup = app.get("/setup").await;
    setup.assert_ok();
    assert_eq!(setup.assert_inertia().page().component, "Setup/Wizard");

    // 2. Initialized DB (guest) -> / redirects to /login
    let user = User::factory().create().await?;
    app.get("/").await.assert_redirect_to("/login");
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/Login");

    // 3. Authenticated -> / redirects to /your-work
    app.get("/").acting_as(&user).await.assert_redirect_to("/your-work");
    app.get("/your-work")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("YourWork/Index");

    Ok(())
}
