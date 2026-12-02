use laravel::db::Json;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[model]
pub struct StripeProduct {
    pub id: i64,
    pub stripe_id: String,
    pub name: String,
    pub description: Option<String>,
    pub price_id: String,
    pub price: i64,
    pub currency: String,
    #[default]
    pub metadata: Value,
    #[default]
    pub features: Json<Vec<String>>,
    #[default]
    pub recurring: bool,
    #[default]
    pub interval: String,
    #[default]
    pub interval_count: i32,
    #[default]
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl StripeProduct {
    pub async fn purchasable(price_id: &str) -> laravel::Result<Option<StripeProduct>> {
        Self::query()
            .filter(Self::price_id.eq(price_id) & Self::active.eq(true) & Self::recurring.eq(true))
            .first()
            .await
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PricingPlan {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub price_id: String,
    pub price: i64,
    pub currency: String,
    pub interval: String,
    pub interval_count: i32,
    pub features: Vec<String>,
}

impl From<&StripeProduct> for PricingPlan {
    fn from(product: &StripeProduct) -> Self {
        Self {
            id: product.id,
            name: product.name.clone(),
            description: product.description.clone(),
            price_id: product.price_id.clone(),
            price: product.price,
            currency: product.currency.clone(),
            interval: product.interval.clone(),
            interval_count: product.interval_count,
            features: product.features.0.clone(),
        }
    }
}

#[factory(StripeProduct)]
pub struct StripeProductFactory;

impl StripeProductFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<StripeProduct> {
        create!(StripeProduct {
            stripe_id: format!("prod_{}", laravel::str::random(14)),
            name: fake.word(),
            price_id: format!("price_{}", laravel::str::random(14)),
            price: 1900,
            currency: "usd",
            ..
        })
    }

    pub fn inactive(self) -> Self {
        self.state(|product, _| product.active(false))
    }

    pub fn one_time(self) -> Self {
        self.state(|product, _| product.recurring(false))
    }
}
