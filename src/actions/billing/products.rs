use laravel::cache;
use laravel::db::{self, Json};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{PricingPlan, StripeProduct};
use crate::services::stripe::Stripe;

pub const CACHE_KEY: &str = "stripe-products";

pub async fn sync_products(stripe: &Stripe) -> laravel::Result<usize> {
    let mut prices = Vec::new();

    for product in stripe.list_products().await? {
        let Some(stripe_id) = product["id"].as_str() else {
            continue;
        };

        let price = &product["default_price"];

        let (Some(price_id), Some(amount), Some(currency)) = (
            price["id"].as_str(),
            price["unit_amount"].as_i64(),
            price["currency"].as_str(),
        ) else {
            continue;
        };

        let features: Vec<String> = product["marketing_features"]
            .as_array()
            .map(|features| {
                features
                    .iter()
                    .filter_map(|feature| feature["name"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();

        prices.push(SyncedProduct {
            stripe_id: stripe_id.to_owned(),
            name: product["name"].as_str().unwrap_or(stripe_id).to_owned(),
            description: product["description"].as_str().map(str::to_owned),
            price_id: price_id.to_owned(),
            amount,
            currency: currency.to_lowercase(),
            metadata: product.get("metadata").cloned().unwrap_or_else(|| json!({})),
            features: Json(features),
            recurring: price["recurring"].is_object(),
            interval: price["recurring"]["interval"].as_str().unwrap_or("month").to_owned(),
            interval_count: price["recurring"]["interval_count"].as_i64().unwrap_or(1) as i32,
            active: product["active"].as_bool().unwrap_or(true),
        });
    }

    let synced: Vec<String> = prices.iter().map(|product| product.stripe_id.clone()).collect();

    db::transaction(async |_| {
        for product in &prices {
            StripeProduct::update_or_create(
                StripeProduct::stripe_id.eq(product.stripe_id.as_str()),
                create!(StripeProduct {
                    name: &product.name,
                    description: product.description.clone(),
                    price_id: &product.price_id,
                    price: product.amount,
                    currency: &product.currency,
                    metadata: product.metadata.clone(),
                    features: product.features.clone(),
                    recurring: product.recurring,
                    interval: &product.interval,
                    interval_count: product.interval_count,
                    active: product.active,
                    ..
                }),
            )
            .await?;
        }

        update!(StripeProduct::query().filter(StripeProduct::stripe_id.is_not_in(synced.clone())) {
            active: false,
        })
        .await
    })
    .await?;

    cache::forget(CACHE_KEY).await?;

    Ok(synced.len())
}

struct SyncedProduct {
    stripe_id: String,
    name: String,
    description: Option<String>,
    price_id: String,
    amount: i64,
    currency: String,
    metadata: Value,
    features: Json<Vec<String>>,
    recurring: bool,
    interval: String,
    interval_count: i32,
    active: bool,
}

pub async fn fetch_products() -> laravel::Result<Vec<PricingPlan>> {
    cache::remember(CACHE_KEY, 10.minutes(), async || {
        let products = StripeProduct::query()
            .filter(StripeProduct::active.eq(true) & StripeProduct::recurring.eq(true))
            .order_by(StripeProduct::price.asc())
            .order_by(StripeProduct::id.asc())
            .get()
            .await?;

        Ok(products.iter().map(PricingPlan::from).collect())
    })
    .await
}
