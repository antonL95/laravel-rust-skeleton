use app::actions::auth::{PendingLogin, two_factor};
use app::http::handlers::auth::social as social_handler;
use app::models::User;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::auth::social::{self, Provider};
use laravel::db;
use laravel::model::{create, update};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use totp_rs::{Builder, Secret};

fn app_with_google() -> Application {
    app::testing::configure()
        .with_envs([("GOOGLE_CLIENT_ID", "client"), ("GOOGLE_CLIENT_SECRET", "secret")])
        .create()
}

fn now() -> i64 {
    laravel::now().timestamp().as_second()
}

fn confirmed() -> Value {
    json!({ "auth.confirmed_at": now() })
}

fn code_at(user: &User, offset_steps: i64) -> String {
    let secret = Secret::try_from_base32(user.two_factor_secret.as_ref().expect("secret").as_str()).expect("base32");

    Builder::new()
        .with_secret(secret)
        .with_account_name("test@example.com")
        .build()
        .expect("totp")
        .generate(u64::try_from(now() + offset_steps * 30).expect("positive time"))
        .to_string()
}

fn code_for(user: &User) -> String {
    code_at(user, 0)
}

fn wrong_code(user: &User) -> String {
    let accepted = [code_at(user, -1), code_at(user, 0), code_at(user, 1)];

    (0..10)
        .map(|digit| format!("00000{digit}"))
        .find(|candidate| !accepted.contains(candidate))
        .expect("a rejected code")
}

fn pin_time(app: &Application) {
    let aligned = (now() / 30 + 2) * 30 + 10;

    app.travel_to(Timestamp::from_second(aligned).expect("timestamp"));
    app.freeze_time();
}

fn app_with_database_sessions() -> Application {
    app::testing::configure()
        .with_envs([("SESSION_DRIVER", "database")])
        .create()
}

fn app_with_colon_in_the_name() -> Application {
    app::testing::configure()
        .with_envs([("APP_NAME", "Acme: <b>Portal</b>")])
        .create()
}

async fn session_ids() -> laravel::Result<Vec<String>> {
    db::table("sessions").pluck("id").await
}

async fn reload(user: &User) -> laravel::Result<User> {
    Ok(User::find(user.id).await?.expect("user exists"))
}

async fn two_factor_user() -> laravel::Result<User> {
    User::factory().two_factor().create().await
}

async fn password_login(app: &Application, user: &User) -> TestResponse {
    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
}

async fn challenge(app: &Application, login: &TestResponse, field: &str, value: &str) -> TestResponse {
    app.post("/two-factor-challenge")
        .with_cookies_from(login)
        .form([(field, value)])
        .await
}

async fn enabled_with_pending_setup(app: &Application, user: &User) {
    app.post("/user/two-factor-authentication")
        .acting_as(user)
        .with_session(confirmed())
        .await
        .assert_status(204);
}

#[laravel::test]
async fn security_routes_require_a_recent_confirmation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings/security")
        .acting_as(&user)
        .await
        .assert_redirect_to("/confirm-password");

    for path in [
        "/user/two-factor-qr-code",
        "/user/two-factor-secret-key",
        "/user/two-factor-recovery-codes",
    ] {
        app.get(path).acting_as(&user).json(json!({})).await.assert_status(423);
    }

    app.post("/user/two-factor-authentication")
        .acting_as(&user)
        .json(json!({}))
        .await
        .assert_status(423);

    app.post("/user/confirmed-two-factor-authentication")
        .acting_as(&user)
        .json(json!({ "code": "123456" }))
        .await
        .assert_status(423);

    app.delete("/user/two-factor-authentication")
        .acting_as(&user)
        .json(json!({}))
        .await
        .assert_status(423);

    app.post("/user/two-factor-recovery-codes")
        .acting_as(&user)
        .json(json!({}))
        .await
        .assert_status(423);

    assert!(reload(&user).await?.two_factor_secret.is_none());

    Ok(())
}

#[laravel::test]
async fn confirmations_older_than_fifteen_minutes_do_not_open_the_security_routes(
    app: Application,
) -> laravel::Result<()> {
    pin_time(&app);

    let user = User::factory().create().await?;

    app.get("/settings/security")
        .acting_as(&user)
        .with_session(json!({ "auth.confirmed_at": now() - 16 * 60 }))
        .await
        .assert_redirect_to("/confirm-password");

    app.get("/settings/security")
        .acting_as(&user)
        .with_session(json!({ "auth.confirmed_at": now() - 14 * 60 }))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn the_security_page_reports_the_two_factor_state(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings/security")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Security")
        .equals("twoFactorEnabled", false)
        .equals("twoFactorPending", false);

    enabled_with_pending_setup(&app, &user).await;

    let user = reload(&user).await?;

    app.get("/settings/security")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_inertia()
        .equals("twoFactorEnabled", false)
        .equals("twoFactorPending", true);

    let active = two_factor_user().await?;

    app.get("/settings/security")
        .acting_as(&active)
        .with_session(confirmed())
        .await
        .assert_inertia()
        .equals("twoFactorEnabled", true)
        .equals("twoFactorPending", false);

    Ok(())
}

#[laravel::test]
async fn enabling_generates_a_secret_and_eight_high_entropy_recovery_codes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    enabled_with_pending_setup(&app, &user).await;

    let user = reload(&user).await?;
    let codes = user.two_factor_recovery_codes.as_ref().expect("codes").to_vec();

    assert!(user.two_factor_secret.is_some());
    assert!(user.two_factor_confirmed_at.is_none());
    assert!(user.two_factor_last_used_step.is_none());
    assert_eq!(codes.len(), 8);

    for code in &codes {
        let halves: Vec<&str> = code.split('-').collect();

        assert_eq!(halves.len(), 2);
        assert!(
            halves
                .iter()
                .all(|half| half.len() == 10 && half.chars().all(|c| c.is_ascii_alphanumeric()))
        );
    }

    let mut unique = codes.clone();
    unique.sort();
    unique.dedup();

    assert_eq!(unique.len(), 8);

    Ok(())
}

#[laravel::test]
async fn enabling_is_refused_while_two_factor_is_active(app: Application) -> laravel::Result<()> {
    let user = two_factor_user().await?;

    app.post("/user/two-factor-authentication")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_status(409);

    let after = reload(&user).await?;

    assert_eq!(
        after
            .two_factor_secret
            .as_ref()
            .map(|secret| secret.as_str().to_owned()),
        user.two_factor_secret.as_ref().map(|secret| secret.as_str().to_owned())
    );
    assert!(after.two_factor_confirmed_at.is_some());

    Ok(())
}

#[laravel::test]
async fn confirming_with_a_valid_code_activates_two_factor_and_records_the_step(
    app: Application,
) -> laravel::Result<()> {
    pin_time(&app);

    let user = User::factory().create().await?;

    enabled_with_pending_setup(&app, &user).await;

    let user = reload(&user).await?;

    app.post("/user/confirmed-two-factor-authentication")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({ "code": code_for(&user) }))
        .await
        .assert_status(204);

    let user = reload(&user).await?;

    assert!(user.has_two_factor());
    assert_eq!(user.two_factor_last_used_step, Some(now() / 30));

    Ok(())
}

#[laravel::test]
async fn confirming_with_a_wrong_code_changes_nothing(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    enabled_with_pending_setup(&app, &user).await;

    let user = reload(&user).await?;
    let wrong = wrong_code(&user);

    app.post("/user/confirmed-two-factor-authentication")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({ "code": wrong }))
        .await
        .assert_status(422)
        .assert_invalid(&["code"]);

    let user = reload(&user).await?;

    assert!(!user.has_two_factor());
    assert!(user.two_factor_last_used_step.is_none());

    Ok(())
}

#[laravel::test]
async fn disabling_clears_every_two_factor_column(app: Application) -> laravel::Result<()> {
    let mut user = two_factor_user().await?;

    update!(user {
        two_factor_last_used_step: 12_i64
    })
    .await?;

    app.delete("/user/two-factor-authentication")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_status(204);

    let user = reload(&user).await?;

    assert!(user.two_factor_secret.is_none());
    assert!(user.two_factor_recovery_codes.is_none());
    assert!(user.two_factor_confirmed_at.is_none());
    assert!(user.two_factor_last_used_step.is_none());

    Ok(())
}

#[laravel::test]
async fn the_qr_code_is_a_base64_svg_data_url_that_is_never_cached(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/user/two-factor-qr-code")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_not_found();

    enabled_with_pending_setup(&app, &user).await;

    let user = reload(&user).await?;

    let response = app
        .get("/user/two-factor-qr-code")
        .acting_as(&user)
        .with_session(confirmed())
        .await;

    response.assert_ok().assert_header_contains("cache-control", "no-store");

    let svg = response.json()["svg"].as_str().expect("svg").to_owned();

    assert!(svg.starts_with("data:image/svg+xml;base64,"));
    assert!(!svg.contains('<'));

    Ok(())
}

#[laravel::test]
async fn the_secret_key_is_never_cached(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/user/two-factor-secret-key")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_not_found();

    enabled_with_pending_setup(&app, &user).await;

    let user = reload(&user).await?;

    let response = app
        .get("/user/two-factor-secret-key")
        .acting_as(&user)
        .with_session(confirmed())
        .await;

    response.assert_ok().assert_header_contains("cache-control", "no-store");

    assert_eq!(
        response.json()["secretKey"].as_str(),
        user.two_factor_secret.as_ref().map(|secret| secret.as_str())
    );

    Ok(())
}

#[laravel::test]
async fn recovery_codes_are_visible_only_once_active_and_are_never_cached(app: Application) -> laravel::Result<()> {
    let pending = User::factory().create().await?;

    enabled_with_pending_setup(&app, &pending).await;

    app.get("/user/two-factor-recovery-codes")
        .acting_as(&pending)
        .with_session(confirmed())
        .await
        .assert_not_found();

    let user = two_factor_user().await?;

    let response = app
        .get("/user/two-factor-recovery-codes")
        .acting_as(&user)
        .with_session(confirmed())
        .await;

    response.assert_ok().assert_header_contains("cache-control", "no-store");

    assert_eq!(response.json()["recoveryCodes"].as_array().expect("codes").len(), 8);

    Ok(())
}

#[laravel::test]
async fn regenerating_replaces_all_recovery_codes(app: Application) -> laravel::Result<()> {
    let user = two_factor_user().await?;
    let before = user.two_factor_recovery_codes.as_ref().expect("codes").to_vec();

    let response = app
        .post("/user/two-factor-recovery-codes")
        .acting_as(&user)
        .with_session(confirmed())
        .await;

    response.assert_ok().assert_header_contains("cache-control", "no-store");

    let returned: Vec<String> = serde_json::from_value(response.json()["recoveryCodes"].clone()).expect("codes");
    let stored = reload(&user)
        .await?
        .two_factor_recovery_codes
        .as_ref()
        .expect("codes")
        .to_vec();

    assert_eq!(returned.len(), 8);
    assert_eq!(returned, stored);
    assert!(before.iter().all(|code| !stored.contains(code)));

    let pending = User::factory().create().await?;

    app.post("/user/two-factor-recovery-codes")
        .acting_as(&pending)
        .with_session(confirmed())
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn password_login_with_two_factor_redirects_to_the_challenge_without_signing_in(
    app: Application,
) -> laravel::Result<()> {
    let user = two_factor_user().await?;

    let login = password_login(&app, &user).await;

    login.assert_redirect_to("/two-factor-challenge").assert_guest();

    app.get("/dashboard")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/login");

    app.get("/two-factor-challenge")
        .with_cookies_from(&login)
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/TwoFactorChallenge");

    Ok(())
}

#[laravel::test]
async fn the_challenge_page_needs_a_pending_login(app: Application) {
    app.get("/two-factor-challenge").await.assert_redirect_to("/login");

    app.post("/two-factor-challenge")
        .form([("code", "123456")])
        .await
        .assert_redirect_to("/login")
        .assert_guest();
}

#[laravel::test]
async fn a_valid_authentication_code_completes_the_login(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;

    let login = password_login(&app, &user).await;

    let response = challenge(&app, &login, "code", &code_for(&user)).await;

    response.assert_redirect_to("/dashboard").assert_authenticated_as(&user);

    app.get("/dashboard").with_cookies_from(&response).await.assert_ok();

    assert_eq!(reload(&user).await?.two_factor_last_used_step, Some(now() / 30));

    Ok(())
}

#[laravel::test]
async fn the_intended_url_survives_the_challenge(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;

    let guest = app.get("/settings/profile").await;

    guest.assert_redirect_to("/login");

    let login = app
        .post("/login")
        .with_cookies_from(&guest)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    login.assert_redirect_to("/two-factor-challenge");

    challenge(&app, &login, "code", &code_for(&user))
        .await
        .assert_redirect_to("/settings/profile");

    Ok(())
}

#[laravel::test]
async fn a_wrong_code_is_rejected_and_keeps_the_user_signed_out(app: Application) -> laravel::Result<()> {
    let user = two_factor_user().await?;
    let wrong = wrong_code(&user);

    let login = password_login(&app, &user).await;

    challenge(&app, &login, "code", &wrong)
        .await
        .assert_invalid(&["code"])
        .assert_guest();

    challenge(&app, &login, "recovery_code", "not-a-real-code")
        .await
        .assert_invalid(&["recovery_code"])
        .assert_guest();

    challenge(&app, &login, "code", "")
        .await
        .assert_invalid(&["code"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_used_authentication_code_cannot_be_replayed(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;
    let code = code_for(&user);

    let first = password_login(&app, &user).await;

    challenge(&app, &first, "code", &code)
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    let second = password_login(&app, &user).await;

    second.assert_redirect_to("/two-factor-challenge");

    challenge(&app, &second, "code", &code)
        .await
        .assert_invalid(&["code"])
        .assert_guest();

    app.travel(31.seconds());

    challenge(&app, &second, "code", &code_for(&user))
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn a_recovery_code_works_exactly_once(app: Application) -> laravel::Result<()> {
    let user = two_factor_user().await?;
    let codes = user.two_factor_recovery_codes.as_ref().expect("codes").to_vec();

    let first = password_login(&app, &user).await;

    challenge(&app, &first, "recovery_code", &codes[0])
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    let remaining = reload(&user)
        .await?
        .two_factor_recovery_codes
        .as_ref()
        .expect("codes")
        .to_vec();

    assert_eq!(remaining.len(), 7);
    assert!(!remaining.contains(&codes[0]));

    let second = password_login(&app, &user).await;

    challenge(&app, &second, "recovery_code", &codes[0])
        .await
        .assert_invalid(&["recovery_code"])
        .assert_guest();

    challenge(&app, &second, "recovery_code", &codes[1])
        .await
        .assert_redirect_to("/dashboard");

    Ok(())
}

#[laravel::test]
async fn concurrent_requests_cannot_reuse_one_recovery_code(app: Application) -> laravel::Result<()> {
    let user = two_factor_user().await?;
    let code = user.two_factor_recovery_codes.as_ref().expect("codes")[0].clone();

    let first = password_login(&app, &user).await;
    let second = password_login(&app, &user).await;

    let (a, b) = tokio::join!(
        challenge(&app, &first, "recovery_code", &code),
        challenge(&app, &second, "recovery_code", &code),
    );

    let successes = [a, b]
        .iter()
        .filter(|response| {
            response
                .header("location")
                .is_some_and(|location| location.ends_with("/dashboard"))
        })
        .count();

    assert_eq!(successes, 1);
    assert_eq!(
        reload(&user)
            .await?
            .two_factor_recovery_codes
            .as_ref()
            .expect("codes")
            .len(),
        7
    );

    Ok(())
}

#[laravel::test]
async fn a_pending_login_expires_after_five_minutes(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;

    let login = password_login(&app, &user).await;

    app.travel(6.minutes());

    challenge(&app, &login, "code", &code_for(&user))
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    app.get("/two-factor-challenge")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn changing_the_password_invalidates_a_pending_login(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let mut user = two_factor_user().await?;

    let login = password_login(&app, &user).await;

    update!(user {
        password: laravel::hash::make("a-brand-new-password").await?
    })
    .await?;

    challenge(&app, &login, "code", &code_for(&user))
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn disabling_two_factor_invalidates_a_pending_login(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;

    let login = password_login(&app, &user).await;
    let code = code_for(&user);

    app.delete("/user/two-factor-authentication")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_status(204);

    challenge(&app, &login, "code", &code)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn cancelling_clears_the_pending_login(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;

    let login = password_login(&app, &user).await;

    app.delete("/two-factor-challenge")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/login");

    challenge(&app, &login, "code", &code_for(&user))
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_new_login_replaces_the_pending_login(app: Application) -> laravel::Result<()> {
    let user = two_factor_user().await?;
    let other = User::factory().create().await?;

    let login = password_login(&app, &user).await;

    app.post("/login")
        .with_cookies_from(&login)
        .form([("email", other.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&other)
        .assert_session_missing(PendingLogin::SESSION_KEY);

    Ok(())
}

#[laravel::test]
async fn failed_challenges_are_throttled_per_user_across_addresses(app: Application) -> laravel::Result<()> {
    let user = two_factor_user().await?;
    let wrong = wrong_code(&user);

    for octet in 1..=5u8 {
        let login = password_login(&app, &user).await;

        app.post("/two-factor-challenge")
            .with_cookies_from(&login)
            .with_ip([203, 0, 113, octet])
            .form([("code", wrong.as_str())])
            .await
            .assert_invalid(&["code"]);
    }

    let login = password_login(&app, &user).await;

    app.post("/two-factor-challenge")
        .with_cookies_from(&login)
        .with_ip([203, 0, 113, 99])
        .form([("code", code_for(&user).as_str())])
        .await
        .assert_status(429);

    Ok(())
}

#[laravel::test]
async fn failed_challenges_are_throttled_per_address_across_users(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let attacker_ip = [198, 51, 100, 7];

    for _ in 0..15 {
        let user = two_factor_user().await?;
        let login = password_login(&app, &user).await;

        let response = app
            .post("/two-factor-challenge")
            .with_cookies_from(&login)
            .with_ip(attacker_ip)
            .form([("code", wrong_code(&user).as_str())])
            .await;

        response.assert_invalid(&["code"]);
    }

    let victim = two_factor_user().await?;
    let login = password_login(&app, &victim).await;

    let response = app
        .post("/two-factor-challenge")
        .with_cookies_from(&login)
        .with_ip(attacker_ip)
        .form([("code", code_for(&victim).as_str())])
        .await;

    response.assert_status(429);

    Ok(())
}

#[laravel::test]
async fn challenge_attempts_are_capped_per_user_each_day(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;
    let wrong = wrong_code(&user);

    for _ in 0..10 {
        let login = password_login(&app, &user).await;

        for _ in 0..5 {
            let response = challenge(&app, &login, "code", &wrong).await;

            response.assert_invalid(&["code"]);
        }

        app.travel(61.seconds());
    }

    let login = password_login(&app, &user).await;
    let response = challenge(&app, &login, "code", &code_for(&user)).await;

    response.assert_status(429);

    Ok(())
}

#[laravel::test(app = app_with_google)]
async fn google_login_is_challenged_when_two_factor_is_active(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = User::factory().google("google-2fa").two_factor().create().await?;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-2fa").verified_email(&user.email),
    );

    let callback = app.get("/auth/google/callback").await;

    callback.assert_redirect_to("/two-factor-challenge").assert_guest();

    challenge(&app, &callback, "code", &code_for(&user))
        .await
        .assert_redirect_to("/dashboard")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn unverified_users_cannot_manage_two_factor(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.get("/settings/security")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_redirect_to("/verify-email");

    let response = app
        .post("/user/two-factor-authentication")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    response.assert_client_error();

    assert!(reload(&user).await?.two_factor_secret.is_none());

    Ok(())
}

#[laravel::test]
async fn every_two_factor_route_rejects_a_sixteen_minute_old_confirmation(app: Application) -> laravel::Result<()> {
    let user = two_factor_user().await?;
    let stale = json!({ "auth.confirmed_at": now() - 16 * 60 });

    let responses = [
        app.get("/user/two-factor-qr-code")
            .acting_as(&user)
            .with_session(stale.clone())
            .json(json!({}))
            .await,
        app.get("/user/two-factor-secret-key")
            .acting_as(&user)
            .with_session(stale.clone())
            .json(json!({}))
            .await,
        app.get("/user/two-factor-recovery-codes")
            .acting_as(&user)
            .with_session(stale.clone())
            .json(json!({}))
            .await,
        app.post("/user/two-factor-recovery-codes")
            .acting_as(&user)
            .with_session(stale.clone())
            .json(json!({}))
            .await,
        app.post("/user/two-factor-authentication")
            .acting_as(&user)
            .with_session(stale.clone())
            .json(json!({}))
            .await,
        app.post("/user/confirmed-two-factor-authentication")
            .acting_as(&user)
            .with_session(stale.clone())
            .json(json!({ "code": "123456" }))
            .await,
        app.delete("/user/two-factor-authentication")
            .acting_as(&user)
            .with_session(stale)
            .json(json!({}))
            .await,
    ];

    for response in &responses {
        response.assert_status(423);
    }

    assert!(reload(&user).await?.has_two_factor());

    Ok(())
}

#[laravel::test]
async fn the_setup_endpoints_stop_serving_the_secret_once_two_factor_is_active(
    app: Application,
) -> laravel::Result<()> {
    let user = two_factor_user().await?;

    for path in ["/user/two-factor-qr-code", "/user/two-factor-secret-key"] {
        app.get(path)
            .acting_as(&user)
            .with_session(confirmed())
            .await
            .assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn codes_within_one_step_of_now_are_accepted_and_others_are_not(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    for offset in [-1, 0, 1] {
        let user = two_factor_user().await?;
        let login = password_login(&app, &user).await;

        let response = challenge(&app, &login, "code", &code_at(&user, offset)).await;

        response.assert_redirect_to("/dashboard");
    }

    for offset in [-2, 2] {
        let user = two_factor_user().await?;
        let login = password_login(&app, &user).await;

        let response = challenge(&app, &login, "code", &code_at(&user, offset)).await;

        response.assert_invalid(&["code"]);
        response.assert_guest();
    }

    Ok(())
}

#[laravel::test]
async fn an_older_step_is_rejected_after_a_newer_one_was_used(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;

    let first = password_login(&app, &user).await;
    let newer = challenge(&app, &first, "code", &code_at(&user, 1)).await;

    newer.assert_redirect_to("/dashboard");

    for offset in [-1, 0, 1] {
        let login = password_login(&app, &user).await;
        let response = challenge(&app, &login, "code", &code_at(&user, offset)).await;

        response.assert_invalid(&["code"]);
        response.assert_guest();
    }

    Ok(())
}

#[laravel::test(app = app_with_database_sessions)]
async fn the_session_id_changes_and_the_login_state_is_handled_safely(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;

    let guest = app.get("/login").await;
    let before = session_ids().await?;

    let login = app
        .post("/login")
        .with_cookies_from(&guest)
        .with_session(confirmed())
        .form([
            ("email", user.email.as_str()),
            ("password", "password"),
            ("remember", "1"),
        ])
        .await;

    login.assert_redirect_to("/two-factor-challenge");
    login.assert_session_missing("auth.confirmed_at");

    let pending = session_ids().await?;

    assert_eq!(pending.len(), 1);
    assert_ne!(before, pending);
    assert!(reload(&user).await?.remember_token.is_none());

    let response = challenge(&app, &login, "code", &code_for(&user)).await;

    response.assert_redirect_to("/dashboard");
    response.assert_authenticated_as(&user);

    let after = session_ids().await?;

    assert_eq!(after.len(), 1);
    assert_ne!(pending, after);
    assert!(reload(&user).await?.remember_token.is_some());

    Ok(())
}

#[laravel::test]
async fn an_expired_pending_login_is_cleared_by_a_plain_get(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;
    let login = password_login(&app, &user).await;

    app.travel(6.minutes());

    let response = app.get("/two-factor-challenge").with_cookies_from(&login).await;

    response.assert_redirect_to("/login");
    response.assert_session_missing(PendingLogin::SESSION_KEY);

    Ok(())
}

#[laravel::test]
async fn a_pending_login_is_cleared_when_two_factor_is_disabled_before_a_plain_get(
    app: Application,
) -> laravel::Result<()> {
    let user = two_factor_user().await?;
    let login = password_login(&app, &user).await;

    two_factor::disable(user.id).await?;

    let response = app.get("/two-factor-challenge").with_cookies_from(&login).await;

    response.assert_redirect_to("/login");
    response.assert_session_missing(PendingLogin::SESSION_KEY);

    Ok(())
}

#[laravel::test]
async fn pending_state_is_gone_after_success_cancel_and_mismatch(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = two_factor_user().await?;

    let login = password_login(&app, &user).await;
    let success = challenge(&app, &login, "code", &code_for(&user)).await;

    success.assert_session_missing(PendingLogin::SESSION_KEY);

    let login = password_login(&app, &user).await;
    let cancelled = app.delete("/two-factor-challenge").with_cookies_from(&login).await;

    cancelled.assert_session_missing(PendingLogin::SESSION_KEY);

    let mut user = user;
    let login = password_login(&app, &user).await;

    update!(user {
        password: laravel::hash::make("another-password").await?
    })
    .await?;

    let mismatch = challenge(&app, &login, "code", &code_for(&user)).await;

    mismatch.assert_redirect_to("/login");
    mismatch.assert_session_missing(PendingLogin::SESSION_KEY);

    Ok(())
}

#[laravel::test]
async fn setting_a_first_password_invalidates_a_pending_google_challenge(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let mut user = create!(User::factory().google("google-first-password").two_factor() {
        password: None::<laravel::hash::PasswordHash>,
    })
    .await?;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-first-password").verified_email(&user.email),
    );

    let callback = app.get("/auth/google/callback").await;

    callback.assert_redirect_to("/two-factor-challenge");

    update!(user {
        password: laravel::hash::make("first-password").await?
    })
    .await?;

    let response = challenge(&app, &callback, "code", &code_for(&user)).await;

    response.assert_redirect_to("/login");
    response.assert_guest();

    Ok(())
}

#[laravel::test(app = app_with_colon_in_the_name)]
async fn a_colon_in_the_app_name_does_not_break_verification_or_the_qr_code(app: Application) -> laravel::Result<()> {
    pin_time(&app);

    let user = User::factory().create().await?;

    enabled_with_pending_setup(&app, &user).await;

    let user = reload(&user).await?;

    let response = app
        .get("/user/two-factor-qr-code")
        .acting_as(&user)
        .with_session(confirmed())
        .await;

    response.assert_ok();

    let data_url = response.json()["svg"].as_str().expect("svg").to_owned();
    let encoded = data_url.strip_prefix("data:image/svg+xml;base64,").expect("data url");
    let svg = String::from_utf8(STANDARD.decode(encoded).expect("base64")).expect("utf8");

    assert!(svg.contains("<svg"));

    let url = two_factor::provisioning_url(&user).expect("provisioning url");

    assert!(url.starts_with("otpauth://totp/"));
    assert!(url.contains("issuer=Acme"));
    assert!(!url.contains('<'));
    assert!(!url.contains("Acme%3A"));

    app.post("/user/confirmed-two-factor-authentication")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({ "code": code_for(&user) }))
        .await
        .assert_status(204);

    let login = password_login(&app, &user).await;

    let response = challenge(&app, &login, "code", &code_at(&user, 1)).await;

    response.assert_redirect_to("/dashboard");

    Ok(())
}

#[laravel::test]
async fn claiming_an_unverified_account_clears_two_factor_set_after_it_was_loaded(
    _app: Application,
) -> laravel::Result<()> {
    let stale = User::factory().unverified().create().await?;
    let mut live = reload(&stale).await?;

    update!(live {
        two_factor_secret: "JBSWY3DPEHPK3PXP",
        two_factor_recovery_codes: vec!["abc-def".to_owned()],
        two_factor_confirmed_at: laravel::now(),
        two_factor_last_used_step: 4_i64,
    })
    .await?;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-stale").verified_email(&stale.email),
    );

    let profile = social::user(Provider::GOOGLE).await?;

    let claimed = social_handler::claim_unverified(stale.id, &profile)
        .await?
        .expect("claimed");

    assert!(claimed.two_factor_secret.is_none());
    assert!(claimed.two_factor_recovery_codes.is_none());
    assert!(claimed.two_factor_confirmed_at.is_none());
    assert!(claimed.two_factor_last_used_step.is_none());
    assert_eq!(claimed.provider_id.as_deref(), Some("google-stale"));

    assert!(social_handler::claim_unverified(stale.id, &profile).await?.is_none());

    Ok(())
}
