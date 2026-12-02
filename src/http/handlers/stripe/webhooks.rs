use laravel::prelude::*;
use serde_json::Value;

use crate::actions::billing;
use crate::services::stripe::Stripe;

pub async fn store(stripe: Inject<Stripe>, request: Request) -> laravel::Result<StatusCode> {
    let payload = request.content().or_abort(400)?;
    let signature = request.header("stripe-signature").or_abort(400)?;

    laravel::abort_unless(stripe.verify_webhook(payload.as_ref(), signature), 400)?;

    let event: Value = serde_json::from_slice(payload.as_ref()).map_err(|_| laravel::abort(400))?;

    billing::handle_event(&stripe, &event).await?;

    Ok(StatusCode::OK)
}
