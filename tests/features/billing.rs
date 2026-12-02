use app::actions::billing;
use app::events::FlashMessage;
use app::models::{Checkout, CheckoutStatus, StripeProduct, Subscription, User};
use app::services::stripe::{sign_payload, verify_signature};
use laravel::broadcast;
use laravel::db;
use laravel::http::Method;
use laravel::http::client::{self, Request};
use laravel::model::create;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};

const WEBHOOK_SECRET: &str = "whsec_test";

fn billing_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("STRIPE_KEY", "pk_test_123"),
            ("STRIPE_SECRET", "sk_test_123"),
            ("STRIPE_WEBHOOK_SECRET", WEBHOOK_SECRET),
        ])
        .create()
}

fn confirmed() -> Value {
    json!({ "auth.confirmed_at": laravel::now().timestamp().as_second() })
}

fn signature(payload: &str, secret: &str) -> String {
    let timestamp = laravel::now().timestamp().as_second();

    format!(
        "t={timestamp},v1={}",
        sign_payload(payload.as_bytes(), timestamp, secret)
    )
}

macro_rules! deliver {
    ($app:expr, $event:expr) => {{
        let payload = $event.to_string();
        let header = signature(&payload, WEBHOOK_SECRET);

        $app.post("/api/stripe/webhook")
            .header("content-type", "application/json")
            .header("stripe-signature", &header)
            .body(payload.clone())
            .await
    }};
}

fn event(id: &str, kind: &str, object: Value) -> Value {
    json!({ "id": id, "type": kind, "data": { "object": object } })
}

fn subscription_payload(id: &str, customer: &str, status: &str) -> Value {
    json!({
        "id": id,
        "customer": customer,
        "status": status,
        "cancel_at_period_end": false,
        "cancel_at": null,
        "ended_at": null,
        "trial_end": null,
        "items": { "data": [{
            "id": "si_1",
            "quantity": 1,
            "current_period_end": laravel::now().timestamp().as_second() + 86_400,
            "price": { "id": "price_pro", "product": "prod_pro" }
        }]}
    })
}

fn embedded_session(id: &str) -> Value {
    json!({ "id": id, "status": "open", "client_secret": format!("{id}_secret") })
}

async fn customer(stripe_id: &str) -> laravel::Result<User> {
    create!(User::factory() { stripe_id: stripe_id }).await
}

async fn product(price_id: &str) -> laravel::Result<StripeProduct> {
    create!(StripeProduct::factory() { price_id: price_id }).await
}

async fn count(table: &str) -> u64 {
    db::table(table).count().await.expect("count")
}

fn no_subscriptions() -> Value {
    json!({ "has_more": false, "data": [] })
}

fn sessions_endpoint(session: Value) -> impl Fn(&Request) -> Value + Send + Sync + 'static {
    move |request: &Request| {
        if request.method() == Method::POST {
            session.clone()
        } else {
            embedded_session("cs_1")
        }
    }
}

#[test]
fn signatures_accept_any_matching_v1_and_reject_the_rest() {
    let payload = b"{\"id\":\"evt_1\"}";
    let now = 1_800_000_000;
    let good = sign_payload(payload, now, "whsec_a");

    assert!(verify_signature(payload, &format!("t={now},v1={good}"), "whsec_a", now));
    assert!(verify_signature(
        payload,
        &format!("t={now},v1=00ff,v1={good}"),
        "whsec_a",
        now
    ));
    assert!(verify_signature(
        payload,
        &format!("t={now},v1={good},v1=00ff"),
        "whsec_a",
        now
    ));
    assert!(!verify_signature(payload, &format!("t={now},v1=00ff"), "whsec_a", now));
    assert!(!verify_signature(
        payload,
        &format!("t={now},v1={good}"),
        "whsec_b",
        now
    ));
    assert!(!verify_signature(payload, &format!("v1={good}"), "whsec_a", now));
    assert!(!verify_signature(
        payload,
        &format!("t={},v1={good}", i64::MIN),
        "whsec_a",
        now
    ));
    assert!(!verify_signature(
        payload,
        &format!("t={},v1={good}", i64::MAX),
        "whsec_a",
        now
    ));
    assert!(!verify_signature(
        payload,
        &format!("t={now},v1={good}"),
        "whsec_a",
        i64::MIN
    ));
    assert!(!verify_signature(b"{}", &format!("t={now},v1={good}"), "whsec_a", now));
}

#[test]
fn signatures_enforce_a_five_minute_tolerance() {
    let payload = b"{}";
    let now = 1_800_000_000;
    let header = |timestamp: i64| format!("t={timestamp},v1={}", sign_payload(payload, timestamp, "whsec_a"));

    assert!(verify_signature(payload, &header(now - 300), "whsec_a", now));
    assert!(verify_signature(payload, &header(now + 300), "whsec_a", now));
    assert!(!verify_signature(payload, &header(now - 301), "whsec_a", now));
    assert!(!verify_signature(payload, &header(now + 301), "whsec_a", now));
}

#[test]
fn signatures_never_validate_against_an_empty_secret() {
    let payload = b"{}";
    let now = 1_800_000_000;
    let forged = format!("t={now},v1={}", sign_payload(payload, now, ""));

    assert!(!verify_signature(payload, &forged, "", now));
}

#[laravel::test(app = billing_app)]
async fn syncing_products_uses_default_prices_and_paginates(app: Application) -> laravel::Result<()> {
    let stale = create!(StripeProduct::factory() { stripe_id: "prod_gone" }).await?;

    let http = client::fake()
        .with("api.stripe.com/v1/products*", |request: &Request| {
            if request.url().contains("starting_after=prod_1") {
                json!({
                    "has_more": false,
                    "data": [
                        { "id": "prod_2", "name": "No price", "active": true, "default_price": null },
                        {
                            "id": "prod_3", "name": "Credits", "active": true,
                            "default_price": { "id": "price_3", "unit_amount": 500, "currency": "USD", "recurring": null }
                        }
                    ]
                })
            } else {
                json!({
                    "has_more": true,
                    "data": [{
                        "id": "prod_1", "name": "Pro", "description": "For teams", "active": true,
                        "metadata": { "tier": "pro" },
                        "marketing_features": [{ "name": "Unlimited projects" }, { "name": "Priority support" }],
                        "default_price": {
                            "id": "price_1", "unit_amount": 1900, "currency": "usd",
                            "recurring": { "interval": "month", "interval_count": 3 }
                        }
                    }]
                })
            }
        })
        .prevent_stray_requests();

    assert_eq!(billing::fetch_products().await?.len(), 1);

    app.command("stripe:sync-products")
        .await
        .assert_successful()
        .assert_output_contains("Synced 2 Stripe products.");

    http.assert_sent_count(2);
    http.assert_sent(|request| {
        request.url().contains("limit=100")
            && request.url().contains("active=true")
            && !request.url().contains("starting_after")
    });
    http.assert_sent(|request| {
        request.url().contains("starting_after=prod_1")
            && request.has_header("stripe-version", "2026-03-25.dahlia")
            && request.has_header("authorization", "Bearer sk_test_123")
    });

    let pro = StripeProduct::first_where(StripeProduct::stripe_id.eq("prod_1"))
        .await?
        .expect("synced");

    assert_eq!(pro.price_id, "price_1");
    assert_eq!(pro.price, 1900);
    assert_eq!(pro.currency, "usd");
    assert_eq!(pro.features.0, vec!["Unlimited projects", "Priority support"]);
    assert_eq!(pro.metadata["tier"], "pro");
    assert!(pro.recurring && pro.active);
    assert_eq!(pro.interval, "month");
    assert_eq!(pro.interval_count, 3);

    let credits = StripeProduct::first_where(StripeProduct::stripe_id.eq("prod_3"))
        .await?
        .expect("synced");

    assert!(!credits.recurring);
    assert_eq!(credits.currency, "usd");
    assert!(
        StripeProduct::first_where(StripeProduct::stripe_id.eq("prod_2"))
            .await?
            .is_none()
    );
    assert!(!stale.fresh().await?.expect("kept").active);

    let pricing = billing::fetch_products().await?;

    assert_eq!(pricing.len(), 1);
    assert_eq!(pricing[0].price_id, "price_1");

    Ok(())
}

#[laravel::test]
async fn checkout_requires_a_verified_user(app: Application) -> laravel::Result<()> {
    app.get("/checkout").await.assert_redirect_to("/login");
    app.get("/billing").await.assert_redirect_to("/login");
    app.get("/checkout/return?session_id=cs_1")
        .await
        .assert_redirect_to("/login");

    let unverified = User::factory().unverified().create().await?;

    app.get("/checkout")
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");
    app.get("/billing")
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");
    app.post("/checkout/sessions")
        .acting_as(&unverified)
        .json(json!({ "price_id": "price_pro" }))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_checkout_page_lists_active_recurring_plans(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    create!(StripeProduct::factory() { name: "Pro", price_id: "price_pro", price: 1900 }).await?;
    create!(StripeProduct::factory() { name: "Starter", price_id: "price_starter", price: 900 }).await?;
    StripeProduct::factory().inactive().create().await?;
    StripeProduct::factory().one_time().create().await?;

    app.get("/checkout")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("checkout/Index")
        .has_count("pricing", 2)
        .equals("pricing.0.price_id", "price_starter")
        .equals("pricing.0.interval", "month")
        .equals("pricing.0.interval_count", 1)
        .equals("pricing.1.price_id", "price_pro")
        .equals("stripeKey", "pk_test_123")
        .equals("currencyLocale", "en");

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn checkout_sessions_are_created_with_explicit_form_encoding(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    product("price_pro").await?;

    let http = client::fake()
        .with("api.stripe.com/v1/subscriptions?*", no_subscriptions())
        .with(
            "api.stripe.com/v1/checkout/sessions*",
            sessions_endpoint(embedded_session("cs_new")),
        )
        .prevent_stray_requests();

    app.post("/checkout/sessions")
        .acting_as(&user)
        .json(json!({ "price_id": "price_pro" }))
        .await
        .assert_ok()
        .assert_json(json!({ "clientSecret": "cs_new_secret" }));

    let checkout = Checkout::first_where(Checkout::user_id.eq(user.id))
        .await?
        .expect("checkout");

    assert_eq!(checkout.stripe_session_id.as_deref(), Some("cs_new"));
    assert_eq!(checkout.status, CheckoutStatus::Open);

    http.assert_sent_count(2);
    http.assert_sent(|request| {
        let data = request.data();

        request.method() == Method::POST
            && request.url().ends_with("/v1/checkout/sessions")
            && request.has_header("stripe-version", "2026-03-25.dahlia")
            && request.has_header("idempotency-key", &checkout.idempotency_key.to_string())
            && data["ui_mode"] == "embedded_page"
            && data["mode"] == "subscription"
            && data["customer"] == "cus_1"
            && data["line_items[0][price]"] == "price_pro"
            && data["line_items[0][quantity]"] == "1"
            && data["allow_promotion_codes"] == "true"
            && data["client_reference_id"] == user.id.to_string().as_str()
            && data["metadata[checkout_id]"] == checkout.id.to_string().as_str()
            && data["return_url"]
                .as_str()
                .is_some_and(|url| url.ends_with("/checkout/return?session_id={CHECKOUT_SESSION_ID}"))
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn an_open_checkout_session_is_reused(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    product("price_pro").await?;

    let http = client::fake()
        .with("api.stripe.com/v1/subscriptions?*", no_subscriptions())
        .with(
            "api.stripe.com/v1/checkout/sessions*",
            sessions_endpoint(embedded_session("cs_1")),
        )
        .prevent_stray_requests();

    for _ in 0..2 {
        app.post("/checkout/sessions")
            .acting_as(&user)
            .json(json!({ "price_id": "price_pro" }))
            .await
            .assert_ok()
            .assert_json(json!({ "clientSecret": "cs_1_secret" }));
    }

    assert_eq!(count("checkouts").await, 1);
    http.assert_sent(|request| request.method() == Method::GET && request.url().ends_with("/checkout/sessions/cs_1"));

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn switching_plans_expires_the_previous_open_session(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    product("price_pro").await?;
    product("price_team").await?;

    let old = Checkout::factory()
        .session("cs_old")
        .for_(Checkout::user, &user)
        .create()
        .await?;

    let http = client::fake()
        .with("api.stripe.com/v1/subscriptions?*", no_subscriptions())
        .with("api.stripe.com/v1/checkout/sessions/cs_old*", |request: &Request| {
            if request.method() == Method::POST {
                json!({ "id": "cs_old", "status": "expired" })
            } else {
                embedded_session("cs_old")
            }
        })
        .with("api.stripe.com/v1/checkout/sessions", embedded_session("cs_team"))
        .prevent_stray_requests();

    app.post("/checkout/sessions")
        .acting_as(&user)
        .json(json!({ "price_id": "price_team" }))
        .await
        .assert_ok()
        .assert_json(json!({ "clientSecret": "cs_team_secret" }));

    assert_eq!(old.fresh().await?.expect("kept").status, CheckoutStatus::Expired);
    http.assert_sent(|request| {
        request.url().ends_with("/cs_old/expire") && request.header("idempotency-key").is_some()
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_customer_is_created_and_saved_before_the_session(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    product("price_pro").await?;

    let http = client::fake()
        .with("api.stripe.com/v1/customers", json!({ "id": "cus_new" }))
        .with("api.stripe.com/v1/subscriptions?*", no_subscriptions())
        .with("api.stripe.com/v1/checkout/sessions", embedded_session("cs_1"))
        .prevent_stray_requests();

    app.post("/checkout/sessions")
        .acting_as(&user)
        .json(json!({ "price_id": "price_pro" }))
        .await
        .assert_ok();

    assert_eq!(
        User::find(user.id).await?.expect("user").stripe_id.as_deref(),
        Some("cus_new")
    );

    http.assert_sent(|request| {
        let data = request.data();

        request.url().ends_with("/v1/customers")
            && request.has_header("idempotency-key", &user.stripe_customer_key.to_string())
            && data["email"] == user.email.as_str()
            && data["metadata[user_id]"] == user.id.to_string().as_str()
    });
    http.assert_sent(|request| {
        request.url().ends_with("/v1/checkout/sessions") && request.data()["customer"] == "cus_new"
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn only_active_recurring_plans_can_be_purchased(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;

    create!(StripeProduct::factory().inactive() { price_id: "price_inactive" }).await?;
    create!(StripeProduct::factory().one_time() { price_id: "price_once" }).await?;

    let http = client::fake().prevent_stray_requests();

    for price_id in ["price_unknown", "price_inactive", "price_once"] {
        app.post("/checkout/sessions")
            .acting_as(&user)
            .json(json!({ "price_id": price_id }))
            .await
            .assert_invalid(&["price_id"]);
    }

    app.post("/checkout/sessions")
        .acting_as(&user)
        .json(json!({}))
        .await
        .assert_invalid(&["price_id"]);

    http.assert_nothing_sent();
    assert_eq!(count("checkouts").await, 0);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn subscribed_users_are_sent_to_the_billing_portal(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    product("price_pro").await?;
    create!(Subscription::factory() { user: &user }).await?;

    let http = client::fake().prevent_stray_requests();

    app.post("/checkout/sessions")
        .acting_as(&user)
        .json(json!({ "price_id": "price_pro" }))
        .await
        .assert_status(409)
        .assert_json(json!({ "redirect": "/billing" }));

    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn only_valid_subscriptions_count_as_subscribed(_app: Application) -> laravel::Result<()> {
    let future = laravel::now().timestamp() + 168.hours();
    let past = laravel::now().timestamp() - 24.hours();

    let cases: [(&str, Option<Timestamp>, bool); 8] = [
        ("active", None, true),
        ("trialing", None, true),
        ("canceled", Some(future), true),
        ("canceled", Some(past), false),
        ("canceled", None, false),
        ("past_due", None, false),
        ("past_due", Some(future), false),
        ("incomplete", None, false),
    ];

    for (status, ends_at, expected) in cases {
        let user = User::factory().create().await?;
        let mut factory = Subscription::factory().status(status);

        if let Some(ends_at) = ends_at {
            factory = factory.ends_at(ends_at);
        }

        factory.for_(Subscription::user, &user).create().await?;

        assert_eq!(user.is_subscribed().await?, expected, "{status} ending {ends_at:?}");
    }

    let nobody = User::factory().create().await?;

    assert!(!nobody.is_subscribed().await?);

    Ok(())
}

async fn open_checkout(user: &User, session_id: &str) -> laravel::Result<Checkout> {
    Checkout::factory()
        .session(session_id)
        .for_(Checkout::user, user)
        .create()
        .await
}

#[laravel::test(app = billing_app)]
async fn the_return_page_only_serves_the_owner_of_a_session(app: Application) -> laravel::Result<()> {
    let owner = customer("cus_owner").await?;
    let other = customer("cus_other").await?;
    let checkout = open_checkout(&owner, "cs_owner").await?;

    let http = client::fake().prevent_stray_requests();

    app.get("/checkout/return?session_id=cs_owner")
        .acting_as(&other)
        .await
        .assert_not_found();

    app.get("/checkout/return?session_id=cs_missing")
        .acting_as(&owner)
        .await
        .assert_not_found();

    http.assert_nothing_sent();
    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Open);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_return_page_rejects_a_session_of_another_customer(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let checkout = open_checkout(&user, "cs_1").await?;

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/checkout/sessions/cs_1",
            json!({ "id": "cs_1", "status": "complete", "payment_status": "paid", "customer": "cus_someone_else" }),
        )
        .prevent_stray_requests();

    app.get("/checkout/return?session_id=cs_1")
        .acting_as(&user)
        .await
        .assert_not_found();

    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Open);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn completed_sessions_redirect_to_the_dashboard_with_a_toast(app: Application) -> laravel::Result<()> {
    for payment_status in ["paid", "no_payment_required"] {
        let user = customer(&format!("cus_{payment_status}")).await?;
        let checkout = open_checkout(&user, &format!("cs_{payment_status}")).await?;

        let _http = client::fake()
            .with(
                "api.stripe.com/v1/checkout/sessions/*",
                json!({
                    "id": checkout.stripe_session_id,
                    "status": "complete",
                    "payment_status": payment_status,
                    "customer": user.stripe_id
                }),
            )
            .prevent_stray_requests();

        let session_id = checkout.stripe_session_id.clone().expect("session");

        app.get(format!("/checkout/return?session_id={session_id}"))
            .acting_as(&user)
            .follow_redirects()
            .await
            .assert_ok()
            .assert_inertia()
            .component("Dashboard")
            .flash("toast.type", "success");

        assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Complete);
        assert!(!user.is_subscribed().await?, "only webhooks grant access");
    }

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn unpaid_or_open_sessions_do_not_complete_the_checkout(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let checkout = open_checkout(&user, "cs_1").await?;

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/checkout/sessions/cs_1",
            client::sequence()
                .push(json!({ "id": "cs_1", "status": "open", "payment_status": "unpaid", "customer": "cus_1" }))
                .push(json!({ "id": "cs_1", "status": "complete", "payment_status": "unpaid", "customer": "cus_1" })),
        )
        .prevent_stray_requests();

    app.get("/checkout/return?session_id=cs_1")
        .acting_as(&user)
        .await
        .assert_redirect_to("/checkout");

    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Open);

    app.get("/checkout/return?session_id=cs_1")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard");

    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Pending);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_billing_page_sends_new_customers_to_checkout(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = client::fake().prevent_stray_requests();

    app.get("/billing")
        .acting_as(&user)
        .await
        .assert_redirect_to("/checkout");

    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_billing_page_opens_the_stripe_portal_for_customers(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;

    let http = client::fake()
        .with(
            "api.stripe.com/v1/billing_portal/sessions",
            json!({ "url": "https://billing.stripe.com/p/session/test_123" }),
        )
        .prevent_stray_requests();

    app.get("/billing")
        .acting_as(&user)
        .await
        .assert_redirect_to("https://billing.stripe.com/p/session/test_123");

    http.assert_sent(|request| {
        let data = request.data();

        request.method() == Method::POST
            && request.header("idempotency-key").is_some()
            && data["customer"] == "cus_1"
            && data["return_url"]
                .as_str()
                .is_some_and(|url| url.ends_with("/dashboard"))
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn webhooks_reject_bad_signatures(app: Application) -> laravel::Result<()> {
    let payload = event("evt_1", "ping", json!({})).to_string();
    let now = laravel::now().timestamp().as_second();
    let good = sign_payload(payload.as_bytes(), now, WEBHOOK_SECRET);
    let stale = now - 600;

    let attempts = [
        None,
        Some("garbage".to_owned()),
        Some(format!("t={now},v1=deadbeef")),
        Some(format!(
            "t={now},v1={}",
            sign_payload(payload.as_bytes(), now, "whsec_other")
        )),
        Some(format!(
            "t={stale},v1={}",
            sign_payload(payload.as_bytes(), stale, WEBHOOK_SECRET)
        )),
    ];

    for attempt in attempts {
        let mut request = app
            .post("/api/stripe/webhook")
            .header("content-type", "application/json");

        if let Some(header) = &attempt {
            request = request.header("stripe-signature", header);
        }

        request.body(payload.clone()).await.assert_bad_request();
    }

    app.post("/api/stripe/webhook")
        .header("content-type", "application/json")
        .header("stripe-signature", format!("t={now},v1=deadbeef,v1={good}"))
        .body(payload.clone())
        .await
        .assert_ok();

    app.post("/api/stripe/webhook")
        .header("content-type", "application/json")
        .header("stripe-signature", format!("t={now},v1={good},v1=deadbeef"))
        .body(payload.clone())
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn webhooks_are_rejected_when_no_secret_is_configured(app: Application) {
    let payload = event("evt_1", "ping", json!({})).to_string();
    let header = signature(&payload, "");

    app.post("/api/stripe/webhook")
        .header("content-type", "application/json")
        .header("stripe-signature", &header)
        .body(payload.clone())
        .await
        .assert_bad_request();
}

#[laravel::test(app = billing_app)]
async fn webhooks_do_not_need_a_csrf_token_or_a_session(app: Application) {
    let payload = event("evt_1", "ping", json!({})).to_string();
    let header = signature(&payload, WEBHOOK_SECRET);

    app.post("/api/stripe/webhook")
        .header("content-type", "application/json")
        .header("stripe-signature", &header)
        .body(payload.clone())
        .await
        .assert_ok();
}

#[laravel::test(app = billing_app)]
async fn unknown_events_are_acknowledged_without_being_recorded(app: Application) {
    deliver!(app, event("evt_1", "charge.dispute.created", json!({}))).assert_ok();

    assert_eq!(count("stripe_events").await, 0);
}

#[laravel::test(app = billing_app)]
async fn created_subscriptions_are_synced_from_stripe_once(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let broadcasts = broadcast::fake();

    let http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions/sub_1",
            subscription_payload("sub_1", "cus_1", "active"),
        )
        .prevent_stray_requests();

    let delivery = event(
        "evt_1",
        "customer.subscription.created",
        json!({ "id": "sub_1", "customer": "cus_1" }),
    );

    deliver!(app, delivery).assert_ok();
    deliver!(app, delivery).assert_ok();

    http.assert_sent_count(1);
    http.assert_sent(|request| request.has_header("stripe-version", "2026-03-25.dahlia"));

    let subscription = Subscription::first_where(Subscription::stripe_id.eq("sub_1"))
        .await?
        .expect("synced");

    assert_eq!(subscription.user_id, user.id);
    assert_eq!(subscription.stripe_status, "active");
    assert_eq!(subscription.stripe_price.as_deref(), Some("price_pro"));
    assert_eq!(count("subscriptions").await, 1);
    assert_eq!(count("subscription_items").await, 1);
    assert_eq!(count("stripe_events").await, 1);
    assert!(user.is_subscribed().await?);

    assert_eq!(broadcasts.broadcast_named("FlashMessage").len(), 1);
    broadcasts.assert_broadcasted_where::<FlashMessage>(|event| {
        event.channels == [format!("private-users.{}", user.id)] && event.payload["type"] == "success"
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn out_of_order_events_converge_on_the_latest_stripe_state(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let _broadcasts = broadcast::fake();

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions/sub_1",
            subscription_payload("sub_1", "cus_1", "active"),
        )
        .prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_2",
            "customer.subscription.updated",
            json!({ "id": "sub_1", "customer": "cus_1", "status": "active" })
        )
    )
    .assert_ok();

    deliver!(
        app,
        event(
            "evt_1",
            "customer.subscription.created",
            json!({ "id": "sub_1", "customer": "cus_1", "status": "incomplete" })
        )
    )
    .assert_ok();

    let subscription = Subscription::first_where(Subscription::stripe_id.eq("sub_1"))
        .await?
        .expect("synced");

    assert_eq!(subscription.stripe_status, "active");
    assert!(user.is_subscribed().await?);
    assert_eq!(count("subscriptions").await, 1);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn deleted_subscriptions_end_access(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let _broadcasts = broadcast::fake();
    create!(Subscription::factory() { user: &user, stripe_id: "sub_1" }).await?;

    let mut canceled = subscription_payload("sub_1", "cus_1", "canceled");
    canceled["ended_at"] = json!(laravel::now().timestamp().as_second() - 60);

    let _http = client::fake()
        .with("api.stripe.com/v1/subscriptions/sub_1", canceled)
        .prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_1",
            "customer.subscription.deleted",
            json!({ "id": "sub_1", "customer": "cus_1" })
        )
    )
    .assert_ok();

    assert!(!user.is_subscribed().await?);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn subscriptions_scheduled_to_cancel_keep_access_until_they_end(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let _broadcasts = broadcast::fake();

    let mut payload = subscription_payload("sub_1", "cus_1", "active");
    payload["cancel_at_period_end"] = json!(true);

    let _http = client::fake()
        .with("api.stripe.com/v1/subscriptions/sub_1", payload)
        .prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_1",
            "customer.subscription.updated",
            json!({ "id": "sub_1", "customer": "cus_1" })
        )
    )
    .assert_ok();

    let subscription = Subscription::first_where(Subscription::stripe_id.eq("sub_1"))
        .await?
        .expect("synced");

    assert!(subscription.ends_at.is_some());
    assert!(user.is_subscribed().await?);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn events_for_unknown_customers_never_match_by_email(app: Application) -> laravel::Result<()> {
    let bystander = User::factory().create().await?;
    let broadcasts = broadcast::fake();
    let http = client::fake().prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_1",
            "invoice.payment_failed",
            json!({ "customer": "cus_unknown", "customer_email": bystander.email, "subscription": "sub_1" })
        )
    )
    .assert_ok();

    http.assert_nothing_sent();
    broadcasts.assert_nothing_broadcasted();
    assert_eq!(count("subscriptions").await, 0);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn failed_payments_end_access_and_notify_the_user(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let broadcasts = broadcast::fake();
    create!(Subscription::factory() { user: &user, stripe_id: "sub_1" }).await?;

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions/sub_1",
            subscription_payload("sub_1", "cus_1", "past_due"),
        )
        .prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_1",
            "invoice.payment_failed",
            json!({ "customer": "cus_1", "parent": { "subscription_details": { "subscription": "sub_1" } } })
        )
    )
    .assert_ok();

    let subscription = Subscription::first_where(Subscription::stripe_id.eq("sub_1"))
        .await?
        .expect("synced");

    assert_eq!(subscription.stripe_status, "past_due");
    assert!(!user.is_subscribed().await?);

    broadcasts.assert_broadcasted_where::<FlashMessage>(|event| {
        event.channels == [format!("private-users.{}", user.id)] && event.payload["type"] == "error"
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn completed_checkouts_activate_the_subscription_and_expire_other_sessions(
    app: Application,
) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let _broadcasts = broadcast::fake();
    let paid = open_checkout(&user, "cs_paid").await?;
    let abandoned = open_checkout(&user, "cs_abandoned").await?;

    let http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions/sub_1",
            subscription_payload("sub_1", "cus_1", "active"),
        )
        .with(
            "api.stripe.com/v1/checkout/sessions/cs_paid",
            json!({
                "id": "cs_paid",
                "status": "complete",
                "payment_status": "paid",
                "customer": "cus_1",
                "subscription": "sub_1"
            }),
        )
        .with(
            "api.stripe.com/v1/checkout/sessions/cs_abandoned/expire",
            json!({ "status": "expired" }),
        )
        .prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_1",
            "checkout.session.completed",
            json!({
                "id": "cs_paid",
                "customer": "cus_1",
                "subscription": "sub_1",
                "payment_status": "paid",
                "metadata": { "checkout_id": paid.id.to_string() }
            })
        )
    )
    .assert_ok();

    assert_eq!(paid.fresh().await?.expect("kept").status, CheckoutStatus::Complete);
    assert_eq!(abandoned.fresh().await?.expect("kept").status, CheckoutStatus::Expired);
    assert!(user.is_subscribed().await?);

    http.assert_sent(|request| request.url().ends_with("/cs_abandoned/expire") && request.method() == Method::POST);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn async_payment_failures_mark_the_checkout_and_notify_the_user(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let broadcasts = broadcast::fake();
    let checkout = open_checkout(&user, "cs_1").await?;

    deliver!(
        app,
        event(
            "evt_1",
            "checkout.session.async_payment_failed",
            json!({ "id": "cs_1", "customer": "cus_1" })
        )
    )
    .assert_ok();

    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Failed);
    broadcasts.assert_broadcasted_where::<FlashMessage>(|event| event.payload["type"] == "error");

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn expired_checkout_sessions_are_closed_locally(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let checkout = open_checkout(&user, "cs_1").await?;

    deliver!(app, event("evt_1", "checkout.session.expired", json!({ "id": "cs_1" }))).assert_ok();

    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Expired);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn transient_failures_are_retried_by_stripe(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let _broadcasts = broadcast::fake();
    let delivery = event(
        "evt_1",
        "customer.subscription.created",
        json!({ "id": "sub_1", "customer": "cus_1" }),
    );

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions/sub_1",
            client::sequence()
                .push(500)
                .push(subscription_payload("sub_1", "cus_1", "active")),
        )
        .prevent_stray_requests();

    deliver!(app, delivery).assert_status(500);

    assert_eq!(count("stripe_events").await, 0);
    assert_eq!(count("subscriptions").await, 0);

    deliver!(app, delivery).assert_ok();

    assert_eq!(count("stripe_events").await, 1);
    assert!(user.is_subscribed().await?);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn customer_updates_refresh_the_payment_method(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/payment_methods/pm_1",
            json!({ "id": "pm_1", "card": { "brand": "visa", "last4": "4242" } }),
        )
        .prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_1",
            "customer.updated",
            json!({ "id": "cus_1", "invoice_settings": { "default_payment_method": "pm_1" } })
        )
    )
    .assert_ok();

    let user = user.fresh().await?.expect("user");

    assert_eq!(user.pm_type.as_deref(), Some("visa"));
    assert_eq!(user.pm_last_four.as_deref(), Some("4242"));

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn deleted_customers_are_detached_from_the_user(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    create!(Subscription::factory() { user: &user }).await?;

    deliver!(app, event("evt_1", "customer.deleted", json!({ "id": "cus_1" }))).assert_ok();

    let user = user.fresh().await?.expect("user");

    assert!(user.stripe_id.is_none());
    assert!(!user.is_subscribed().await?);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn deleting_the_account_cancels_stripe_subscriptions_first(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;

    let http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions?*",
            json!({ "has_more": false, "data": [{ "id": "sub_1" }, { "id": "sub_2" }] }),
        )
        .with(
            "api.stripe.com/v1/subscriptions/sub_1",
            json!({ "id": "sub_1", "status": "canceled" }),
        )
        .with(
            "api.stripe.com/v1/subscriptions/sub_2",
            json!({ "id": "sub_2", "status": "canceled" }),
        )
        .prevent_stray_requests();

    app.delete("/settings/profile")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_redirect_to("/");

    assert!(User::find(user.id).await?.is_none());

    http.assert_sent(|request| request.method() == Method::GET && request.url().contains("customer=cus_1"));
    http.assert_sent(|request| {
        request.method() == Method::DELETE && request.url().ends_with("/v1/subscriptions/sub_1")
    });
    http.assert_sent(|request| {
        request.method() == Method::DELETE && request.url().ends_with("/v1/subscriptions/sub_2")
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_account_is_kept_when_stripe_cannot_cancel_the_subscription(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;

    let _http = client::fake()
        .with("api.stripe.com/v1/subscriptions?*", 500)
        .prevent_stray_requests();

    app.delete("/settings/profile")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_status(500);

    assert!(User::find(user.id).await?.is_some());

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn deleting_an_account_without_a_customer_never_calls_stripe(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = client::fake().prevent_stray_requests();

    app.delete("/settings/profile")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_redirect_to("/");

    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn deleting_a_user_removes_their_billing_records(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    create!(Subscription::factory() { user: &user }).await?;
    open_checkout(&user, "cs_1").await?;

    user.delete().await?;

    assert_eq!(count("subscriptions").await, 0);
    assert_eq!(count("checkouts").await, 0);

    Ok(())
}

fn session_endpoint(session_id: &'static str, status: &'static str, payment_status: &'static str) -> Value {
    json!({
        "id": session_id,
        "status": status,
        "payment_status": payment_status,
        "customer": "cus_1",
        "client_secret": format!("{session_id}_secret")
    })
}

#[laravel::test(app = billing_app)]
async fn signed_out_visitors_cannot_create_checkout_sessions(app: Application) {
    app.post("/checkout/sessions")
        .json(json!({ "price_id": "price_pro" }))
        .await
        .assert_unauthorized();
}

#[laravel::test(app = billing_app)]
async fn unverified_users_cannot_use_the_return_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.get("/checkout/return?session_id=cs_1")
        .acting_as(&user)
        .await
        .assert_redirect_to("/verify-email");

    Ok(())
}

#[laravel::test]
async fn without_stripe_keys_the_page_renders_and_sessions_are_unavailable(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    product("price_pro").await?;

    let http = client::fake().prevent_stray_requests();

    app.get("/checkout")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("checkout/Index")
        .equals("stripeKey", Value::Null);

    app.post("/checkout/sessions")
        .acting_as(&user)
        .json(json!({ "price_id": "price_pro" }))
        .await
        .assert_status(503);

    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn unfinished_subscriptions_block_a_second_checkout_but_canceled_ones_do_not(
    app: Application,
) -> laravel::Result<()> {
    product("price_pro").await?;

    for status in ["past_due", "unpaid", "paused", "incomplete"] {
        let user = customer(&format!("cus_{status}")).await?;
        create!(Subscription::factory() { user: &user, stripe_status: status }).await?;

        let http = client::fake().prevent_stray_requests();

        app.post("/checkout/sessions")
            .acting_as(&user)
            .json(json!({ "price_id": "price_pro" }))
            .await
            .assert_status(409)
            .assert_json(json!({ "redirect": "/billing" }));

        http.assert_nothing_sent();
        assert!(user.has_open_subscription().await?, "{status}");
    }

    let former = customer("cus_former").await?;
    create!(Subscription::factory() { user: &former, stripe_status: "canceled" }).await?;
    create!(Subscription::factory() { user: &former, stripe_status: "incomplete_expired" }).await?;

    let _http = client::fake()
        .with("api.stripe.com/v1/subscriptions?*", no_subscriptions())
        .with("api.stripe.com/v1/checkout/sessions", embedded_session("cs_again"))
        .prevent_stray_requests();

    app.post("/checkout/sessions")
        .acting_as(&former)
        .json(json!({ "price_id": "price_pro" }))
        .await
        .assert_ok()
        .assert_json(json!({ "clientSecret": "cs_again_secret" }));

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_session_paid_before_its_webhook_is_never_expired_or_repeated(app: Application) -> laravel::Result<()> {
    product("price_pro").await?;

    for (payment_status, expected) in [("paid", CheckoutStatus::Complete), ("unpaid", CheckoutStatus::Pending)] {
        let user = customer(&format!("cus_{payment_status}")).await?;

        let checkout = open_checkout(&user, &format!("cs_{payment_status}")).await?;

        let http = client::fake()
            .with(
                "api.stripe.com/v1/checkout/sessions/*",
                session_endpoint(
                    if payment_status == "paid" {
                        "cs_paid"
                    } else {
                        "cs_unpaid"
                    },
                    "complete",
                    payment_status,
                ),
            )
            .prevent_stray_requests();

        app.post("/checkout/sessions")
            .acting_as(&user)
            .json(json!({ "price_id": "price_pro" }))
            .await
            .assert_status(409)
            .assert_json(json!({ "redirect": "/billing" }));

        assert_eq!(checkout.fresh().await?.expect("kept").status, expected);
        http.assert_not_sent(|request| request.method() == Method::POST);
    }

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_pending_checkout_blocks_a_new_one_without_calling_stripe(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    product("price_pro").await?;

    let mut checkout = open_checkout(&user, "cs_1").await?;
    checkout.advance(CheckoutStatus::Pending).await?;

    let http = client::fake().prevent_stray_requests();

    app.post("/checkout/sessions")
        .acting_as(&user)
        .json(json!({ "price_id": "price_pro" }))
        .await
        .assert_status(409);

    http.assert_nothing_sent();
    assert_eq!(count("checkouts").await, 1);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_subscription_at_stripe_blocks_checkout_before_its_webhook_arrives(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    product("price_pro").await?;

    let http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions?*",
            json!({ "has_more": false, "data": [
                { "id": "sub_old", "status": "canceled" },
                { "id": "sub_live", "status": "past_due" }
            ] }),
        )
        .prevent_stray_requests();

    app.post("/checkout/sessions")
        .acting_as(&user)
        .json(json!({ "price_id": "price_pro" }))
        .await
        .assert_status(409)
        .assert_json(json!({ "redirect": "/billing" }));

    http.assert_not_sent(|request| request.method() == Method::POST);
    assert_eq!(count("subscriptions").await, 0);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_failed_expire_keeps_the_checkout_open_and_fails_the_request(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    product("price_team").await?;
    let old = open_checkout(&user, "cs_old").await?;

    let _http = client::fake()
        .with("api.stripe.com/v1/subscriptions?*", no_subscriptions())
        .with("api.stripe.com/v1/checkout/sessions/cs_old*", |request: &Request| {
            if request.method() == Method::POST {
                client::response().status(500).json(json!({ "error": "boom" }))
            } else {
                client::response().json(embedded_session("cs_old"))
            }
        })
        .prevent_stray_requests();

    app.post("/checkout/sessions")
        .acting_as(&user)
        .json(json!({ "price_id": "price_team" }))
        .await
        .assert_status(500);

    assert_eq!(old.fresh().await?.expect("kept").status, CheckoutStatus::Open);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn an_expire_that_loses_to_a_payment_settles_instead_of_expiring(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    product("price_team").await?;
    let old = open_checkout(&user, "cs_old").await?;

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/checkout/sessions/cs_old*",
            client::sequence()
                .push(embedded_session("cs_old"))
                .push(client::response().status(400).json(json!({ "error": "complete" })))
                .push(session_endpoint("cs_old", "complete", "paid")),
        )
        .prevent_stray_requests();

    app.post("/checkout/sessions")
        .acting_as(&user)
        .json(json!({ "price_id": "price_team" }))
        .await
        .assert_status(409);

    assert_eq!(old.fresh().await?.expect("kept").status, CheckoutStatus::Complete);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn checkout_statuses_only_move_forward(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let mut checkout = open_checkout(&user, "cs_1").await?;

    assert!(checkout.advance(CheckoutStatus::Failed).await?);
    assert!(!checkout.advance(CheckoutStatus::Pending).await?);
    assert!(!checkout.advance(CheckoutStatus::Expired).await?);
    assert_eq!(checkout.status, CheckoutStatus::Failed);

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/checkout/sessions/cs_1",
            session_endpoint("cs_1", "complete", "unpaid"),
        )
        .prevent_stray_requests();

    app.get("/checkout/return?session_id=cs_1")
        .acting_as(&user)
        .await
        .assert_redirect_to("/dashboard");

    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Failed);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_late_completed_event_never_downgrades_a_complete_checkout(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let _broadcasts = broadcast::fake();
    let mut checkout = open_checkout(&user, "cs_1").await?;
    checkout.advance(CheckoutStatus::Complete).await?;

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/checkout/sessions/cs_1",
            session_endpoint("cs_1", "complete", "unpaid"),
        )
        .prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_1",
            "checkout.session.completed",
            json!({ "id": "cs_1", "customer": "cus_1" })
        )
    )
    .assert_ok();

    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Complete);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn zero_cost_completions_are_complete_without_a_processing_notice(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let broadcasts = broadcast::fake();
    let checkout = open_checkout(&user, "cs_1").await?;

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/checkout/sessions/cs_1",
            session_endpoint("cs_1", "complete", "no_payment_required"),
        )
        .prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_1",
            "checkout.session.completed",
            json!({ "id": "cs_1", "customer": "cus_1" })
        )
    )
    .assert_ok();

    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Complete);
    broadcasts.assert_nothing_broadcasted();

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_cleared_async_payment_completes_the_pending_checkout(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let _broadcasts = broadcast::fake();
    let mut checkout = open_checkout(&user, "cs_1").await?;
    checkout.advance(CheckoutStatus::Pending).await?;

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/checkout/sessions/cs_1",
            json!({
                "id": "cs_1",
                "status": "complete",
                "payment_status": "paid",
                "customer": "cus_1",
                "subscription": "sub_1"
            }),
        )
        .with(
            "api.stripe.com/v1/subscriptions/sub_1",
            subscription_payload("sub_1", "cus_1", "active"),
        )
        .prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_1",
            "checkout.session.async_payment_succeeded",
            json!({ "id": "cs_1", "customer": "cus_1" })
        )
    )
    .assert_ok();

    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Complete);
    assert!(user.is_subscribed().await?);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn an_incomplete_subscription_that_activates_notifies_the_user(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let broadcasts = broadcast::fake();
    create!(Subscription::factory() { user: &user, stripe_id: "sub_1", stripe_status: "incomplete" }).await?;

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions/sub_1",
            subscription_payload("sub_1", "cus_1", "active"),
        )
        .prevent_stray_requests();

    deliver!(
        app,
        event(
            "evt_1",
            "customer.subscription.updated",
            json!({ "id": "sub_1", "customer": "cus_1" })
        )
    )
    .assert_ok();

    broadcasts.assert_broadcasted_where::<FlashMessage>(|event| event.payload["type"] == "success");

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn a_deleted_customer_gets_a_fresh_idempotency_key_and_open_sessions_expire(
    app: Application,
) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    product("price_pro").await?;
    let open = open_checkout(&user, "cs_1").await?;
    let old_key = user.stripe_customer_key;

    deliver!(app, event("evt_1", "customer.deleted", json!({ "id": "cus_1" }))).assert_ok();

    let reloaded = user.fresh().await?.expect("user");

    assert!(reloaded.stripe_id.is_none());
    assert_ne!(reloaded.stripe_customer_key, old_key);
    assert_eq!(open.fresh().await?.expect("kept").status, CheckoutStatus::Expired);

    let http = client::fake()
        .with("api.stripe.com/v1/customers", json!({ "id": "cus_2" }))
        .with("api.stripe.com/v1/subscriptions?*", no_subscriptions())
        .with("api.stripe.com/v1/checkout/sessions", embedded_session("cs_2"))
        .prevent_stray_requests();

    app.post("/checkout/sessions")
        .acting_as(&reloaded)
        .json(json!({ "price_id": "price_pro" }))
        .await
        .assert_ok();

    http.assert_sent(|request| {
        request.url().ends_with("/v1/customers")
            && request.has_header("idempotency-key", &reloaded.stripe_customer_key.to_string())
            && !request.has_header("idempotency-key", &old_key.to_string())
    });

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn every_stripe_call_carries_the_pinned_version(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;

    let http = client::fake()
        .with(
            "api.stripe.com/v1/billing_portal/sessions",
            json!({ "url": "https://billing.stripe.com/p/session/x" }),
        )
        .prevent_stray_requests();

    app.get("/billing").acting_as(&user).await.assert_redirect();

    http.assert_sent(|request| request.has_header("stripe-version", "2026-03-25.dahlia"));

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn deleting_the_account_expires_open_sessions_before_canceling_subscriptions(
    app: Application,
) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    open_checkout(&user, "cs_open").await?;

    let http = client::fake()
        .with(
            "api.stripe.com/v1/checkout/sessions/cs_open/expire",
            json!({ "id": "cs_open", "status": "expired" }),
        )
        .with(
            "api.stripe.com/v1/subscriptions?*",
            json!({ "has_more": false, "data": [{ "id": "sub_1" }] }),
        )
        .with("api.stripe.com/v1/subscriptions/sub_1", json!({ "id": "sub_1" }))
        .prevent_stray_requests();

    app.delete("/settings/profile")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_redirect_to("/");

    assert!(User::find(user.id).await?.is_none());

    let urls: Vec<String> = http.sent().iter().map(|request| request.url().to_owned()).collect();
    let expired = urls
        .iter()
        .position(|url| url.ends_with("/cs_open/expire"))
        .expect("expired");
    let listed = urls
        .iter()
        .position(|url| url.contains("/v1/subscriptions?"))
        .expect("listed");
    let canceled = urls
        .iter()
        .position(|url| url.ends_with("/v1/subscriptions/sub_1"))
        .expect("canceled");

    assert!(expired < listed && listed < canceled);

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn the_account_is_kept_when_an_open_session_cannot_be_expired(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;
    let checkout = open_checkout(&user, "cs_open").await?;

    let http = client::fake()
        .with("api.stripe.com/v1/checkout/sessions/cs_open*", |request: &Request| {
            if request.method() == Method::POST {
                client::response().status(500).json(json!({ "error": "boom" }))
            } else {
                client::response().json(embedded_session("cs_open"))
            }
        })
        .prevent_stray_requests();

    app.delete("/settings/profile")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_status(500);

    assert!(User::find(user.id).await?.is_some());
    assert_eq!(checkout.fresh().await?.expect("kept").status, CheckoutStatus::Open);
    http.assert_not_sent(|request| request.url().contains("/v1/subscriptions"));

    Ok(())
}

#[laravel::test(app = billing_app)]
async fn an_already_canceled_subscription_does_not_block_account_deletion(app: Application) -> laravel::Result<()> {
    let user = customer("cus_1").await?;

    let _http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions?*",
            json!({ "has_more": false, "data": [{ "id": "sub_1" }] }),
        )
        .with(
            "api.stripe.com/v1/subscriptions/sub_1",
            client::response().status(404).json(json!({ "error": "missing" })),
        )
        .prevent_stray_requests();

    app.delete("/settings/profile")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_redirect_to("/");

    assert!(User::find(user.id).await?.is_none());

    Ok(())
}
