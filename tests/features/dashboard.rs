use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_are_redirected_to_login(app: Application) {
    app.get("/dashboard").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn unverified_users_are_redirected_to_the_verification_notice(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");

    Ok(())
}

#[laravel::test]
async fn verified_users_see_the_dashboard(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("auth.user.id", user.id)
        .equals("auth.user.email", user.email.as_str())
        .equals("auth.user.has_password", true)
        .equals("auth.user.has_google", false)
        .missing("auth.user.password")
        .missing("auth.user.remember_token");

    Ok(())
}

#[laravel::test]
async fn guests_share_no_user(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Welcome")
        .missing("auth.user.id");
}

#[laravel::test]
async fn the_intended_page_is_restored_after_login(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let bounced = app.get("/dashboard").await;

    bounced.assert_redirect_to("/login");

    app.post("/login")
        .with_cookies_from(&bounced)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_contains("/dashboard");

    Ok(())
}
