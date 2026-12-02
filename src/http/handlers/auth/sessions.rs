use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};

use super::two_factor_challenges;
use crate::actions::auth::{LoginStep, begin_login};
use crate::http::handlers::dashboard;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[laravel::auth::page(login)]
pub async fn create() -> Page {
    inertia::render(
        "auth/Login",
        props! {
            canResetPassword => true,
            googleEnabled => super::social::enabled(),
        },
    )
}

pub async fn store(auth: Auth<User>, session: Session, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    let limit = Limit::per_minute(5);
    let key = format!("login:{}|{}", login.email, login.request().ip());

    rate_limit::attempt(&key, limit).await??;

    let Some(user) = auth.validate(&login.email, &login.password).await? else {
        invalid!(email => "These credentials do not match our records.");
    };

    rate_limit::clear(&key).await?;

    if begin_login(&auth, &session, &user, login.remember).await? == LoginStep::TwoFactorRequired {
        return Ok(redirect!(two_factor_challenges::create));
    }

    Ok(Redirect::intended(dashboard::show, ()))
}

pub async fn destroy(auth: Auth<User>, inertia: Inertia) -> laravel::Result<Redirect> {
    auth.logout().await?;

    inertia.clear_history();

    Ok(Redirect::to("/"))
}
