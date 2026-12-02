use laravel::prelude::*;
use serde_json::json;

use super::no_store;
use crate::actions::auth::two_factor;
use crate::models::User;

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    laravel::abort_unless(user.has_two_factor(), 404)?;

    let codes = user
        .two_factor_recovery_codes
        .as_ref()
        .map(|codes| codes.to_vec())
        .unwrap_or_default();

    Ok(no_store(Json(json!({ "recoveryCodes": codes }))))
}

pub async fn store(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let codes = two_factor::regenerate_recovery_codes(user.id).await?.or_abort(404)?;

    Ok(no_store(Json(json!({ "recoveryCodes": codes }))))
}
