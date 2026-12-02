use app::http::middleware::{STANDARD_CONFIRMATION_MINUTES, STRICT_CONFIRMATION_MINUTES, require_recent_confirmation};
use app::models::User;
use laravel::auth::{ResetPasswordEmail, VerificationEmail};
use laravel::mail;
use laravel::model::create;
use laravel::prelude::*;
use laravel::testing::prelude::*;

fn app_with_confirmed_route() -> Application {
    app::testing::configure()
        .with_routing(|routing, _| {
            routing.web(|route| {
                route
                    .get("/secure", async || "secure")
                    .middleware(require_recent_confirmation(STANDARD_CONFIRMATION_MINUTES));

                route
                    .get("/strict", async || "strict")
                    .middleware(require_recent_confirmation(STRICT_CONFIRMATION_MINUTES));
            });
        })
        .create()
}

async fn sign_in(app: &Application, user: &User) -> laravel::testing::TestResponse {
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
}

#[laravel::test]
async fn users_can_register_and_receive_a_verification_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    app.post("/register")
        .form([
            ("name", "Taylor Otwell"),
            ("email", "Taylor@Example.com"),
            ("password", "secret-password"),
            ("password_confirmation", "secret-password"),
        ])
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated();

    let user = User::first_where(User::email.eq("taylor@example.com"))
        .await?
        .expect("user exists");

    assert!(user.email_verified_at.is_none());
    assert!(user.has_password());

    let emails = mail.queued::<VerificationEmail>();

    assert_eq!(emails.len(), 1);

    Ok(())
}

#[laravel::test]
async fn registration_rejects_taken_emails_regardless_of_case(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/register")
        .from("/register")
        .form([
            ("name", "Someone"),
            ("email", user.email.to_uppercase().as_str()),
            ("password", "secret-password"),
            ("password_confirmation", "secret-password"),
        ])
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    app.assert_database_count("users", 1).await;

    Ok(())
}

#[laravel::test]
async fn registration_requires_a_confirmed_password(app: Application) {
    app.post("/register")
        .from("/register")
        .form([
            ("name", "Someone"),
            ("email", "someone@example.com"),
            ("password", "secret-password"),
            ("password_confirmation", "different-password"),
        ])
        .await
        .assert_invalid(&["password"])
        .assert_guest();

    app.assert_database_empty("users").await;
}

#[laravel::test]
async fn registration_is_throttled(app: Application) {
    for _ in 0..5 {
        app.post("/register")
            .form([("name", "")])
            .await
            .assert_invalid(&["name"]);
    }

    app.post("/register")
        .form([("name", "")])
        .await
        .assert_too_many_requests();
}

#[laravel::test]
async fn users_can_log_in_with_any_email_casing(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/login")
        .form([("email", user.email.to_uppercase().as_str()), ("password", "password")])
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn logging_in_with_a_wrong_password_fails(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/login")
        .from("/login")
        .form([("email", user.email.as_str()), ("password", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn users_without_a_password_cannot_log_in_with_one(app: Application) -> laravel::Result<()> {
    let user = create!(User {
        name: "Google Only",
        email: "google@example.com",
        email_verified_at: laravel::now(),
    })
    .await?;

    app.post("/login")
        .from("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_invalid(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn only_failed_logins_count_toward_the_limit(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for _ in 0..8 {
        sign_in(&app, &user).await.assert_redirect_to("/dashboard");
    }

    for _ in 0..5 {
        app.post("/login")
            .form([("email", user.email.as_str()), ("password", "wrong")])
            .await
            .assert_invalid(&["email"]);
    }

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "wrong")])
        .await
        .assert_too_many_requests();

    sign_in(&app, &user).await.assert_too_many_requests();

    app.travel(2.minutes());

    sign_in(&app, &user).await.assert_redirect_to("/dashboard");

    Ok(())
}

#[laravel::test]
async fn a_successful_login_clears_failed_attempts(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for _ in 0..4 {
        app.post("/login")
            .form([("email", user.email.as_str()), ("password", "wrong")])
            .await
            .assert_invalid(&["email"]);
    }

    sign_in(&app, &user).await.assert_redirect_to("/dashboard");

    for _ in 0..4 {
        app.post("/login")
            .form([("email", user.email.as_str()), ("password", "wrong")])
            .await
            .assert_invalid(&["email"]);
    }

    Ok(())
}

#[laravel::test]
async fn users_can_log_out(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let response = sign_in(&app, &user).await;

    app.get("/dashboard").with_cookies_from(&response).await.assert_ok();

    let logout = app.post("/logout").with_cookies_from(&response).await;

    logout.assert_redirect_to("/");

    app.get("/dashboard")
        .with_cookies_from(&response)
        .with_cookies_from(&logout)
        .await
        .assert_redirect_to("/login");

    app.get("/dashboard")
        .with_cookies_from(&response)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn guest_pages_redirect_authenticated_users(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for path in ["/login", "/register", "/forgot-password"] {
        app.get(path).acting_as(&user).await.assert_redirect_to("/dashboard");
    }

    Ok(())
}

#[laravel::test]
async fn login_and_register_pages_render(app: Application) {
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/Login");
    app.get("/register")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/Register");
    app.get("/forgot-password")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/ForgotPassword");
}

#[laravel::test]
async fn password_reset_links_are_emailed_without_revealing_accounts(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .from("/forgot-password")
        .form([("email", user.email.to_uppercase().as_str())])
        .await
        .assert_redirect_back()
        .assert_session_has("status", "If that email has an account, we've sent it a reset link.");

    assert_eq!(mail.queued::<ResetPasswordEmail>().len(), 1);

    app.post("/forgot-password")
        .from("/forgot-password")
        .form([("email", "nobody@example.com")])
        .await
        .assert_redirect_back()
        .assert_session_has("status", "If that email has an account, we've sent it a reset link.");

    assert_eq!(mail.queued::<ResetPasswordEmail>().len(), 1);

    Ok(())
}

#[laravel::test]
async fn resetting_a_password_does_not_log_the_user_in(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await;

    let emails = mail.queued::<ResetPasswordEmail>();
    let token = emails[0].mailable().token.clone();

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.to_uppercase().as_str()),
            ("password", "brand-new-password"),
            ("password_confirmation", "brand-new-password"),
        ])
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_guest();

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "brand-new-password")])
        .await
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn reset_tokens_are_single_use(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await;

    let token = mail.queued::<ResetPasswordEmail>()[0].mailable().token.clone();

    let form = [
        ("token", token.as_str()),
        ("email", user.email.as_str()),
        ("password", "brand-new-password"),
        ("password_confirmation", "brand-new-password"),
    ];

    app.post("/reset-password")
        .form(form)
        .await
        .assert_redirect_to("/login");

    app.post("/reset-password")
        .from("/reset-password")
        .form(form)
        .await
        .assert_invalid(&["email"]);

    Ok(())
}

#[laravel::test]
async fn the_reset_page_receives_the_token_and_email(app: Application) {
    app.get("/reset-password/abc123?email=taylor%40example.com")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/ResetPassword")
        .equals("token", "abc123")
        .equals("email", "taylor@example.com");
}

#[laravel::test]
async fn unverified_users_are_sent_to_the_verification_notice(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.get("/dashboard")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");

    app.get("/verify-email")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/VerifyEmail");

    Ok(())
}

#[laravel::test]
async fn users_can_verify_their_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.post("/verify-email")
        .acting_as(&user)
        .await
        .assert_redirect()
        .assert_session_has("status", "verification-link-sent");

    let emails = mail.queued::<VerificationEmail>();
    let link = emails[0].mailable().url.clone();

    app.get(&link).acting_as(&user).await.assert_redirect_to("/dashboard");

    let user = User::find_or_fail(user.id).await?;

    assert!(user.email_verified_at.is_some());

    Ok(())
}

#[laravel::test]
async fn verification_links_belonging_to_someone_else_are_refused(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;
    let other = User::factory().unverified().create().await?;

    app.post("/verify-email").acting_as(&user).await;

    let link = mail.queued::<VerificationEmail>()[0].mailable().url.clone();

    app.get(&link)
        .acting_as(&other)
        .await
        .assert_redirect_to("/verify-email")
        .assert_session_has(
            "status",
            "That verification link has expired or is invalid. Please request a new one.",
        );

    let other = User::find_or_fail(other.id).await?;

    assert!(other.email_verified_at.is_none());

    Ok(())
}

#[laravel::test]
async fn verified_users_are_not_sent_another_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/verify-email")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard");

    assert!(mail.queued::<VerificationEmail>().is_empty());

    Ok(())
}

#[laravel::test]
async fn the_correct_password_confirms_an_identity(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let session = sign_in(&app, &user).await;

    app.get("/confirm-password")
        .with_cookies_from(&session)
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/ConfirmPassword")
        .equals("hasPassword", true);

    app.post("/confirm-password")
        .with_cookies_from(&session)
        .form([("password", "wrong")])
        .await
        .assert_invalid(&["password"])
        .assert_session_missing("auth.confirmed_at");

    app.post("/confirm-password")
        .with_cookies_from(&session)
        .form([("password", "password")])
        .await
        .assert_redirect_to("/dashboard")
        .assert_session_present("auth.confirmed_at");

    Ok(())
}

#[laravel::test]
async fn confirming_a_password_is_throttled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for _ in 0..6 {
        app.post("/confirm-password")
            .acting_as(&user)
            .form([("password", "wrong")])
            .await
            .assert_invalid(&["password"]);
    }

    app.post("/confirm-password")
        .acting_as(&user)
        .form([("password", "password")])
        .await
        .assert_too_many_requests();

    Ok(())
}

#[laravel::test(app = app_with_confirmed_route)]
async fn recent_confirmation_gates_protected_routes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let session = sign_in(&app, &user).await;

    app.get("/secure")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to("/confirm-password");

    app.get("/secure")
        .with_cookies_from(&session)
        .header("accept", "application/json")
        .await
        .assert_status(423);

    let confirmed = app
        .post("/confirm-password")
        .with_cookies_from(&session)
        .form([("password", "password")])
        .await;

    app.get("/secure")
        .with_cookies_from(&session)
        .with_cookies_from(&confirmed)
        .await
        .assert_ok();

    app.travel(14.minutes());

    app.get("/strict")
        .with_cookies_from(&session)
        .with_cookies_from(&confirmed)
        .await
        .assert_ok();

    app.travel(2.minutes());

    app.get("/strict")
        .with_cookies_from(&session)
        .with_cookies_from(&confirmed)
        .await
        .assert_redirect_to("/confirm-password");

    app.get("/secure")
        .with_cookies_from(&session)
        .with_cookies_from(&confirmed)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = app_with_confirmed_route)]
async fn confirmation_returns_users_to_the_page_they_wanted(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let session = sign_in(&app, &user).await;

    let bounced = app.get("/secure").with_cookies_from(&session).await;

    app.post("/confirm-password")
        .with_cookies_from(&session)
        .with_cookies_from(&bounced)
        .form([("password", "password")])
        .await
        .assert_redirect_contains("/secure");

    Ok(())
}

#[laravel::test(app = app_with_confirmed_route)]
async fn logging_out_discards_a_confirmation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let session = sign_in(&app, &user).await;

    let confirmed = app
        .post("/confirm-password")
        .with_cookies_from(&session)
        .form([("password", "password")])
        .await;

    app.get("/secure")
        .with_cookies_from(&session)
        .with_cookies_from(&confirmed)
        .await
        .assert_ok();

    let logout = app
        .post("/logout")
        .with_cookies_from(&session)
        .with_cookies_from(&confirmed)
        .await;

    let relogged = app
        .post("/login")
        .with_cookies_from(&logout)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    app.get("/secure")
        .with_cookies_from(&logout)
        .with_cookies_from(&relogged)
        .await
        .assert_redirect_to("/confirm-password");

    Ok(())
}

#[laravel::test]
async fn logging_in_changes_the_session_id(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let cookie = laravel::config().session.cookie.clone();

    let guest = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "wrong")])
        .await;

    let before = guest.cookie(&cookie).expect("a guest session cookie");

    let after = app
        .post("/login")
        .with_cookies_from(&guest)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    let after = after.cookie(&cookie).expect("a new session cookie");

    assert_ne!(before, after);

    Ok(())
}

#[laravel::test]
async fn remember_me_keeps_users_signed_in_after_the_session_expires(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let remembered = app
        .post("/login")
        .form([
            ("email", user.email.as_str()),
            ("password", "password"),
            ("remember", "on"),
        ])
        .await;

    let forgotten = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    app.travel(3.hours());

    app.get("/dashboard").with_cookies_from(&remembered).await.assert_ok();

    app.get("/dashboard")
        .with_cookies_from(&forgotten)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn resetting_a_password_ends_existing_sessions(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    let session = sign_in(&app, &user).await;

    app.get("/dashboard").with_cookies_from(&session).await.assert_ok();

    app.post("/forgot-password")
        .form([("email", user.email.as_str())])
        .await;

    let token = mail.queued::<ResetPasswordEmail>()[0].mailable().token.clone();

    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "brand-new-password"),
            ("password_confirmation", "brand-new-password"),
        ])
        .await
        .assert_redirect_to("/login");

    app.get("/dashboard")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn tampered_verification_links_are_refused(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.post("/verify-email").acting_as(&user).await;

    let mut link = mail.queued::<VerificationEmail>()[0].mailable().url.clone();
    let last = if link.ends_with('a') { 'b' } else { 'a' };

    link.pop();
    link.push(last);

    app.get(&link)
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email")
        .assert_session_has(
            "status",
            "That verification link has expired or is invalid. Please request a new one.",
        );

    let user = User::find_or_fail(user.id).await?;

    assert!(user.email_verified_at.is_none());

    Ok(())
}

#[laravel::test]
async fn expired_verification_links_are_refused(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.post("/verify-email").acting_as(&user).await;

    let link = mail.queued::<VerificationEmail>()[0].mailable().url.clone();

    app.travel(61.minutes());

    app.get(&link)
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email")
        .assert_session_has(
            "status",
            "That verification link has expired or is invalid. Please request a new one.",
        );

    let user = User::find_or_fail(user.id).await?;

    assert!(user.email_verified_at.is_none());

    Ok(())
}

#[laravel::test]
async fn users_without_a_password_cannot_pass_password_confirmation(app: Application) -> laravel::Result<()> {
    let user = create!(User {
        name: "Google Only",
        email: "google@example.com",
        email_verified_at: laravel::now(),
    })
    .await?;

    for attempt in ["", "password", "null"] {
        app.post("/confirm-password")
            .acting_as(&user)
            .form([("password", attempt)])
            .await
            .assert_invalid(&["password"])
            .assert_session_missing("auth.confirmed_at");
    }

    Ok(())
}

#[laravel::test]
async fn login_limits_are_separate_per_email_and_ip(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let elsewhere = [203, 0, 113, 7];

    for _ in 0..5 {
        app.post("/login")
            .form([("email", user.email.as_str()), ("password", "wrong")])
            .await
            .assert_invalid(&["email"]);
    }

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "wrong")])
        .await
        .assert_too_many_requests();

    app.post("/login")
        .form([("email", other.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_to("/dashboard");

    app.post("/login")
        .with_ip(elsewhere)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_to("/dashboard");

    Ok(())
}

#[laravel::test]
async fn the_login_route_has_a_limit_across_emails(app: Application) {
    for index in 0..30 {
        app.post("/login")
            .form([
                ("email", format!("user{index}@example.com")),
                ("password", "wrong".to_owned()),
            ])
            .await
            .assert_invalid(&["email"]);
    }

    app.post("/login")
        .form([("email", "another@example.com"), ("password", "wrong")])
        .await
        .assert_too_many_requests();
}
