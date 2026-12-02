use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::auth::{GOOGLE_CONFIRMATION, mark_confirmed};
use crate::http::handlers::dashboard;
use crate::http::middleware::STRICT_CONFIRMATION_MINUTES;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmPassword {
    #[validate(required)]
    password: Password,
}

pub async fn show(Authenticated(user): Authenticated<User>) -> Page {
    inertia::render(
        "auth/ConfirmPassword",
        props! {
            hasPassword => user.has_password(),
            googleEnabled => offers_google(&user),
        },
    )
}

pub async fn store(
    auth: Auth<User>,
    session: Session,
    Valid(form): Valid<ConfirmPassword>,
) -> laravel::Result<Redirect> {
    if !auth.check_password(&form.password).await? {
        invalid!(password => "The provided password is incorrect.");
    }

    mark_confirmed(&session);

    Ok(Redirect::intended(dashboard::show, ()))
}

pub async fn google_redirect(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Redirect> {
    laravel::abort_unless(offers_google(&user), 404)?;

    session.put(GOOGLE_CONFIRMATION, true);

    social::provider(Provider::GOOGLE)
        .with([
            ("prompt", "select_account"),
            ("max_age", "0"),
            ("claims", r#"{"id_token":{"auth_time":{"essential":true}}}"#),
        ])
        .redirect()
}

fn offers_google(user: &User) -> bool {
    user.has_google() && !user.has_password() && super::social::enabled()
}

pub fn confirm_with_google(session: &Session, user: &User, profile: &social::User) -> laravel::Result<Redirect> {
    let same_account = user.has_google() && user.provider_id.as_deref() == Some(profile.id.as_str());

    if !same_account {
        return Ok(refused("Please confirm with the Google account linked to this user."));
    }

    let oldest_accepted = laravel::now().timestamp().as_second() - STRICT_CONFIRMATION_MINUTES * 60;
    let signed_in_at = profile.raw["auth_time"].as_i64().unwrap_or(0);

    if user.has_password() || signed_in_at < oldest_accepted {
        return Ok(refused("Google did not confirm a recent sign in. Please try again."));
    }

    mark_confirmed(session);

    Ok(Redirect::intended(dashboard::show, ()))
}

fn refused(status: &str) -> Redirect {
    redirect!(show).with("status", status)
}
