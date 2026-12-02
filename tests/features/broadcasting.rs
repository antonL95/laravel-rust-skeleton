use app::events::{FlashMessage, FlashMessageType, FlashToast};
use app::models::User;
use laravel::broadcast;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn flash_messages_broadcast_to_the_users_private_channel(_app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();

    FlashMessage {
        user_id: 42,
        kind: FlashMessageType::Success,
        title: "Subscription active".into(),
        description: Some("Thanks for subscribing".into()),
    }
    .dispatch()
    .await?;

    let records = broadcasts.broadcast_named("FlashMessage");

    assert_eq!(records.len(), 1);
    assert!(records[0].queued);

    broadcasts.assert_broadcasted_where::<FlashMessage>(|event| {
        event.channels == ["private-users.42"]
            && event.payload["type"] == "success"
            && event.payload["title"] == "Subscription active"
            && event.payload["description"] == "Thanks for subscribing"
            && event.payload.get("user_id").is_none()
    });

    Ok(())
}

#[laravel::test]
async fn flash_message_types_serialize_in_lowercase(_app: Application) -> laravel::Result<()> {
    let broadcasts = broadcast::fake();

    FlashMessage {
        user_id: 7,
        kind: FlashMessageType::Error,
        title: "Payment failed".into(),
        description: None,
    }
    .dispatch()
    .await?;

    broadcasts.assert_broadcasted_where::<FlashMessage>(|event| {
        event.payload == json!({ "type": "error", "title": "Payment failed", "description": null })
    });

    Ok(())
}

fn app_with_reverb() -> Application {
    app::testing::configure()
        .with_envs([
            ("BROADCAST_CONNECTION", "reverb"),
            ("REVERB_APP_ID", "test-app"),
            ("REVERB_APP_KEY", "test-key"),
            ("REVERB_APP_SECRET", "test-secret"),
            ("REVERB_HOST", "localhost"),
            ("REVERB_PORT", "8080"),
            ("REVERB_SCHEME", "http"),
        ])
        .create()
}

#[laravel::test(app = app_with_reverb)]
async fn users_may_subscribe_to_their_own_channel(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/broadcasting/auth")
        .acting_as(&user)
        .form([
            ("socket_id", "1234.5678".to_string()),
            ("channel_name", format!("private-users.{}", user.id)),
        ])
        .await
        .assert_ok()
        .assert_json_path_where("auth", |auth: String| auth.starts_with("test-key:"));

    Ok(())
}

#[laravel::test(app = app_with_reverb)]
async fn non_numeric_user_channel_ids_are_denied(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/broadcasting/auth")
        .acting_as(&user)
        .form([("socket_id", "1234.5678"), ("channel_name", "private-users.abc")])
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test(app = app_with_reverb)]
async fn users_may_not_subscribe_to_other_users_channels(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    app.post("/broadcasting/auth")
        .acting_as(&user)
        .form([
            ("socket_id", "1234.5678".to_string()),
            ("channel_name", format!("private-users.{}", other.id)),
        ])
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test(app = app_with_reverb)]
async fn guests_may_not_subscribe_to_user_channels(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/broadcasting/auth")
        .form([
            ("socket_id", "1234.5678".to_string()),
            ("channel_name", format!("private-users.{}", user.id)),
        ])
        .await
        .assert_forbidden();

    Ok(())
}

fn app_with_toast_route() -> Application {
    app::testing::configure()
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.post("/toast-test", async || -> laravel::Result<Redirect> {
                    FlashToast::success("Saved").description("All good").flash()?;

                    Ok(Redirect::to("/toast-landing"))
                });

                route.get("/toast-landing", async || -> Page {
                    inertia::render("Welcome", props! {})
                });
            });
        })
        .create()
}

#[laravel::test(app = app_with_toast_route)]
async fn flash_toasts_reach_the_next_page_in_the_shared_shape(app: Application) {
    app.post("/toast-test")
        .follow_redirects()
        .await
        .assert_ok()
        .assert_inertia()
        .flash("toast.type", "success")
        .flash("toast.title", "Saved")
        .flash("toast.description", "All good");
}
