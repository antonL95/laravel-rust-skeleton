pub mod appearance;
pub mod email_changes;
pub mod passkey_options;
pub mod passkeys;
pub mod passwords;
pub mod profiles;
pub mod security;

use laravel::prelude::*;

pub async fn index() -> Redirect {
    redirect!(profiles::edit)
}
