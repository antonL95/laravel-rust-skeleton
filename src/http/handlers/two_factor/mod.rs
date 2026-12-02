pub mod authentications;
pub mod confirmed_authentications;
pub mod qr_codes;
pub mod recovery_codes;
pub mod secret_keys;

use laravel::prelude::*;

fn no_store(response: impl IntoResponse) -> Response {
    response.into_response().with_header("cache-control", "no-store")
}
