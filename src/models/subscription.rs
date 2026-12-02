use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::User;

pub const DEFAULT_TYPE: &str = "default";

#[model]
pub struct Subscription {
    pub id: i64,
    pub user_id: i64,
    #[column("type")]
    pub kind: String,
    pub stripe_id: String,
    pub stripe_status: String,
    pub stripe_price: Option<String>,
    pub quantity: Option<i32>,
    pub trial_ends_at: Option<Timestamp>,
    pub ends_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many]
    pub items: HasMany<SubscriptionItem>,
}

impl Subscription {
    pub fn is_valid(&self) -> bool {
        match self.stripe_status.as_str() {
            "active" | "trialing" => true,
            "canceled" => self.ends_at.is_some_and(|ends_at| ends_at > laravel::now().timestamp()),
            _ => false,
        }
    }
}

#[model]
pub struct SubscriptionItem {
    pub id: i64,
    pub subscription_id: i64,
    pub stripe_id: String,
    pub stripe_product: String,
    pub stripe_price: String,
    pub quantity: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub subscription: BelongsTo<Subscription>,
}

#[factory(Subscription)]
pub struct SubscriptionFactory;

impl SubscriptionFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<Subscription> {
        create!(Subscription {
            user: User::factory(),
            kind: DEFAULT_TYPE,
            stripe_id: format!("sub_{}", laravel::str::random(14)),
            stripe_status: "active",
            stripe_price: format!("price_{}", laravel::str::random(14)),
            quantity: 1,
            ..
        })
    }

    pub fn status(self, status: &str) -> Self {
        let status = status.to_owned();

        self.state(move |subscription, _| subscription.stripe_status(status.clone()))
    }

    pub fn ends_at(self, ends_at: Timestamp) -> Self {
        self.state(move |subscription, _| subscription.ends_at(ends_at))
    }
}
