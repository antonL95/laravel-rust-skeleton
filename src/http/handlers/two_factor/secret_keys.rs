use laravel::prelude::*;
use serde_json::json;

use super::no_store;
use crate::actions::auth::two_factor;
use crate::models::User;

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    laravel::abort_if(user.has_two_factor(), 404)?;

    let secret_key = two_factor::secret_key(&user).or_abort(404)?;

    Ok(no_store(Json(json!({ "secretKey": secret_key }))))
}
