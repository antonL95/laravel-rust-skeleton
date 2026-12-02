use laravel::auth::Auth;
use laravel::db;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::auth::confirmed_within;
use crate::http::middleware::{STRICT_CONFIRMATION_MINUTES, confirmation_required};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePassword {
    #[serde(default)]
    current_password: Option<Password>,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn edit(Authenticated(user): Authenticated<User>) -> Page {
    inertia::render("settings/Password", props! { hasPassword => user.has_password() })
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    auth: Auth<User>,
    session: Session,
    form: ValidRequest<UpdatePassword>,
) -> laravel::Result<Response> {
    if user.has_password() {
        let Some(current) = &form.current_password else {
            invalid!(current_password => "The current password field is required.");
        };

        if !auth.check_password(current).await? {
            invalid!(current_password => "The provided password is incorrect.");
        }
    } else if !confirmed_within(&session, STRICT_CONFIRMATION_MINUTES) {
        return Ok(confirmation_required(&session, form.request(), Some(route!(edit)?)));
    }

    db::transaction(async |_| {
        update!(User::query().filter(User::id.eq(user.id)) { pending_email: None }).await?;

        auth.update_password(&form.password).await
    })
    .await?;

    Ok(redirect!(edit)
        .with("status", "Your password has been saved.")
        .into_response())
}
