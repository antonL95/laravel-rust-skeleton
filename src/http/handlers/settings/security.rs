use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::User;

pub async fn show(Authenticated(user): Authenticated<User>) -> Page {
    inertia::render(
        "settings/Security",
        props! {
            twoFactorEnabled => user.has_two_factor(),
            twoFactorPending => user.two_factor_secret.is_some() && !user.has_two_factor(),
        },
    )
}
