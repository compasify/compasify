use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_login_and_home_pages_render(app: Application) -> laravel::Result<()> {
    app.get("/").await.assert_redirect_to("/login");
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/Login");

    let user = User::factory().create().await?;
    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("YourWork/Index");

    Ok(())
}
