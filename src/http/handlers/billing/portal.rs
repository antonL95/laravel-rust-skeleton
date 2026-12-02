use laravel::inertia;
use laravel::prelude::*;

use crate::http::handlers::{checkout::sessions, dashboard};
use crate::models::User;
use crate::services::stripe::Stripe;

pub async fn show(Authenticated(user): Authenticated<User>, stripe: Inject<Stripe>) -> laravel::Result<Response> {
    let Some(customer) = &user.stripe_id else {
        return Ok(redirect!(sessions::index).into_response());
    };

    let return_url = route!(dashboard::show)?;

    let session = stripe
        .create_portal_session(
            customer,
            &return_url,
            &format!("portal-{}-{}", user.id, laravel::str::uuid7()),
        )
        .await?;

    let url = session["url"]
        .as_str()
        .ok_or_else(|| laravel::Error::msg("Stripe portal session has no url"))?;

    Ok(inertia::location(url)?.into_response())
}
