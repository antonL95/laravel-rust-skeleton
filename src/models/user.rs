use laravel::auth::social::Provider;
use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken};
use laravel::crypt::Encrypted;
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;
use totp_rs::Secret;

use crate::actions::auth::two_factor::generate_recovery_codes;

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub pending_email: Option<String>,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub provider: Option<Provider>,
    #[serde(skip)]
    pub provider_id: Option<String>,
    #[serde(skip)]
    pub two_factor_secret: Option<Encrypted<String>>,
    #[serde(skip)]
    pub two_factor_recovery_codes: Option<Encrypted<Vec<String>>>,
    pub two_factor_confirmed_at: Option<Timestamp>,
    #[serde(skip)]
    pub two_factor_last_used_step: Option<i64>,
    #[default]
    #[serde(skip)]
    pub webauthn_id: Uuid,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl User {
    pub fn initials(&self) -> String {
        self.name
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .take(2)
            .flat_map(char::to_uppercase)
            .collect()
    }

    pub fn has_password(&self) -> bool {
        self.password.is_some()
    }

    pub fn has_two_factor(&self) -> bool {
        self.two_factor_confirmed_at.is_some()
    }

    pub fn has_google(&self) -> bool {
        self.provider.as_ref() == Some(&Provider::GOOGLE)
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

#[derive(Serialize)]
pub struct UserView {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub pending_email: Option<String>,
    pub initials: String,
    pub email_verified_at: Option<Timestamp>,
    pub has_password: bool,
    pub has_google: bool,
}

impl From<&User> for UserView {
    fn from(user: &User) -> Self {
        Self {
            id: user.id,
            name: user.name.clone(),
            email: user.email.clone(),
            pending_email: user.pending_email.clone(),
            initials: user.initials(),
            email_verified_at: user.email_verified_at,
            has_password: user.has_password(),
            has_google: user.has_google(),
        }
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }

    pub fn two_factor(self) -> Self {
        let secret = Secret::generate().to_base32();
        let codes = generate_recovery_codes();

        self.state(move |user, _| {
            user.two_factor_secret(secret.clone())
                .two_factor_recovery_codes(codes.clone())
                .two_factor_confirmed_at(laravel::now())
        })
    }

    pub fn google(self, provider_id: &str) -> Self {
        let provider_id = provider_id.to_owned();

        self.state(move |user, _| user.provider(Provider::GOOGLE).provider_id(provider_id.clone()))
    }
}
