use laravel::prelude::*;
use serde_json::json;

use super::no_store;
use crate::actions::auth::two_factor;
use crate::models::User;

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    laravel::abort_if(user.has_two_factor(), 404)?;

    let svg = two_factor::qr_code_data_url(&user).or_abort(404)?;

    Ok(no_store(Json(json!({ "svg": svg }))))
}
