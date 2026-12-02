use laravel::auth::{Auth, EmailVerification};
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::{FoundOrCreated, create};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::auth::begin_login;
use crate::http::handlers::dashboard;
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct Register {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

pub async fn create() -> Page {
    inertia::render("auth/Register", props! {})
}

pub async fn store(
    auth: Auth<User>,
    session: Session,
    verification: EmailVerification<User>,
    Valid(form): Valid<Register>,
) -> laravel::Result<Redirect> {
    let registered = User::first_or_create(
        User::email.eq(&form.email),
        create!(User {
            name: &form.name,
            password: &form.password,
            ..
        }),
    )
    .found_or_created()
    .await?;

    let FoundOrCreated::Created(user) = registered else {
        invalid!(email => "The email has already been taken.");
    };

    begin_login(&auth, &session, &user, false).await?;

    verification.send_link(&user).await?;

    Ok(redirect!(dashboard::show))
}
