use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CheckoutStatus {
    Open,
    Pending,
    Complete,
    Failed,
    Expired,
}

#[model]
pub struct Checkout {
    pub id: i64,
    pub user_id: i64,
    pub stripe_session_id: Option<String>,
    pub price_id: String,
    #[default]
    pub status: CheckoutStatus,
    #[default]
    #[serde(skip)]
    pub idempotency_key: Uuid,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Checkout {
    pub async fn advance(&mut self, status: CheckoutStatus) -> laravel::Result<bool> {
        let from: Vec<CheckoutStatus> = match status {
            CheckoutStatus::Open => Vec::new(),
            CheckoutStatus::Pending | CheckoutStatus::Expired => vec![CheckoutStatus::Open],
            CheckoutStatus::Complete | CheckoutStatus::Failed => vec![CheckoutStatus::Open, CheckoutStatus::Pending],
        };

        let updated = update!(Checkout::query().filter(
            Checkout::id.eq(self.id) & Checkout::status.is_in(from)
        ) {
            status,
        })
        .await?;

        self.refresh().await?;

        Ok(updated > 0)
    }
}

#[factory(Checkout)]
pub struct CheckoutFactory;

impl CheckoutFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<Checkout> {
        create!(Checkout {
            user: User::factory(),
            price_id: format!("price_{}", laravel::str::random(14)),
            ..
        })
    }

    pub fn session(self, session_id: &str) -> Self {
        let session_id = session_id.to_owned();

        self.state(move |checkout, _| checkout.stripe_session_id(session_id.clone()))
    }
}
