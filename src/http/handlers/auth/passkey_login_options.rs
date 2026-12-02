use laravel::prelude::*;
use webauthn_rs::prelude::Webauthn;

use crate::actions::auth::passkeys;

pub async fn store(webauthn: Inject<Webauthn>, session: Session) -> laravel::Result<Response> {
    let options = passkeys::start_login(&webauthn, &session)?;

    Ok(Json(options).into_response().with_header("cache-control", "no-store"))
}
