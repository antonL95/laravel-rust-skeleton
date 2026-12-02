use app::actions::auth::GOOGLE_CONFIRMATION;
use app::models::{Passkey, User};
use laravel::auth::social::{self, Provider};
use laravel::db::{self, col};
use laravel::model::{create, update};
use laravel::testing::prelude::*;

fn app_with_google() -> Application {
    app::testing::configure()
        .with_envs([("GOOGLE_CLIENT_ID", "client"), ("GOOGLE_CLIENT_SECRET", "secret")])
        .create()
}

fn app_with_google_and_database_sessions() -> Application {
    app::testing::configure()
        .with_envs([
            ("GOOGLE_CLIENT_ID", "client"),
            ("GOOGLE_CLIENT_SECRET", "secret"),
            ("SESSION_DRIVER", "database"),
        ])
        .create()
}

fn app_with_blank_google() -> Application {
    app::testing::configure()
        .with_envs([("GOOGLE_CLIENT_ID", ""), ("GOOGLE_CLIENT_SECRET", "")])
        .create()
}

async fn google_only_user() -> laravel::Result<User> {
    create!(User {
        name: "Google Only",
        email: "google@example.com",
        email_verified_at: laravel::now(),
        provider: Provider::GOOGLE,
        provider_id: "google-123",
    })
    .await
}

fn google_profile(user: &User, auth_time: i64) -> social::FakeUser {
    social::User::fake(user.provider_id.as_deref().unwrap_or_default())
        .verified_email(&user.email)
        .raw(json!({ "auth_time": auth_time }))
}

fn now() -> i64 {
    laravel::now().timestamp().as_second()
}

#[laravel::test]
async fn new_users_can_sign_up_with_google(app: Application) -> laravel::Result<()> {
    let social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-123")
            .name("Taylor Otwell")
            .verified_email("Taylor@Example.com"),
    );

    app.get("/auth/google/redirect").await.assert_redirect();

    social.assert_redirected(Provider::GOOGLE);

    let response = app.get("/auth/google/callback").await;

    response.assert_redirect_to("/dashboard");

    app.get("/dashboard").with_cookies_from(&response).await.assert_ok();

    let user = User::first_where(User::provider_id.eq("google-123"))
        .await?
        .expect("user exists");

    assert_eq!(user.email, "taylor@example.com");
    assert_eq!(user.name, "Taylor Otwell");
    assert!(user.email_verified_at.is_some());
    assert!(!user.has_password());
    assert!(user.has_google());

    Ok(())
}

#[laravel::test]
async fn returning_users_are_found_by_provider_id_not_email(app: Application) -> laravel::Result<()> {
    let user = User::factory().google("google-123").create().await?;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-123").verified_email("renamed@example.com"),
    );

    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    app.assert_database_count("users", 1).await;

    let user = User::find_or_fail(user.id).await?;

    assert_ne!(user.email, "renamed@example.com");

    Ok(())
}

#[laravel::test]
async fn verified_accounts_are_linked_by_verified_email(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-123").verified_email(&user.email),
    );

    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    let user = User::find_or_fail(user.id).await?;

    assert_eq!(user.provider_id.as_deref(), Some("google-123"));
    assert!(user.has_password());

    Ok(())
}

#[laravel::test]
async fn claiming_an_unverified_account_clears_its_credentials(app: Application) -> laravel::Result<()> {
    let mut user = create!(User::factory().unverified() {
        pending_email: "attacker@example.com",
    })
    .await?;

    let attacker_session = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    app.get("/dashboard")
        .with_cookies_from(&attacker_session)
        .await
        .assert_redirect_to("/verify-email");

    update!(user {
        two_factor_secret: "JBSWY3DPEHPK3PXP",
        two_factor_recovery_codes: vec!["abc-def".to_owned()],
        two_factor_confirmed_at: laravel::now(),
        two_factor_last_used_step: 7_i64,
    })
    .await?;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-123").verified_email(&user.email),
    );

    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    let claimed = User::find_or_fail(user.id).await?;

    assert!(claimed.two_factor_secret.is_none());
    assert!(claimed.two_factor_recovery_codes.is_none());
    assert!(claimed.two_factor_confirmed_at.is_none());
    assert!(claimed.two_factor_last_used_step.is_none());
    assert!(claimed.password.is_none());
    assert!(claimed.pending_email.is_none());
    assert!(claimed.email_verified_at.is_some());
    assert_eq!(claimed.provider_id.as_deref(), Some("google-123"));

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_guest();

    app.get("/verify-email")
        .with_cookies_from(&attacker_session)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn accounts_linked_to_a_different_google_account_are_refused(app: Application) -> laravel::Result<()> {
    let user = User::factory().google("google-original").create().await?;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-other").verified_email(&user.email),
    );

    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    let user = User::find_or_fail(user.id).await?;

    assert_eq!(user.provider_id.as_deref(), Some("google-original"));

    Ok(())
}

#[laravel::test]
async fn unverified_google_emails_are_refused(app: Application) {
    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-123").unverified_email("someone@example.com"),
    );

    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    app.assert_database_empty("users").await;
}

#[laravel::test]
async fn cancelling_on_googles_consent_screen_returns_to_login(app: Application) {
    let _social = social::fake().denied(Provider::GOOGLE);

    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("/login")
        .assert_guest();
}

#[laravel::test]
async fn only_google_is_offered(app: Application) {
    let _social = social::fake();

    app.get("/auth/github/redirect").await.assert_not_found();
    app.get("/auth/github/callback").await.assert_not_found();
}

#[laravel::test]
async fn authenticated_users_skip_the_google_redirect(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/auth/google/redirect")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard");
    app.get("/auth/google/callback")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard");

    Ok(())
}

#[laravel::test(app = app_with_google)]
async fn google_users_confirm_their_identity_with_a_fresh_google_login(app: Application) -> laravel::Result<()> {
    let user = google_only_user().await?;

    let _social = social::fake().with(Provider::GOOGLE, google_profile(&user, now()));

    let session = app.get("/auth/google/callback").await;

    session.assert_authenticated_as(&user);

    app.get("/confirm-password")
        .with_cookies_from(&session)
        .await
        .assert_inertia()
        .equals("hasPassword", false)
        .equals("googleEnabled", true);

    let redirected = app
        .get("/confirm-auth/google/redirect")
        .with_cookies_from(&session)
        .await;

    redirected.assert_redirect();

    let confirmed = app.get("/auth/google/callback").with_cookies_from(&redirected).await;

    confirmed
        .assert_redirect_to("/dashboard")
        .assert_session_present("auth.confirmed_at")
        .assert_session_missing(GOOGLE_CONFIRMATION);

    app.get("/auth/google/callback")
        .with_cookies_from(&redirected)
        .with_cookies_from(&confirmed)
        .await
        .assert_redirect_to("/dashboard");

    Ok(())
}

#[laravel::test(app = app_with_google)]
async fn a_stale_or_missing_google_sign_in_time_does_not_confirm(app: Application) -> laravel::Result<()> {
    let user = google_only_user().await?;

    for raw in [json!({ "auth_time": now() - 16 * 60 }), json!({}), json!(null)] {
        let _social = social::fake().with(
            Provider::GOOGLE,
            social::User::fake("google-123").verified_email(&user.email).raw(raw),
        );

        let redirected = app.get("/confirm-auth/google/redirect").acting_as(&user).await;

        redirected.assert_redirect();

        app.get("/auth/google/callback")
            .with_cookies_from(&redirected)
            .acting_as(&user)
            .await
            .assert_redirect_to("/confirm-password")
            .assert_session_has("status", "Google did not confirm a recent sign in. Please try again.")
            .assert_session_missing("auth.confirmed_at");
    }

    Ok(())
}

#[laravel::test(app = app_with_google)]
async fn confirming_with_another_google_account_is_refused(app: Application) -> laravel::Result<()> {
    let user = google_only_user().await?;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-someone-else")
            .verified_email("else@example.com")
            .raw(json!({ "auth_time": now() })),
    );

    let redirected = app.get("/confirm-auth/google/redirect").acting_as(&user).await;

    redirected.assert_redirect();

    app.get("/auth/google/callback")
        .with_cookies_from(&redirected)
        .acting_as(&user)
        .await
        .assert_redirect_to("/confirm-password")
        .assert_session_has("status", "Please confirm with the Google account linked to this user.")
        .assert_session_missing("auth.confirmed_at");

    Ok(())
}

#[laravel::test(app = app_with_google)]
async fn cancelling_at_google_during_confirmation_returns_to_the_confirm_page(app: Application) -> laravel::Result<()> {
    let user = google_only_user().await?;

    let _social = social::fake().denied(Provider::GOOGLE);

    let redirected = app.get("/confirm-auth/google/redirect").acting_as(&user).await;

    redirected.assert_redirect();

    app.get("/auth/google/callback")
        .with_cookies_from(&redirected)
        .acting_as(&user)
        .await
        .assert_redirect_to("/confirm-password")
        .assert_session_missing("auth.confirmed_at");

    Ok(())
}

#[laravel::test(app = app_with_google)]
async fn a_pending_google_confirmation_does_not_survive_logout(app: Application) -> laravel::Result<()> {
    let user = google_only_user().await?;
    let other = User::factory().create().await?;

    let _social = social::fake().with(Provider::GOOGLE, google_profile(&user, now()));

    let session = app.get("/auth/google/callback").await;
    let redirected = app
        .get("/confirm-auth/google/redirect")
        .with_cookies_from(&session)
        .await;

    let logout = app
        .post("/logout")
        .with_cookies_from(&session)
        .with_cookies_from(&redirected)
        .await;

    let relogged = app
        .post("/login")
        .with_cookies_from(&logout)
        .form([("email", other.email.as_str()), ("password", "password")])
        .await;

    relogged.assert_authenticated_as(&other);

    app.get("/auth/google/callback")
        .with_cookies_from(&logout)
        .with_cookies_from(&relogged)
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_missing("auth.confirmed_at");

    Ok(())
}

#[laravel::test(app = app_with_google)]
async fn users_with_a_password_cannot_confirm_with_google(app: Application) -> laravel::Result<()> {
    let user = User::factory().google("google-123").create().await?;

    let _social = social::fake();

    app.get("/confirm-auth/google/redirect")
        .acting_as(&user)
        .await
        .assert_not_found();

    app.get("/confirm-password")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("hasPassword", true)
        .equals("googleEnabled", false);

    Ok(())
}

#[laravel::test(app = app_with_google)]
async fn password_only_users_cannot_confirm_with_google(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let _social = social::fake();

    app.get("/confirm-auth/google/redirect")
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn google_confirmation_requires_authentication(app: Application) {
    app.get("/confirm-auth/google/redirect")
        .await
        .assert_redirect_to("/login");
}

#[laravel::test(app = app_with_google)]
async fn the_google_button_shows_when_credentials_are_set(app: Application) {
    app.get("/login").await.assert_inertia().equals("googleEnabled", true);
}

#[laravel::test(app = app_with_blank_google)]
async fn blank_google_credentials_hide_the_google_button(app: Application) {
    app.get("/login").await.assert_inertia().equals("googleEnabled", false);
}

#[laravel::test(app = app_with_google)]
async fn the_real_callback_rejects_a_missing_or_forged_state(app: Application) {
    app.get("/auth/google/callback").await.assert_forbidden().assert_guest();

    app.get("/auth/google/callback?code=abc&state=forged")
        .await
        .assert_forbidden()
        .assert_guest();

    let redirected = app.get("/auth/google/redirect").await;

    redirected.assert_redirect();

    app.get("/auth/google/callback?code=abc&state=forged")
        .with_cookies_from(&redirected)
        .await
        .assert_forbidden()
        .assert_guest();

    app.assert_database_empty("users").await;
}

#[laravel::test(app = app_with_google_and_database_sessions)]
async fn claiming_an_unverified_account_deletes_its_stored_sessions(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_authenticated_as(&user);

    let stored = db::table("sessions").filter(col("user_id").eq(user.id)).count().await?;

    assert_eq!(stored, 1);

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-123").verified_email(&user.email),
    );

    app.get("/auth/google/callback").await.assert_redirect_to("/dashboard");

    let stored = db::table("sessions").filter(col("user_id").eq(user.id)).count().await?;

    assert_eq!(stored, 1);

    Ok(())
}

#[laravel::test]
async fn claiming_an_unverified_account_ends_remembered_logins(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    let remembered = app
        .post("/login")
        .form([
            ("email", user.email.as_str()),
            ("password", "password"),
            ("remember", "on"),
        ])
        .await;

    app.travel(3.hours());

    app.get("/verify-email")
        .with_cookies_from(&remembered)
        .await
        .assert_ok();

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-123").verified_email(&user.email),
    );

    app.get("/auth/google/callback").await.assert_redirect_to("/dashboard");

    app.get("/verify-email")
        .with_cookies_from(&remembered)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn claiming_an_unverified_account_deletes_its_passkeys(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;
    let bystander = User::factory().create().await?;

    Passkey::factory().count(2).for_(Passkey::user, &user).create().await?;
    Passkey::factory().for_(Passkey::user, &bystander).create().await?;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-123").verified_email(&user.email),
    );

    app.get("/auth/google/callback")
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    let remaining = Passkey::query().filter(Passkey::user_id.eq(user.id)).count().await?;

    assert_eq!(remaining, 0);

    let untouched = Passkey::query()
        .filter(Passkey::user_id.eq(bystander.id))
        .count()
        .await?;

    assert_eq!(untouched, 1);

    Ok(())
}
