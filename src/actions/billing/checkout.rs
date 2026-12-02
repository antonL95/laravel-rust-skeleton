use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::Value;
use tracing::warn;

use crate::models::{Checkout, CheckoutStatus, StripeProduct, User};
use crate::services::stripe::{Params, Stripe};

pub enum CheckoutStart {
    Started(String),
    AlreadySubscribed,
}

enum Prepared {
    Started(String),
    AlreadySubscribed,
    Create(Checkout),
}

pub async fn ensure_customer(stripe: &Stripe, user: &User) -> laravel::Result<String> {
    db::transaction(async |_| {
        let mut locked = lock(user).await?;

        if let Some(customer) = &locked.stripe_id {
            return Ok(customer.clone());
        }

        let customer = stripe
            .create_customer(
                vec![
                    ("email".into(), locked.email.clone()),
                    ("name".into(), locked.name.clone()),
                    ("metadata[user_id]".into(), locked.id.to_string()),
                ],
                &locked.stripe_customer_key.to_string(),
            )
            .await?;

        let customer = customer["id"]
            .as_str()
            .ok_or_else(|| laravel::Error::msg("Stripe customer response has no id"))?
            .to_owned();

        update!(locked {
            stripe_id: customer.clone()
        })
        .await?;

        Ok(customer)
    })
    .await
}

pub async fn start_checkout(stripe: &Stripe, user: &User, product: &StripeProduct) -> laravel::Result<CheckoutStart> {
    let customer = ensure_customer(stripe, user).await?;

    let checkout = match prepare(stripe, user, product).await? {
        Prepared::Started(client_secret) => return Ok(CheckoutStart::Started(client_secret)),
        Prepared::AlreadySubscribed => return Ok(CheckoutStart::AlreadySubscribed),
        Prepared::Create(checkout) => checkout,
    };

    let session = stripe
        .create_checkout_session(
            checkout_params(&customer, user, &checkout),
            &checkout.idempotency_key.to_string(),
        )
        .await?;

    let session_id = session["id"]
        .as_str()
        .ok_or_else(|| laravel::Error::msg("Stripe checkout session has no id"))?
        .to_owned();

    let client_secret = session["client_secret"]
        .as_str()
        .ok_or_else(|| laravel::Error::msg("Stripe checkout session has no client secret"))?
        .to_owned();

    db::transaction(async |_| {
        let locked = lock(user).await?;

        let mut checkout = Checkout::find_or_fail(checkout.id).await?;

        update!(checkout {
            stripe_session_id: session_id
        })
        .await?;

        if locked.has_open_subscription().await? {
            expire_checkout(stripe, &mut checkout).await?;

            return Ok(CheckoutStart::AlreadySubscribed);
        }

        Ok(CheckoutStart::Started(client_secret))
    })
    .await
}

pub async fn expire_open_checkouts(stripe: &Stripe, user: &User) -> laravel::Result<()> {
    for mut checkout in open_checkouts(user).await? {
        expire_checkout(stripe, &mut checkout).await?;
    }

    Ok(())
}

pub async fn expire_checkout(stripe: &Stripe, checkout: &mut Checkout) -> laravel::Result<CheckoutStatus> {
    let Some(session_id) = checkout.stripe_session_id.clone() else {
        checkout.advance(CheckoutStatus::Expired).await?;

        return Ok(checkout.status);
    };

    let Err(error) = stripe.expire_checkout_session(&session_id).await else {
        checkout.advance(CheckoutStatus::Expired).await?;

        return Ok(checkout.status);
    };

    warn!(session_id, %error, "could not expire the Stripe checkout session");

    let Ok(session) = stripe.retrieve_checkout_session(&session_id).await else {
        return Err(error);
    };

    match session["status"].as_str() {
        Some("expired") => {
            checkout.advance(CheckoutStatus::Expired).await?;
        }
        Some("complete") => settle(checkout, &session).await?,
        _ => return Err(error),
    }

    Ok(checkout.status)
}

pub async fn settle(checkout: &mut Checkout, session: &Value) -> laravel::Result<()> {
    let status = if is_paid(session) {
        CheckoutStatus::Complete
    } else {
        CheckoutStatus::Pending
    };

    checkout.advance(status).await?;

    Ok(())
}

pub fn is_paid(session: &Value) -> bool {
    matches!(session["payment_status"].as_str(), Some("paid" | "no_payment_required"))
}

pub async fn lock(user: &User) -> laravel::Result<User> {
    User::query()
        .filter(User::id.eq(user.id))
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)
}

async fn prepare(stripe: &Stripe, user: &User, product: &StripeProduct) -> laravel::Result<Prepared> {
    db::transaction(async |_| {
        let locked = lock(user).await?;

        if locked.has_open_subscription().await? || has_pending_checkout(&locked).await? {
            return Ok(Prepared::AlreadySubscribed);
        }

        let mut reusable = None;
        let mut sessionless = None;

        for mut checkout in open_checkouts(&locked).await? {
            let Some(session_id) = checkout.stripe_session_id.clone() else {
                if sessionless.is_none() && checkout.price_id == product.price_id {
                    sessionless = Some(checkout);
                } else {
                    checkout.advance(CheckoutStatus::Expired).await?;
                }

                continue;
            };

            let session = stripe.retrieve_checkout_session(&session_id).await?;

            match session["status"].as_str() {
                Some("complete") => {
                    settle(&mut checkout, &session).await?;

                    return Ok(Prepared::AlreadySubscribed);
                }
                Some("expired") => {
                    checkout.advance(CheckoutStatus::Expired).await?;

                    continue;
                }
                _ => {}
            }

            let secret = session["client_secret"].as_str().map(str::to_owned);

            if reusable.is_none() && checkout.price_id == product.price_id && secret.is_some() {
                reusable = secret;

                continue;
            }

            let status = expire_checkout(stripe, &mut checkout).await?;

            if matches!(status, CheckoutStatus::Complete | CheckoutStatus::Pending) {
                return Ok(Prepared::AlreadySubscribed);
            }
        }

        if has_live_subscription_at_stripe(stripe, &locked).await? {
            return Ok(Prepared::AlreadySubscribed);
        }

        if let Some(client_secret) = reusable {
            return Ok(Prepared::Started(client_secret));
        }

        let checkout = match sessionless {
            Some(checkout) => checkout,
            None => {
                create!(Checkout {
                    user: &locked,
                    price_id: &product.price_id,
                })
                .await?
            }
        };

        Ok(Prepared::Create(checkout))
    })
    .await
}

async fn open_checkouts(user: &User) -> laravel::Result<Vec<Checkout>> {
    Checkout::query()
        .filter(Checkout::user_id.eq(user.id) & Checkout::status.eq(CheckoutStatus::Open))
        .order_by(Checkout::id.desc())
        .get()
        .await
}

async fn has_pending_checkout(user: &User) -> laravel::Result<bool> {
    Checkout::query()
        .filter(Checkout::user_id.eq(user.id) & Checkout::status.eq(CheckoutStatus::Pending))
        .exists()
        .await
}

async fn has_live_subscription_at_stripe(stripe: &Stripe, user: &User) -> laravel::Result<bool> {
    let Some(customer) = &user.stripe_id else {
        return Ok(false);
    };

    let subscriptions = stripe.list_subscriptions(customer).await?;

    Ok(subscriptions
        .iter()
        .any(|subscription| !matches!(subscription["status"].as_str(), Some("canceled" | "incomplete_expired"))))
}

fn checkout_params(customer: &str, user: &User, checkout: &Checkout) -> Params {
    let app_url = laravel::config().app.url.trim_end_matches('/').to_owned();

    vec![
        ("ui_mode".into(), "embedded_page".into()),
        ("mode".into(), "subscription".into()),
        ("customer".into(), customer.into()),
        ("line_items[0][price]".into(), checkout.price_id.clone()),
        ("line_items[0][quantity]".into(), "1".into()),
        ("allow_promotion_codes".into(), "true".into()),
        ("client_reference_id".into(), user.id.to_string()),
        ("metadata[checkout_id]".into(), checkout.id.to_string()),
        (
            "return_url".into(),
            format!("{app_url}/checkout/return?session_id={{CHECKOUT_SESSION_ID}}"),
        ),
    ]
}
