pub mod appearance;
pub mod email_changes;
pub mod passwords;
pub mod profiles;

use laravel::prelude::*;

pub async fn index() -> Redirect {
    redirect!(profiles::edit)
}
