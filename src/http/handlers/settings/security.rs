use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::{Passkey, PasskeyView, User};

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let passkeys: Vec<PasskeyView> = Passkey::query()
        .filter(Passkey::user_id.eq(user.id))
        .order_by(Passkey::id.asc())
        .get()
        .await?
        .iter()
        .map(PasskeyView::from)
        .collect();

    Ok(inertia::render(
        "settings/Security",
        props! {
            twoFactorEnabled => user.has_two_factor(),
            twoFactorPending => user.two_factor_secret.is_some() && !user.has_two_factor(),
            passkeys,
        },
    ))
}
