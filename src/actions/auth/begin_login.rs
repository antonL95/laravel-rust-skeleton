use laravel::auth::Auth;
use laravel::prelude::*;

use crate::models::User;

pub const CONFIRMED_AT: &str = "auth.confirmed_at";
pub const GOOGLE_CONFIRMATION: &str = "auth.google_confirmation";

pub async fn begin_login(auth: &Auth<User>, session: &Session, user: &User, remember: bool) -> laravel::Result<()> {
    session.forget(CONFIRMED_AT);
    session.forget(GOOGLE_CONFIRMATION);

    auth.login(user).remember(remember).await
}

pub fn mark_confirmed(session: &Session) {
    session.put(CONFIRMED_AT, laravel::now().timestamp().as_second());
}

pub fn confirmed_within(session: &Session, minutes: i64) -> bool {
    let oldest_accepted = laravel::now().timestamp().as_second() - minutes * 60;

    session
        .get::<i64>(CONFIRMED_AT)
        .is_some_and(|confirmed_at| confirmed_at >= oldest_accepted)
}
