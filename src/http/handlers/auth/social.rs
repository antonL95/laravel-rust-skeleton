use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::db::{self, col};
use laravel::model::{FoundOrCreated, create, update};
use laravel::prelude::*;

use super::{confirmations, sessions};
use crate::actions::auth::{GOOGLE_CONFIRMATION, begin_login};
use crate::http::handlers::dashboard;
use crate::models::User;

pub fn enabled() -> bool {
    laravel::config().social.client(Provider::GOOGLE.as_str()).is_some()
}

pub async fn redirect() -> laravel::Result<Redirect> {
    social::redirect(Provider::GOOGLE)
}

pub async fn callback(auth: Auth<User>, session: Session) -> laravel::Result<Redirect> {
    let confirming = session.pull::<bool>(GOOGLE_CONFIRMATION).unwrap_or(false);

    let current = auth.user().await?;

    if current.is_some() && !confirming {
        return Ok(redirect!(dashboard::show));
    }

    let profile = match social::user(Provider::GOOGLE).await {
        Ok(profile) => profile,
        Err(social::Error::Denied) => {
            return Ok(match current {
                Some(_) => redirect!(confirmations::show),
                None => redirect!(sessions::create),
            });
        }
        Err(error) => return Err(error.into()),
    };

    if let Some(user) = current {
        return confirmations::confirm_with_google(&session, &user, &profile);
    }

    let Some(user) = find_or_create_user(&profile).await? else {
        return Ok(redirect!(sessions::create).with(
            "status",
            "We couldn't sign you in with Google. Check that your Google email is verified, or use the account originally linked to this email.",
        ));
    };

    begin_login(&auth, &session, &user, true).await?;

    Ok(Redirect::intended(dashboard::show, ()))
}

async fn find_or_create_user(profile: &social::User) -> laravel::Result<Option<User>> {
    let linked = User::first_where(User::provider.eq(&profile.provider) & User::provider_id.eq(&profile.id)).await?;

    if linked.is_some() {
        return Ok(linked);
    }

    let Some(email) = profile.verified_email() else {
        return Ok(None);
    };

    let email = email.to_lowercase();

    let Some(mut user) = User::first_where(User::email.eq(&email)).await? else {
        return create_user(profile, &email).await;
    };

    if user.provider_id.is_some() {
        return Ok(None);
    }

    if user.email_verified_at.is_none() {
        claim_unverified(&mut user, profile).await?;
    } else {
        update!(user {
            provider: &profile.provider,
            provider_id: &profile.id
        })
        .await?;
    }

    Ok(Some(user))
}

async fn create_user(profile: &social::User, email: &str) -> laravel::Result<Option<User>> {
    let created = User::first_or_create(
        User::email.eq(email),
        create!(User {
            name: profile.name.as_deref().unwrap_or(email),
            email_verified_at: laravel::now(),
            provider: &profile.provider,
            provider_id: &profile.id,
            ..
        }),
    )
    .found_or_created()
    .await?;

    Ok(match created {
        FoundOrCreated::Created(user) => Some(user),
        FoundOrCreated::Found(_) => None,
    })
}

async fn claim_unverified(user: &mut User, profile: &social::User) -> laravel::Result<()> {
    db::transaction(async |_| {
        update!(user {
            password: None::<laravel::hash::PasswordHash>,
            remember_token: None::<laravel::auth::RememberToken>,
            pending_email: None::<String>,
            email_verified_at: laravel::now(),
            provider: &profile.provider,
            provider_id: &profile.id,
        })
        .await?;

        db::table("sessions")
            .filter(col("user_id").eq(user.id))
            .delete()
            .await?;

        Ok(())
    })
    .await
}
