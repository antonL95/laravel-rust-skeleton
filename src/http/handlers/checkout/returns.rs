use laravel::prelude::*;

use crate::actions::billing;
use crate::events::FlashToast;
use crate::http::handlers::{checkout::sessions, dashboard};
use crate::models::{Checkout, CheckoutStatus, User};
use crate::services::stripe::Stripe;

#[laravel::query]
pub struct CheckoutReturn {
    session_id: String,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    stripe: Inject<Stripe>,
    Query(query): Query<CheckoutReturn>,
) -> laravel::Result<Response> {
    let mut checkout = Checkout::first_where(
        Checkout::stripe_session_id.eq(query.session_id.as_str()) & Checkout::user_id.eq(user.id),
    )
    .await?
    .or_abort(404)?;

    let session = stripe.retrieve_checkout_session(&query.session_id).await?;

    laravel::abort_unless(
        session["customer"].as_str().is_some() && session["customer"].as_str() == user.stripe_id.as_deref(),
        404,
    )?;

    match session["status"].as_str() {
        Some("complete") => {}
        Some("expired") => {
            checkout.advance(CheckoutStatus::Expired).await?;

            return Ok(redirect!(sessions::index).into_response());
        }
        _ => return Ok(redirect!(sessions::index).into_response()),
    }

    billing::settle(&mut checkout, &session).await?;

    if billing::is_paid(&session) {
        FlashToast::success("Payment received")
            .description("Your subscription will be active in a moment.")
            .flash()?;
    } else {
        FlashToast::info("Payment processing")
            .description("We will confirm your subscription as soon as the payment clears.")
            .flash()?;
    }

    Ok(redirect!(dashboard::show).into_response())
}
