use laravel::prelude::*;
use webauthn_rs::prelude::Webauthn;

use crate::actions::auth::passkeys;
use crate::models::User;

pub async fn store(
    Authenticated(user): Authenticated<User>,
    webauthn: Inject<Webauthn>,
    session: Session,
) -> laravel::Result<Response> {
    let options = passkeys::start_registration(&webauthn, &session, &user).await?;

    Ok(Json(options).into_response().with_header("cache-control", "no-store"))
}
