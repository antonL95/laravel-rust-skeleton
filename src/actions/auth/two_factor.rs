use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use laravel::db::{self, col};
use laravel::model::update;
use laravel::str;
use laravel::time::Timestamp;
use qrcode::QrCode;
use qrcode::render::svg;
use subtle::ConstantTimeEq;
use totp_rs::{Builder, Secret, Totp};

use super::PendingLogin;
use crate::models::User;

const RECOVERY_CODE_COUNT: usize = 8;

pub fn generate_recovery_codes() -> Vec<String> {
    (0..RECOVERY_CODE_COUNT)
        .map(|_| format!("{}-{}", str::random(10), str::random(10)))
        .collect()
}

pub async fn enable(user_id: i64) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let Some(mut user) = lock(user_id).await? else {
            return Ok(false);
        };

        if user.has_two_factor() {
            return Ok(false);
        }

        update!(user {
            two_factor_secret: Secret::generate().to_base32(),
            two_factor_recovery_codes: generate_recovery_codes(),
            two_factor_confirmed_at: None::<Timestamp>,
            two_factor_last_used_step: None::<i64>,
        })
        .await?;

        Ok(true)
    })
    .await
}

pub async fn confirm(user_id: i64, code: &str) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let Some(mut user) = lock(user_id).await? else {
            return Ok(false);
        };

        if user.has_two_factor() {
            return Ok(false);
        }

        let Some(step) = unused_step(&user, code) else {
            return Ok(false);
        };

        update!(user {
            two_factor_confirmed_at: laravel::now(),
            two_factor_last_used_step: step,
        })
        .await?;

        Ok(true)
    })
    .await
}

pub async fn disable(user_id: i64) -> laravel::Result<()> {
    update!(User::query().filter(User::id.eq(user_id)) {
        two_factor_secret: None::<String>,
        two_factor_recovery_codes: None::<Vec<String>>,
        two_factor_confirmed_at: None::<Timestamp>,
        two_factor_last_used_step: None::<i64>,
    })
    .await?;

    Ok(())
}

pub async fn regenerate_recovery_codes(user_id: i64) -> laravel::Result<Option<Vec<String>>> {
    db::transaction(async |_| {
        let Some(mut user) = lock(user_id).await? else {
            return Ok(None);
        };

        if !user.has_two_factor() {
            return Ok(None);
        }

        let codes = generate_recovery_codes();

        update!(user {
            two_factor_recovery_codes: codes.clone()
        })
        .await?;

        Ok(Some(codes))
    })
    .await
}

pub async fn verify_challenge(
    pending: &PendingLogin,
    code: Option<&str>,
    recovery_code: Option<&str>,
) -> laravel::Result<Option<User>> {
    db::transaction(async |_| {
        let Some(mut user) = lock(pending.user_id).await? else {
            return Ok(None);
        };

        if !user.has_two_factor() || !pending.belongs_to(&user) {
            return Ok(None);
        }

        let accepted = match (code, recovery_code) {
            (Some(code), _) => consume_totp(&mut user, code).await?,
            (None, Some(recovery_code)) => consume_recovery_code(&mut user, recovery_code).await?,
            (None, None) => false,
        };

        Ok(accepted.then_some(user))
    })
    .await
}

pub fn secret_key(user: &User) -> Option<String> {
    user.two_factor_secret.as_ref().map(|secret| secret.as_str().to_owned())
}

pub fn provisioning_url(user: &User) -> Option<String> {
    let issuer = laravel::config().app.name.replace(':', "");
    let account = user.email.replace(':', "");

    let totp = build(user, |builder| {
        builder.with_account_name(account).with_issuer(Some(issuer))
    })?;

    totp.to_url()
        .inspect_err(|error| tracing::error!(%error, "could not build the two-factor provisioning url"))
        .ok()
}

pub fn qr_code_data_url(user: &User) -> Option<String> {
    let url = provisioning_url(user)?;

    let svg = QrCode::new(url.as_bytes())
        .inspect_err(|error| tracing::error!(%error, "could not render the two-factor qr code"))
        .ok()?
        .render::<svg::Color>()
        .min_dimensions(256, 256)
        .build();

    Some(format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg)))
}

async fn lock(user_id: i64) -> laravel::Result<Option<User>> {
    let locked: Option<i64> = db::table("users")
        .filter(col("id").eq(user_id))
        .lock_for_update()
        .value("id")
        .await?;

    if locked.is_none() {
        return Ok(None);
    }

    User::find(user_id).await
}

async fn consume_totp(user: &mut User, code: &str) -> laravel::Result<bool> {
    let Some(step) = unused_step(user, code) else {
        return Ok(false);
    };

    update!(user {
        two_factor_last_used_step: step
    })
    .await?;

    Ok(true)
}

async fn consume_recovery_code(user: &mut User, candidate: &str) -> laravel::Result<bool> {
    let Some(codes) = user.two_factor_recovery_codes.as_ref() else {
        return Ok(false);
    };

    let candidate = candidate.trim().as_bytes();
    let mut position = None;

    for (index, stored) in codes.iter().enumerate() {
        if bool::from(stored.as_bytes().ct_eq(candidate)) {
            position = Some(index);
        }
    }

    let Some(position) = position else {
        return Ok(false);
    };

    let mut remaining = codes.to_vec();
    remaining.remove(position);

    update!(user {
        two_factor_recovery_codes: remaining
    })
    .await?;

    Ok(true)
}

fn unused_step(user: &User, code: &str) -> Option<i64> {
    let now = u64::try_from(laravel::now().timestamp().as_second()).ok()?;
    let code: String = code.chars().filter(|character| !character.is_whitespace()).collect();

    let step = i64::try_from(totp(user)?.check(&code, now)?).ok()?;

    user.two_factor_last_used_step
        .is_none_or(|last_used| step > last_used)
        .then_some(step)
}

fn totp(user: &User) -> Option<Totp> {
    build(user, |builder| builder)
}

fn build(user: &User, configure: impl FnOnce(Builder) -> Builder) -> Option<Totp> {
    let secret = Secret::try_from_base32(user.two_factor_secret.as_ref()?.as_str())
        .inspect_err(|error| tracing::error!(%error, user_id = user.id, "stored two-factor secret is not valid base32"))
        .ok()?;

    configure(Builder::new().with_secret(secret).with_skew(1))
        .build()
        .inspect_err(|error| tracing::error!(%error, user_id = user.id, "could not build the two-factor verifier"))
        .ok()
}
