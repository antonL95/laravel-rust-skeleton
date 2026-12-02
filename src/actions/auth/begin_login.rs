use laravel::auth::Auth;
use laravel::prelude::*;

use super::PendingLogin;
use crate::models::User;

pub const CONFIRMED_AT: &str = "auth.confirmed_at";
pub const GOOGLE_CONFIRMATION: &str = "auth.google_confirmation";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginStep {
    LoggedIn,
    TwoFactorRequired,
}

pub async fn begin_login(
    auth: &Auth<User>,
    session: &Session,
    user: &User,
    remember: bool,
) -> laravel::Result<LoginStep> {
    session.forget(CONFIRMED_AT);
    session.forget(GOOGLE_CONFIRMATION);
    PendingLogin::clear(session);

    if user.has_two_factor() {
        session.regenerate()?;
        PendingLogin::start(session, user, remember);

        return Ok(LoginStep::TwoFactorRequired);
    }

    auth.login(user).remember(remember).await?;

    Ok(LoginStep::LoggedIn)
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
