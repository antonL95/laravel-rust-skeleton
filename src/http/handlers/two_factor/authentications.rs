use laravel::prelude::*;

use crate::actions::auth::two_factor;
use crate::models::User;

pub async fn store(Authenticated(user): Authenticated<User>) -> laravel::Result<StatusCode> {
    laravel::abort_unless(two_factor::enable(user.id).await?, 409)?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn destroy(Authenticated(user): Authenticated<User>) -> laravel::Result<StatusCode> {
    two_factor::disable(user.id).await?;

    Ok(StatusCode::NO_CONTENT)
}
