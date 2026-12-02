use laravel::auth::Auth;
use laravel::prelude::*;
use serde_json::{Value, json};
use webauthn_rs::prelude::Webauthn;

use crate::actions::auth::{CONFIRMED_AT, GOOGLE_CONFIRMATION, PendingLogin, passkeys};
use crate::http::handlers::dashboard;
use crate::models::User;

pub async fn store(
    auth: Auth<User>,
    webauthn: Inject<Webauthn>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let ceremony = passkeys::take_login(&session);

    let credential = request.json::<Value>().unwrap_or(Value::Null);

    let Some(user) = passkeys::finish_login(&webauthn, ceremony, credential).await? else {
        return Err(laravel::abort_with(422, "We couldn't sign you in with that passkey."));
    };

    PendingLogin::clear(&session);
    session.forget(CONFIRMED_AT);
    session.forget(GOOGLE_CONFIRMATION);

    let intended = session.pull::<String>("url.intended");

    auth.login(&user).await?;

    let redirect = match intended {
        Some(url) => url,
        None => route!(dashboard::show)?,
    };

    Ok(Json(json!({ "redirect": redirect })).into_response())
}
