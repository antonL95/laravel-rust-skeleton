use laravel::auth::Auth;
use laravel::db::{self, col};
use laravel::inertia::{self, Inertia, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::ValidRequest;

use crate::actions::auth::{confirmed_within, request_email_change};
use crate::actions::billing;
use crate::http::handlers::welcome;
use crate::http::middleware::{STRICT_CONFIRMATION_MINUTES, confirmation_required};
use crate::models::User;
use crate::services::stripe::Stripe;

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateProfile {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email, ignore = user))]
    email: String,
}

pub async fn edit() -> Page {
    inertia::render("settings/Profile", props! {})
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    session: Session,
    form: ValidRequest<UpdateProfile>,
) -> laravel::Result<Response> {
    let changing_email = form.email != user.email;

    if changing_email && !confirmed_within(&session, STRICT_CONFIRMATION_MINUTES) {
        return Ok(confirmation_required(&session, form.request(), Some(route!(edit)?)));
    }

    if changing_email {
        rate_limit::attempt(&format!("email-change:{}", user.id), Limit::per_hour(5)).await??;
    }

    update!(user { name: &form.name }).await?;

    if !changing_email {
        return Ok(redirect!(edit).into_response());
    }

    request_email_change(&mut user, &form.email).await?;

    Ok(redirect!(edit)
        .with("status", "We sent a confirmation link to your new email address.")
        .into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    stripe: Inject<Stripe>,
    auth: Auth<User>,
    inertia: Inertia,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    if !confirmed_within(&session, STRICT_CONFIRMATION_MINUTES) {
        return Ok(confirmation_required(&session, &request, Some(route!(edit)?)));
    }

    db::transaction(async |_| {
        billing::release_account(&stripe, &user).await?;

        auth.logout().await?;

        inertia.clear_history();

        db::table("sessions")
            .filter(col("user_id").eq(user.id))
            .delete()
            .await?;

        user.delete().await
    })
    .await?;

    Ok(redirect!(welcome::show).into_response())
}
