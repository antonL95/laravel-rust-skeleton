use app::models::User;
use laravel::auth::ResetPasswordEmail;
use laravel::db::{self, col, values};
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

use app::mail::{EmailChangeConfirmation, EmailChangeNotice};

fn app_with_database_sessions() -> Application {
    app::testing::configure()
        .with_envs([("SESSION_DRIVER", "database")])
        .create()
}

fn confirmed() -> serde_json::Value {
    json!({ "auth.confirmed_at": laravel::now().timestamp().as_second() })
}

async fn google_only_user() -> laravel::Result<User> {
    let user = create!(User {
        name: "Google Person",
        email: "google.person@example.com",
        email_verified_at: laravel::now(),
        provider: laravel::auth::social::Provider::GOOGLE,
        provider_id: "google-1",
    })
    .await?;

    Ok(user)
}

async fn reload(user: &User) -> laravel::Result<User> {
    Ok(User::find(user.id).await?.expect("user exists"))
}

#[laravel::test]
async fn settings_requires_authentication(app: Application) {
    for path in [
        "/settings",
        "/settings/profile",
        "/settings/password",
        "/settings/appearance",
    ] {
        app.get(path).await.assert_redirect_to("/login");
    }
}

#[laravel::test]
async fn settings_redirects_to_the_profile(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings")
        .acting_as(&user)
        .await
        .assert_redirect_to("/settings/profile");

    Ok(())
}

#[laravel::test]
async fn settings_pages_render(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/settings/profile")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Profile");

    app.get("/settings/password")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Password")
        .equals("hasPassword", true);

    app.get("/settings/appearance")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Appearance");

    Ok(())
}

#[laravel::test]
async fn the_name_can_change_without_confirmation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .form([("name", "New Name"), ("email", user.email.as_str())])
        .await
        .assert_redirect_to("/settings/profile");

    let user = reload(&user).await?;

    assert_eq!(user.name, "New Name");
    assert!(user.pending_email.is_none());

    Ok(())
}

#[laravel::test]
async fn profile_validation_rejects_taken_emails_but_not_the_users_own(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .form([("name", "Name"), ("email", other.email.to_uppercase().as_str())])
        .with_session(confirmed())
        .await
        .assert_invalid(&["email"]);

    app.patch("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .form([("name", ""), ("email", user.email.as_str())])
        .await
        .assert_invalid(&["name"]);

    Ok(())
}

#[laravel::test]
async fn changing_the_email_requires_recent_confirmation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .form([("name", "Name"), ("email", "new@example.com")])
        .await
        .assert_redirect_to("/confirm-password");

    let user = reload(&user).await?;

    assert!(user.pending_email.is_none());
    assert_ne!(user.name, "Name");

    Ok(())
}

#[laravel::test]
async fn changing_the_email_stores_a_pending_address_and_sends_both_emails(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .with_session(confirmed())
        .form([("name", "Name"), ("email", "New@Example.com")])
        .await
        .assert_redirect_to("/settings/profile");

    let updated = reload(&user).await?;

    assert_eq!(updated.email, user.email);
    assert_eq!(updated.pending_email.as_deref(), Some("new@example.com"));

    mail.assert_queued_where::<EmailChangeConfirmation>(|queued| queued.has_to("new@example.com"));
    mail.assert_queued_where::<EmailChangeNotice>(|queued| queued.has_to(&user.email));

    Ok(())
}

#[laravel::test]
async fn confirming_the_link_promotes_the_pending_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().unverified().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .with_session(confirmed())
        .form([("name", "Name"), ("email", "new@example.com")])
        .await
        .assert_redirect();

    let url = mail.queued::<EmailChangeConfirmation>()[0].mailable().url.clone();

    app.get(&url)
        .acting_as(&reload(&user).await?)
        .await
        .assert_redirect_to("/settings/profile");

    let updated = reload(&user).await?;

    assert_eq!(updated.email, "new@example.com");
    assert!(updated.pending_email.is_none());
    assert!(updated.email_verified_at.is_some());

    Ok(())
}

#[laravel::test]
async fn the_email_change_link_must_be_signed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(format!("/settings/email-change/{}/abc", user.id))
        .acting_as(&user)
        .await
        .assert_redirect_to("/settings/profile")
        .assert_session_has("status", "That email change link is no longer valid.");

    Ok(())
}

#[laravel::test]
async fn the_email_change_link_belongs_to_one_user(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .with_session(confirmed())
        .form([("name", "Name"), ("email", "new@example.com")])
        .await
        .assert_redirect();

    let url = mail.queued::<EmailChangeConfirmation>()[0].mailable().url.clone();

    app.get(&url).acting_as(&reload(&other).await?).await.assert_forbidden();

    assert_eq!(reload(&other).await?.email, other.email);

    Ok(())
}

#[laravel::test]
async fn a_link_for_an_address_that_was_taken_meanwhile_is_refused(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .with_session(confirmed())
        .form([("name", "Name"), ("email", "new@example.com")])
        .await
        .assert_redirect();

    let url = mail.queued::<EmailChangeConfirmation>()[0].mailable().url.clone();

    create!(User {
        name: "Squatter",
        email: "new@example.com",
        password: "password",
    })
    .await?;

    app.get(&url)
        .acting_as(&reload(&user).await?)
        .await
        .assert_redirect_to("/settings/profile")
        .assert_session_has("status", "That email address is already in use.");

    let updated = reload(&user).await?;

    assert_eq!(updated.email, user.email);
    assert!(updated.pending_email.is_none());

    Ok(())
}

#[laravel::test]
async fn a_newer_request_invalidates_older_links(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    for email in ["first@example.com", "second@example.com"] {
        app.patch("/settings/profile")
            .acting_as(&user)
            .from("/settings/profile")
            .with_session(confirmed())
            .form([("name", "Name"), ("email", email)])
            .await
            .assert_redirect();
    }

    let first = mail.queued::<EmailChangeConfirmation>()[0].mailable().url.clone();

    app.get(&first)
        .acting_as(&reload(&user).await?)
        .await
        .assert_session_has("status", "That email change link is no longer valid.");

    assert_eq!(reload(&user).await?.email, user.email);

    Ok(())
}

#[laravel::test]
async fn resetting_a_password_clears_the_pending_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.patch("/settings/profile")
        .acting_as(&user)
        .from("/settings/profile")
        .with_session(confirmed())
        .form([("name", "Name"), ("email", "new@example.com")])
        .await
        .assert_redirect();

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

    assert!(reload(&user).await?.pending_email.is_none());

    Ok(())
}

#[laravel::test]
async fn deleting_the_account_requires_recent_confirmation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.delete("/settings/profile")
        .acting_as(&user)
        .await
        .assert_redirect_to("/confirm-password");

    app.assert_database_count("users", 1).await;

    Ok(())
}

#[laravel::test(app = app_with_database_sessions)]
async fn deleting_the_account_removes_the_user_and_their_sessions(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    for (id, user_id) in [("device-a", user.id), ("device-b", user.id), ("device-c", other.id)] {
        db::table("sessions")
            .insert(values! {
                id: id,
                user_id: user_id,
                payload: "",
                last_activity: laravel::now()
            })
            .await?;
    }

    app.delete("/settings/profile")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_redirect_to("/")
        .assert_guest();

    assert!(User::find(user.id).await?.is_none());
    assert!(User::find(other.id).await?.is_some());

    let remaining = db::table("sessions").filter(col("user_id").eq(user.id)).count().await?;

    assert_eq!(remaining, 0);

    let others = db::table("sessions")
        .filter(col("user_id").eq(other.id))
        .count()
        .await?;

    assert_eq!(others, 1);

    Ok(())
}

#[laravel::test]
async fn google_only_users_can_delete_their_account_after_confirming(app: Application) -> laravel::Result<()> {
    let user = google_only_user().await?;

    app.delete("/settings/profile")
        .acting_as(&user)
        .await
        .assert_redirect_to("/confirm-password");

    app.delete("/settings/profile")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_redirect_to("/");

    assert!(User::find(user.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn account_deletion_is_throttled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for _ in 0..5 {
        app.delete("/settings/profile").acting_as(&user).await.assert_redirect();
    }

    app.delete("/settings/profile")
        .acting_as(&user)
        .await
        .assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn passwords_can_be_changed_with_the_current_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/settings/password")
        .acting_as(&user)
        .from("/settings/password")
        .form([
            ("current_password", "password"),
            ("password", "brand-new-password"),
            ("password_confirmation", "brand-new-password"),
        ])
        .await
        .assert_redirect_to("/settings/password");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "brand-new-password")])
        .await
        .assert_redirect_to("/dashboard");

    Ok(())
}

#[laravel::test]
async fn a_wrong_current_password_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/settings/password")
        .acting_as(&user)
        .from("/settings/password")
        .form([
            ("current_password", "wrong"),
            ("password", "brand-new-password"),
            ("password_confirmation", "brand-new-password"),
        ])
        .await
        .assert_invalid(&["current_password"]);

    app.put("/settings/password")
        .acting_as(&user)
        .from("/settings/password")
        .form([
            ("password", "brand-new-password"),
            ("password_confirmation", "brand-new-password"),
        ])
        .await
        .assert_invalid(&["current_password"]);

    Ok(())
}

#[laravel::test]
async fn the_new_password_must_be_confirmed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/settings/password")
        .acting_as(&user)
        .from("/settings/password")
        .form([
            ("current_password", "password"),
            ("password", "brand-new-password"),
            ("password_confirmation", "different"),
        ])
        .await
        .assert_invalid(&["password"]);

    Ok(())
}

#[laravel::test]
async fn google_only_users_set_a_first_password_after_confirming(app: Application) -> laravel::Result<()> {
    let user = google_only_user().await?;

    app.get("/settings/password")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("hasPassword", false);

    let form = [
        ("password", "first-password"),
        ("password_confirmation", "first-password"),
    ];

    app.put("/settings/password")
        .acting_as(&user)
        .from("/settings/password")
        .form(form)
        .await
        .assert_redirect_to("/confirm-password");

    assert!(!reload(&user).await?.has_password());

    app.put("/settings/password")
        .acting_as(&user)
        .from("/settings/password")
        .with_session(confirmed())
        .form(form)
        .await
        .assert_redirect_to("/settings/password");

    assert!(reload(&user).await?.has_password());

    Ok(())
}

#[laravel::test]
async fn password_updates_are_throttled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for _ in 0..6 {
        app.put("/settings/password")
            .acting_as(&user)
            .from("/settings/password")
            .form([
                ("current_password", "wrong"),
                ("password", "brand-new-password"),
                ("password_confirmation", "brand-new-password"),
            ])
            .await
            .assert_invalid(&["current_password"]);
    }

    app.put("/settings/password")
        .acting_as(&user)
        .form([
            ("current_password", "wrong"),
            ("password", "brand-new-password"),
            ("password_confirmation", "brand-new-password"),
        ])
        .await
        .assert_too_many_requests();

    Ok(())
}

async fn request_change(app: &Application, user: &User, email: &str) -> laravel::testing::TestResponse {
    app.patch("/settings/profile")
        .acting_as(user)
        .from("/settings/profile")
        .with_session(confirmed())
        .form([("name", "Name"), ("email", email)])
        .await
}

async fn pending_link(app: &Application, user: &User, email: &str) -> laravel::Result<String> {
    let mail = mail::fake();

    request_change(app, user, email).await.assert_redirect();

    let url = mail.queued::<EmailChangeConfirmation>()[0].mailable().url.clone();

    Ok(url)
}

#[laravel::test]
async fn profile_updates_are_throttled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for _ in 0..6 {
        app.patch("/settings/profile")
            .acting_as(&user)
            .from("/settings/profile")
            .form([("name", "Name"), ("email", user.email.as_str())])
            .await
            .assert_redirect_to("/settings/profile");
    }

    app.patch("/settings/profile")
        .acting_as(&user)
        .form([("name", "Name"), ("email", user.email.as_str())])
        .await
        .assert_too_many_requests();

    Ok(())
}

#[laravel::test]
async fn email_changes_are_limited_per_user(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    for index in 0..5 {
        request_change(&app, &user, &format!("new{index}@example.com"))
            .await
            .assert_redirect_to("/settings/profile");
    }

    request_change(&app, &user, "new5@example.com")
        .await
        .assert_too_many_requests();

    mail.assert_queued_times::<EmailChangeConfirmation>(5);

    Ok(())
}

#[laravel::test]
async fn changing_the_password_cancels_a_pending_email_change(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let link = pending_link(&app, &user, "new@example.com").await?;

    app.put("/settings/password")
        .acting_as(&user)
        .from("/settings/password")
        .form([
            ("current_password", "password"),
            ("password", "brand-new-password"),
            ("password_confirmation", "brand-new-password"),
        ])
        .await
        .assert_redirect_to("/settings/password");

    let updated = reload(&user).await?;

    assert!(updated.pending_email.is_none());

    app.get(&link)
        .acting_as(&updated)
        .await
        .assert_session_has("status", "That email change link is no longer valid.");

    assert_eq!(reload(&user).await?.email, user.email);

    Ok(())
}

#[laravel::test]
async fn confirmations_older_than_fifteen_minutes_do_not_count(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let google = google_only_user().await?;
    let session = confirmed();

    app.travel(16.minutes());

    request_change_with(&app, &user, "new@example.com", session.clone())
        .await
        .assert_redirect_to("/confirm-password");

    app.delete("/settings/profile")
        .acting_as(&user)
        .with_session(session.clone())
        .await
        .assert_redirect_to("/confirm-password");

    app.put("/settings/password")
        .acting_as(&google)
        .from("/settings/password")
        .with_session(session)
        .form([
            ("password", "first-password"),
            ("password_confirmation", "first-password"),
        ])
        .await
        .assert_redirect_to("/confirm-password");

    assert!(reload(&user).await?.pending_email.is_none());
    assert!(User::find(user.id).await?.is_some());
    assert!(!reload(&google).await?.has_password());

    Ok(())
}

#[laravel::test]
async fn confirmations_within_fifteen_minutes_count(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let session = confirmed();

    app.travel(14.minutes());

    request_change_with(&app, &user, "new@example.com", session)
        .await
        .assert_redirect_to("/settings/profile");

    assert_eq!(reload(&user).await?.pending_email.as_deref(), Some("new@example.com"));

    Ok(())
}

async fn request_change_with(
    app: &Application,
    user: &User,
    email: &str,
    session: serde_json::Value,
) -> laravel::testing::TestResponse {
    app.patch("/settings/profile")
        .acting_as(user)
        .from("/settings/profile")
        .with_session(session)
        .form([("name", "Name"), ("email", email)])
        .await
}

#[laravel::test]
async fn a_name_only_save_keeps_the_pending_email(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let link = pending_link(&app, &user, "new@example.com").await?;
    let pending = reload(&user).await?;

    app.patch("/settings/profile")
        .acting_as(&pending)
        .from("/settings/profile")
        .form([("name", "Renamed"), ("email", pending.email.as_str())])
        .await
        .assert_redirect_to("/settings/profile");

    let updated = reload(&user).await?;

    assert_eq!(updated.name, "Renamed");
    assert_eq!(updated.pending_email.as_deref(), Some("new@example.com"));

    app.get(&link)
        .acting_as(&updated)
        .await
        .assert_redirect_to("/settings/profile");

    assert_eq!(reload(&user).await?.email, "new@example.com");

    Ok(())
}

#[laravel::test]
async fn a_pending_email_change_can_be_cancelled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let link = pending_link(&app, &user, "new@example.com").await?;
    let pending = reload(&user).await?;

    app.delete("/settings/email-change")
        .acting_as(&pending)
        .await
        .assert_redirect_to("/settings/profile")
        .assert_session_has("status", "Your email change was cancelled.");

    let cancelled = reload(&user).await?;

    assert!(cancelled.pending_email.is_none());

    app.get(&link)
        .acting_as(&cancelled)
        .await
        .assert_session_has("status", "That email change link is no longer valid.");

    assert_eq!(reload(&user).await?.email, user.email);

    app.delete("/settings/email-change").await.assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn expired_email_change_links_are_refused(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let link = pending_link(&app, &user, "new@example.com").await?;
    let pending = reload(&user).await?;

    app.travel(61.minutes());

    app.get(&link)
        .acting_as(&pending)
        .await
        .assert_session_has("status", "That email change link is no longer valid.");

    assert_eq!(reload(&user).await?.email, user.email);

    Ok(())
}

#[laravel::test]
async fn tampered_email_change_links_are_refused(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let link = pending_link(&app, &user, "new@example.com").await?;
    let pending = reload(&user).await?;

    let (head, tail) = link.split_once('?').expect("signed url has a query");
    let mut parts: Vec<&str> = head.split('/').collect();
    let hash = parts.pop().expect("hash segment");
    let flipped = format!("{}{}", if hash.starts_with('a') { "b" } else { "a" }, &hash[1..]);
    let with_hash = format!("{}/{}?{}", parts.join("/"), flipped, tail);

    let signature_start = link.find("signature=").expect("signature");
    let with_signature = format!("{}signature=deadbeef", &link[..signature_start]);

    for url in [with_hash, with_signature] {
        app.get(&url)
            .acting_as(&pending)
            .await
            .assert_session_has("status", "That email change link is no longer valid.");
    }

    assert_eq!(reload(&user).await?.email, user.email);

    Ok(())
}

#[laravel::test]
async fn an_email_change_link_works_once(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let link = pending_link(&app, &user, "new@example.com").await?;
    let pending = reload(&user).await?;

    app.get(&link)
        .acting_as(&pending)
        .await
        .assert_session_has("status", "Your email address has been updated.");

    let updated = reload(&user).await?;

    app.get(&link)
        .acting_as(&updated)
        .await
        .assert_session_has("status", "That email change link is no longer valid.");

    assert_eq!(reload(&user).await?.email, "new@example.com");

    Ok(())
}

#[laravel::test]
async fn guests_opening_an_email_change_link_go_to_login(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let link = pending_link(&app, &user, "new@example.com").await?;

    app.get(&link).await.assert_redirect_to("/login");

    assert_eq!(reload(&user).await?.email, user.email);

    Ok(())
}

#[laravel::test]
async fn an_email_change_link_stops_working_after_a_password_reset(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let link = pending_link(&app, &user, "new@example.com").await?;
    let mail = mail::fake();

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

    app.get(&link)
        .acting_as(&reload(&user).await?)
        .await
        .assert_session_has("status", "That email change link is no longer valid.");

    assert_eq!(reload(&user).await?.email, user.email);

    Ok(())
}

#[laravel::test]
async fn another_users_link_changes_nothing(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let link = pending_link(&app, &user, "new@example.com").await?;

    app.get(&link).acting_as(&other).await.assert_forbidden();

    let owner = reload(&user).await?;

    assert_eq!(owner.email, user.email);
    assert_eq!(owner.pending_email.as_deref(), Some("new@example.com"));
    assert_eq!(reload(&other).await?.email, other.email);

    Ok(())
}

#[laravel::test]
async fn a_password_change_logs_out_other_devices(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let first = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    let second = app
        .post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    app.put("/settings/password")
        .with_cookies_from(&first)
        .from("/settings/password")
        .form([
            ("current_password", "password"),
            ("password", "brand-new-password"),
            ("password_confirmation", "brand-new-password"),
        ])
        .await
        .assert_redirect_to("/settings/password");

    app.get("/dashboard")
        .with_cookies_from(&second)
        .await
        .assert_redirect_to("/login");

    Ok(())
}

#[laravel::test]
async fn a_wrong_current_password_leaves_the_password_unchanged(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/settings/password")
        .acting_as(&user)
        .from("/settings/password")
        .form([
            ("current_password", "wrong"),
            ("password", "brand-new-password"),
            ("password_confirmation", "brand-new-password"),
        ])
        .await
        .assert_invalid(&["current_password"]);

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_to("/dashboard");

    app.post("/login")
        .form([("email", user.email.as_str()), ("password", "brand-new-password")])
        .await
        .assert_invalid(&["email"]);

    Ok(())
}

#[laravel::test]
async fn email_change_mails_render_with_their_views(_app: Application) -> laravel::Result<()> {
    let confirmation = laravel::mail::render(EmailChangeConfirmation {
        url: "https://example.test/confirm?signature=abc".to_owned(),
    })?;

    assert!(
        confirmation
            .html()
            .is_some_and(|html| html.contains("https://example.test/confirm"))
    );

    let notice = laravel::mail::render(EmailChangeNotice {
        name: "Ann".to_owned(),
        new_email: "new@example.com".to_owned(),
    })?;

    assert!(notice.html().is_some_and(|html| html.contains("new@example.com")));

    Ok(())
}
