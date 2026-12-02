use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::Value;
use webauthn_rs::prelude::Webauthn;

use crate::actions::auth::passkeys;
use crate::models::{Passkey, PasskeyPolicy, PasskeyView, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewPasskey {
    #[validate(required, min_length(1), max_length(100))]
    name: String,
    credential: Value,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    webauthn: Inject<Webauthn>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let ceremony = passkeys::take_registration(&session, &user);

    let input: NewPasskey = request.validate().await?;

    let name = input.name.trim();

    if name.is_empty() {
        invalid!(name => "The name field is required.");
    }

    let Some(passkey) = passkeys::finish_registration(&webauthn, ceremony, &user, name, input.credential).await? else {
        return Err(laravel::abort_with(
            422,
            "We couldn't register that passkey. Please try again.",
        ));
    };

    Ok((StatusCode::CREATED, Json(PasskeyView::from(&passkey))).into_response())
}

pub async fn destroy(Authenticated(user): Authenticated<User>, passkey: Passkey) -> laravel::Result<StatusCode> {
    user.authorize(PasskeyPolicy::delete, &passkey).await?;

    passkey.delete().await?;

    Ok(StatusCode::NO_CONTENT)
}
