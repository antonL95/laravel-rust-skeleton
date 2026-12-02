use laravel::auth::Auth;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};

use super::sessions;
use crate::actions::auth::{PendingLogin, two_factor};
use crate::http::handlers::dashboard;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Challenge {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    recovery_code: Option<String>,
}

pub async fn create(session: Session) -> laravel::Result<Response> {
    let pending = match PendingLogin::current(&session) {
        Some(pending) => valid_user(&session, &pending).await?.map(|_| pending),
        None => None,
    };

    Ok(match pending {
        Some(_) => inertia::render("auth/TwoFactorChallenge", props! {}).into_response(),
        None => redirect!(sessions::create).into_response(),
    })
}

pub async fn store(auth: Auth<User>, session: Session, form: ValidRequest<Challenge>) -> laravel::Result<Redirect> {
    let Some(pending) = PendingLogin::current(&session) else {
        return Ok(redirect!(sessions::create));
    };

    let Some(user) = valid_user(&session, &pending).await? else {
        return Ok(redirect!(sessions::create).with("status", "Your sign in expired. Please log in again."));
    };

    let user_key = format!("two-factor:user:{}", user.id);
    let daily_key = format!("two-factor:daily:{}", user.id);
    let ip_key = format!("two-factor:ip:{}", form.request().ip());

    rate_limit::attempt(&ip_key, Limit::per_minute(15)).await??;
    rate_limit::attempt(&user_key, Limit::per_minute(5)).await??;
    rate_limit::attempt(&daily_key, Limit::per_day(50)).await??;

    let code = form.code.as_deref().filter(|code| !code.trim().is_empty());
    let recovery_code = form.recovery_code.as_deref().filter(|code| !code.trim().is_empty());

    let verified = match (code, recovery_code) {
        (None, None) => None,
        _ => two_factor::verify_challenge(&pending, code, recovery_code).await?,
    };

    let Some(user) = verified else {
        if code.is_none() && recovery_code.is_some() {
            invalid!(recovery_code => "The provided recovery code was invalid.");
        }

        invalid!(code => "The provided two factor authentication code was invalid.");
    };

    rate_limit::clear(&user_key).await?;
    PendingLogin::clear(&session);

    auth.login(&user).remember(pending.remember).await?;

    Ok(Redirect::intended(dashboard::show, ()))
}

pub async fn destroy(session: Session) -> Redirect {
    PendingLogin::clear(&session);

    redirect!(sessions::create)
}

async fn valid_user(session: &Session, pending: &PendingLogin) -> laravel::Result<Option<User>> {
    let user = match pending.is_expired() {
        true => None,
        false => User::find(pending.user_id).await?,
    };

    let valid = user.filter(|user| user.has_two_factor() && pending.belongs_to(user));

    if valid.is_none() {
        PendingLogin::clear(session);
    }

    Ok(valid)
}
