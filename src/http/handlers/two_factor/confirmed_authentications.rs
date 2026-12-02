use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::auth::two_factor;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmTwoFactor {
    #[validate(required)]
    code: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<ConfirmTwoFactor>,
) -> laravel::Result<StatusCode> {
    if !two_factor::confirm(user.id, &form.code).await? {
        invalid!(code => "The provided two factor authentication code was invalid.");
    }

    Ok(StatusCode::NO_CONTENT)
}
