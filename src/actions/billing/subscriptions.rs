use laravel::model::create;
use laravel::time::Timestamp;
use serde_json::Value;

use crate::actions::billing::checkout::{expire_open_checkouts, lock};
use crate::models::{DEFAULT_TYPE, Subscription, SubscriptionItem, User};
use crate::services::stripe::Stripe;

pub async fn sync_subscription(user: &User, payload: &Value) -> laravel::Result<Subscription> {
    let stripe_id = payload["id"]
        .as_str()
        .ok_or_else(|| laravel::Error::msg("Stripe subscription payload has no id"))?;

    let items = payload["items"]["data"].as_array().cloned().unwrap_or_default();
    let first_item = items.first();

    let stripe_status = payload["status"].as_str().unwrap_or("incomplete");
    let stripe_price = first_item
        .and_then(|item| item["price"]["id"].as_str())
        .map(str::to_owned);
    let quantity = first_item
        .and_then(|item| item["quantity"].as_i64())
        .map(|quantity| quantity as i32);
    let trial_ends_at = timestamp(&payload["trial_end"]);
    let ends_at = ends_at(payload, first_item);

    let subscription = Subscription::update_or_create(
        Subscription::stripe_id.eq(stripe_id),
        create!(Subscription {
            user,
            kind: DEFAULT_TYPE,
            stripe_status,
            stripe_price,
            quantity,
            trial_ends_at,
            ends_at,
            ..
        }),
    )
    .await?;

    let mut item_ids = Vec::new();

    for item in &items {
        let (Some(id), Some(price)) = (item["id"].as_str(), item["price"]["id"].as_str()) else {
            continue;
        };

        let product = item["price"]["product"]
            .as_str()
            .or_else(|| item["price"]["product"]["id"].as_str())
            .unwrap_or_default();

        let quantity = item["quantity"].as_i64().map(|quantity| quantity as i32);

        SubscriptionItem::update_or_create(
            SubscriptionItem::stripe_id.eq(id),
            create!(SubscriptionItem {
                subscription: &subscription,
                stripe_product: product,
                stripe_price: price,
                quantity,
                ..
            }),
        )
        .await?;

        item_ids.push(id.to_owned());
    }

    SubscriptionItem::query()
        .filter(SubscriptionItem::subscription_id.eq(subscription.id) & SubscriptionItem::stripe_id.is_not_in(item_ids))
        .delete()
        .await?;

    Ok(subscription)
}

pub async fn release_account(stripe: &Stripe, user: &User) -> laravel::Result<()> {
    let locked = lock(user).await?;

    expire_open_checkouts(stripe, &locked).await?;

    let Some(customer) = &locked.stripe_id else {
        return Ok(());
    };

    for subscription in stripe.list_subscriptions(customer).await? {
        if let Some(id) = subscription["id"].as_str() {
            stripe.cancel_subscription(id).await?;
        }
    }

    Ok(())
}

fn ends_at(payload: &Value, first_item: Option<&Value>) -> Option<Timestamp> {
    timestamp(&payload["ended_at"])
        .or_else(|| timestamp(&payload["cancel_at"]))
        .or_else(|| {
            let cancels_at_period_end = payload["cancel_at_period_end"].as_bool().unwrap_or(false);

            first_item
                .filter(|_| cancels_at_period_end)
                .and_then(|item| timestamp(&item["current_period_end"]))
        })
}

fn timestamp(value: &Value) -> Option<Timestamp> {
    value.as_i64().and_then(|seconds| Timestamp::from_second(seconds).ok())
}
