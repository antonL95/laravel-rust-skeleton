use laravel::db::{self, values};
use laravel::model::update;
use serde_json::Value;
use tracing::warn;

use crate::actions::billing::checkout::{expire_open_checkouts, is_paid, settle};
use crate::actions::billing::subscriptions::sync_subscription;
use crate::events::{FlashMessage, FlashMessageType};
use crate::models::{Checkout, CheckoutStatus, Subscription, User};
use crate::services::stripe::Stripe;

const HANDLED_EVENTS: [&str; 10] = [
    "checkout.session.completed",
    "checkout.session.async_payment_succeeded",
    "checkout.session.async_payment_failed",
    "checkout.session.expired",
    "customer.subscription.created",
    "customer.subscription.updated",
    "customer.subscription.deleted",
    "customer.updated",
    "customer.deleted",
    "invoice.payment_failed",
];

pub async fn handle_event(stripe: &Stripe, event: &Value) -> laravel::Result<()> {
    let event_id = event["id"]
        .as_str()
        .ok_or_else(|| laravel::abort_with(400, "The event has no id."))?;

    let kind = event["type"]
        .as_str()
        .ok_or_else(|| laravel::abort_with(400, "The event has no type."))?;

    if !HANDLED_EVENTS.contains(&kind) {
        return Ok(());
    }

    let notices = db::transaction(async |_| {
        let now = laravel::now().timestamp();

        let recorded = db::table("stripe_events")
            .insert_or_ignore([values! {
                stripe_event_id: event_id,
                event_type: kind,
                processed_at: now,
                created_at: now,
                updated_at: now,
            }])
            .await?;

        if recorded == 0 {
            return Ok(Vec::new());
        }

        apply(stripe, kind, &event["data"]["object"]).await
    })
    .await?;

    for notice in notices {
        if let Err(error) = notice.dispatch().await {
            warn!(event_id, %error, "could not dispatch the billing notice");
        }
    }

    Ok(())
}

async fn apply(stripe: &Stripe, kind: &str, object: &Value) -> laravel::Result<Vec<FlashMessage>> {
    match kind {
        "checkout.session.completed" | "checkout.session.async_payment_succeeded" => {
            checkout_completed(stripe, object).await
        }
        "checkout.session.async_payment_failed" => checkout_failed(object).await,
        "checkout.session.expired" => checkout_expired(object).await,
        "customer.subscription.created" | "customer.subscription.updated" | "customer.subscription.deleted" => {
            subscription_changed(stripe, kind, object).await
        }
        "customer.updated" => customer_updated(stripe, object).await,
        "customer.deleted" => customer_deleted(object).await,
        "invoice.payment_failed" => payment_failed(stripe, object).await,
        _ => Ok(Vec::new()),
    }
}

async fn checkout_completed(stripe: &Stripe, event_session: &Value) -> laravel::Result<Vec<FlashMessage>> {
    let Some(user) = locked_user_for_customer(event_session["customer"].as_str()).await? else {
        return Ok(Vec::new());
    };

    let Some(session_id) = event_session["id"].as_str() else {
        return Ok(Vec::new());
    };

    let session = stripe.retrieve_checkout_session(session_id).await?;
    let paid = is_paid(&session);

    if session["status"] == "complete"
        && let Some(mut checkout) = checkout_for(&user, event_session).await?
    {
        settle(&mut checkout, &session).await?;
    }

    let subscription_id = session["subscription"]
        .as_str()
        .or_else(|| session["subscription"]["id"].as_str());

    if let Some(subscription_id) = subscription_id {
        let payload = stripe.retrieve_subscription(subscription_id).await?;
        let subscription = sync_subscription(&user, &payload).await?;

        if subscription.is_valid() {
            expire_open_checkouts(stripe, &user).await?;
        }
    }

    if paid {
        return Ok(Vec::new());
    }

    Ok(vec![notice(
        &user,
        FlashMessageType::Info,
        "Payment processing",
        "We will confirm your subscription as soon as the payment clears.",
    )])
}

async fn checkout_failed(session: &Value) -> laravel::Result<Vec<FlashMessage>> {
    let Some(user) = locked_user_for_customer(session["customer"].as_str()).await? else {
        return Ok(Vec::new());
    };

    if let Some(mut checkout) = checkout_for(&user, session).await? {
        checkout.advance(CheckoutStatus::Failed).await?;
    }

    Ok(vec![notice(
        &user,
        FlashMessageType::Error,
        "Payment failed",
        "Your payment did not go through. Please try again with another payment method.",
    )])
}

async fn checkout_expired(session: &Value) -> laravel::Result<Vec<FlashMessage>> {
    let Some(session_id) = session["id"].as_str() else {
        return Ok(Vec::new());
    };

    let Some(checkout) = Checkout::first_where(Checkout::stripe_session_id.eq(session_id)).await? else {
        return Ok(Vec::new());
    };

    let Some(user) = User::query()
        .filter(User::id.eq(checkout.user_id))
        .lock_for_update()
        .first()
        .await?
    else {
        return Ok(Vec::new());
    };

    if let Some(mut checkout) = checkout_for(&user, session).await? {
        checkout.advance(CheckoutStatus::Expired).await?;
    }

    Ok(Vec::new())
}

async fn subscription_changed(stripe: &Stripe, kind: &str, object: &Value) -> laravel::Result<Vec<FlashMessage>> {
    let Some(user) = locked_user_for_customer(object["customer"].as_str()).await? else {
        return Ok(Vec::new());
    };

    let Some(subscription_id) = object["id"].as_str() else {
        return Ok(Vec::new());
    };

    let was_valid = Subscription::first_where(Subscription::stripe_id.eq(subscription_id))
        .await?
        .is_some_and(|subscription| subscription.is_valid());

    let payload = stripe.retrieve_subscription(subscription_id).await?;
    let subscription = sync_subscription(&user, &payload).await?;

    if subscription.is_valid() {
        expire_open_checkouts(stripe, &user).await?;
    }

    let notice = if kind == "customer.subscription.deleted" {
        Some(notice(
            &user,
            FlashMessageType::Info,
            "Subscription ended",
            "Your subscription has ended.",
        ))
    } else if subscription.is_valid() && !was_valid {
        Some(notice(
            &user,
            FlashMessageType::Success,
            "Subscription active",
            "Thanks for subscribing.",
        ))
    } else {
        None
    };

    Ok(notice.into_iter().collect())
}

async fn customer_updated(stripe: &Stripe, customer: &Value) -> laravel::Result<Vec<FlashMessage>> {
    let Some(mut user) = locked_user_for_customer(customer["id"].as_str()).await? else {
        return Ok(Vec::new());
    };

    let method = &customer["invoice_settings"]["default_payment_method"];

    let payment_method_id = method.as_str().or_else(|| method["id"].as_str());

    let (pm_type, pm_last_four) = match payment_method_id {
        Some(id) => {
            let payment_method = stripe.retrieve_payment_method(id).await?;

            (
                payment_method["card"]["brand"].as_str().map(str::to_owned),
                payment_method["card"]["last4"].as_str().map(str::to_owned),
            )
        }
        None => (None, None),
    };

    update!(user { pm_type, pm_last_four }).await?;

    Ok(Vec::new())
}

async fn customer_deleted(customer: &Value) -> laravel::Result<Vec<FlashMessage>> {
    let Some(mut user) = locked_user_for_customer(customer["id"].as_str()).await? else {
        return Ok(Vec::new());
    };

    update!(Checkout::query().filter(
        Checkout::user_id.eq(user.id) & Checkout::status.eq(CheckoutStatus::Open)
    ) {
        status: CheckoutStatus::Expired,
    })
    .await?;

    update!(Subscription::query().filter(
        Subscription::user_id.eq(user.id) & Subscription::stripe_status.ne("canceled")
    ) {
        stripe_status: "canceled",
        ends_at: laravel::now(),
    })
    .await?;

    update!(user {
        stripe_id: None::<String>,
        pm_type: None::<String>,
        pm_last_four: None::<String>,
        stripe_customer_key: laravel::str::uuid7(),
    })
    .await?;

    Ok(Vec::new())
}

async fn payment_failed(stripe: &Stripe, invoice: &Value) -> laravel::Result<Vec<FlashMessage>> {
    let Some(user) = locked_user_for_customer(invoice["customer"].as_str()).await? else {
        return Ok(Vec::new());
    };

    let subscription_id = invoice["parent"]["subscription_details"]["subscription"]
        .as_str()
        .or_else(|| invoice["subscription"].as_str());

    if let Some(subscription_id) = subscription_id {
        let payload = stripe.retrieve_subscription(subscription_id).await?;
        sync_subscription(&user, &payload).await?;
    }

    Ok(vec![notice(
        &user,
        FlashMessageType::Error,
        "Payment failed",
        "We could not charge your payment method. Please update it to keep your subscription.",
    )])
}

async fn locked_user_for_customer(customer: Option<&str>) -> laravel::Result<Option<User>> {
    let Some(customer) = customer.filter(|customer| !customer.is_empty()) else {
        return Ok(None);
    };

    User::query()
        .filter(User::stripe_id.eq(customer))
        .lock_for_update()
        .first()
        .await
}

async fn checkout_for(user: &User, session: &Value) -> laravel::Result<Option<Checkout>> {
    let by_metadata = match session["metadata"]["checkout_id"]
        .as_str()
        .and_then(|id| id.parse::<i64>().ok())
    {
        Some(id) => Checkout::first_where(Checkout::id.eq(id) & Checkout::user_id.eq(user.id)).await?,
        None => None,
    };

    if by_metadata.is_some() {
        return Ok(by_metadata);
    }

    match session["id"].as_str() {
        Some(session_id) => {
            Checkout::first_where(Checkout::stripe_session_id.eq(session_id) & Checkout::user_id.eq(user.id)).await
        }
        None => Ok(None),
    }
}

fn notice(user: &User, kind: FlashMessageType, title: &str, description: &str) -> FlashMessage {
    FlashMessage {
        user_id: user.id,
        kind,
        title: title.to_owned(),
        description: Some(description.to_owned()),
    }
}
