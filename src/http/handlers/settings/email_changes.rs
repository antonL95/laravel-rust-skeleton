use laravel::db;
use laravel::model::update;
use laravel::prelude::*;

use super::profiles;
use crate::actions::auth::email_hash;
use crate::models::User;

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Params((id, hash)): Params<(i64, String)>,
    request: Request,
) -> laravel::Result<Redirect> {
    if !request.has_valid_signature() {
        return Ok(invalid_link());
    }

    laravel::abort_unless(user.id == id, 403)?;

    let Some(pending) = user.pending_email.clone().filter(|pending| email_hash(pending) == hash) else {
        return Ok(invalid_link());
    };

    let promoted = update!(User::query().filter(User::id.eq(user.id) & User::pending_email.eq(&pending)) {
        email: &pending,
        email_verified_at: laravel::now(),
        pending_email: None,
    })
    .await;

    match promoted {
        Ok(0) => Ok(invalid_link()),
        Ok(_) => Ok(redirect!(profiles::edit).with("status", "Your email address has been updated.")),
        Err(error) if db::is_unique_violation(&error) => {
            update!(user { pending_email: None }).await?;

            Ok(redirect!(profiles::edit).with("status", "That email address is already in use."))
        }
        Err(error) => Err(error),
    }
}

pub async fn destroy(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect> {
    if user.pending_email.is_some() {
        update!(user { pending_email: None }).await?;
    }

    Ok(redirect!(profiles::edit).with("status", "Your email change was cancelled."))
}

fn invalid_link() -> Redirect {
    redirect!(profiles::edit).with("status", "That email change link is no longer valid.")
}
