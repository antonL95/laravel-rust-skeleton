use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{Valid, invalid};
use serde_json::json;

use crate::actions::billing::{self, CheckoutStart};
use crate::models::{StripeProduct, User};
use crate::services::stripe::Stripe;

#[laravel::input]
#[validate(authenticated)]
pub struct NewCheckoutSession {
    #[validate(required, max_length(255))]
    price_id: String,
}

pub async fn index(stripe: Inject<Stripe>) -> laravel::Result<Page> {
    let pricing = billing::fetch_products().await?;

    Ok(inertia::render(
        "checkout/Index",
        props! {
            pricing => pricing,
            stripeKey => stripe.publishable_key(),
            currencyLocale => stripe.currency_locale(),
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    stripe: Inject<Stripe>,
    Valid(input): Valid<NewCheckoutSession>,
) -> laravel::Result<Response> {
    if user.has_open_subscription().await? {
        return Ok(already_subscribed());
    }

    let Some(product) = StripeProduct::purchasable(&input.price_id).await? else {
        invalid!(price_id => "The selected plan is not available.");
    };

    match billing::start_checkout(&stripe, &user, &product).await? {
        CheckoutStart::Started(client_secret) => Ok(Json(json!({ "clientSecret": client_secret })).into_response()),
        CheckoutStart::AlreadySubscribed => Ok(already_subscribed()),
    }
}

fn already_subscribed() -> Response {
    (StatusCode::CONFLICT, Json(json!({ "redirect": "/billing" }))).into_response()
}
