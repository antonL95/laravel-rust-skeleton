use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::models::User;

const PENDING_LOGIN_MINUTES: i64 = 5;

#[derive(Clone, Serialize, Deserialize)]
pub struct PendingLogin {
    pub user_id: i64,
    pub remember: bool,
    pub expires_at: i64,
    pub password_fingerprint: String,
}

impl PendingLogin {
    pub const SESSION_KEY: &'static str = "auth.two_factor_pending";

    pub fn start(session: &Session, user: &User, remember: bool) {
        session.put(
            Self::SESSION_KEY,
            Self {
                user_id: user.id,
                remember,
                expires_at: laravel::now().timestamp().as_second() + PENDING_LOGIN_MINUTES * 60,
                password_fingerprint: fingerprint(user),
            },
        );
    }

    pub fn current(session: &Session) -> Option<Self> {
        session.get::<Self>(Self::SESSION_KEY)
    }

    pub fn clear(session: &Session) {
        session.forget(Self::SESSION_KEY);
    }

    pub fn is_expired(&self) -> bool {
        self.expires_at <= laravel::now().timestamp().as_second()
    }

    pub fn belongs_to(&self, user: &User) -> bool {
        self.user_id == user.id && self.password_fingerprint == fingerprint(user)
    }
}

fn fingerprint(user: &User) -> String {
    let parts = [
        user.password
            .as_ref()
            .map_or("", |password| password.as_str())
            .to_owned(),
        user.provider
            .as_ref()
            .map_or("", |provider| provider.as_str())
            .to_owned(),
        user.provider_id.clone().unwrap_or_default(),
        user.two_factor_confirmed_at
            .map_or_else(String::new, |confirmed_at| confirmed_at.as_second().to_string()),
    ];

    hex::encode(Sha256::digest(parts.join("\u{1f}").as_bytes()))
}
