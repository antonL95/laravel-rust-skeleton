use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::db::{self, Json, col};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::{error, warn};
use webauthn_rs::prelude::{
    DiscoverableAuthentication, PasskeyRegistration, PublicKeyCredential, RegisterPublicKeyCredential, Uuid, Webauthn,
    WebauthnError,
};

use crate::models::{Passkey, User};

pub const MAX_PER_USER: u64 = 10;

const REGISTRATION_KEY: &str = "passkeys.registration";
const LOGIN_KEY: &str = "passkeys.login";
const CEREMONY_MINUTES: i64 = 5;

#[derive(Serialize, Deserialize)]
pub struct RegistrationCeremony {
    user_id: i64,
    state: PasskeyRegistration,
    expires_at: i64,
}

#[derive(Serialize, Deserialize)]
pub struct LoginCeremony {
    state: DiscoverableAuthentication,
    expires_at: i64,
}

fn expiry() -> i64 {
    laravel::now().timestamp().as_second() + CEREMONY_MINUTES * 60
}

fn is_expired(expires_at: i64) -> bool {
    expires_at <= laravel::now().timestamp().as_second()
}

fn webauthn_uuid(user: &User) -> Uuid {
    Uuid::from_u128(user.webauthn_id.as_u128())
}

pub fn encode_credential_id(raw: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(raw)
}

pub async fn start_registration(webauthn: &Webauthn, session: &Session, user: &User) -> laravel::Result<Value> {
    let existing = Passkey::query().filter(Passkey::user_id.eq(user.id)).get().await?;

    if existing.len() as u64 >= MAX_PER_USER {
        return Err(laravel::abort_with(
            422,
            format!("You can register at most {MAX_PER_USER} passkeys."),
        ));
    }

    let excluded = existing.iter().map(|passkey| passkey.data.cred_id().clone()).collect();

    let (challenge, state) =
        webauthn.start_passkey_registration(webauthn_uuid(user), &user.email, &user.name, Some(excluded))?;

    session.put(
        REGISTRATION_KEY,
        RegistrationCeremony {
            user_id: user.id,
            state,
            expires_at: expiry(),
        },
    );

    let mut options = serde_json::to_value(challenge)?;

    options["publicKey"]["authenticatorSelection"]["residentKey"] = json!("required");
    options["publicKey"]["authenticatorSelection"]["requireResidentKey"] = json!(true);

    Ok(options)
}

pub fn take_registration(session: &Session, user: &User) -> Option<RegistrationCeremony> {
    session
        .pull::<RegistrationCeremony>(REGISTRATION_KEY)
        .filter(|ceremony| ceremony.user_id == user.id && !is_expired(ceremony.expires_at))
}

pub async fn finish_registration(
    webauthn: &Webauthn,
    ceremony: Option<RegistrationCeremony>,
    user: &User,
    name: &str,
    credential: Value,
) -> laravel::Result<Option<Passkey>> {
    let Some(ceremony) = ceremony else {
        return Ok(None);
    };

    let Ok(credential) = serde_json::from_value::<RegisterPublicKeyCredential>(credential) else {
        return Ok(None);
    };

    let Ok(data) = webauthn.finish_passkey_registration(&credential, &ceremony.state) else {
        return Ok(None);
    };

    let credential_id = encode_credential_id(data.cred_id().as_ref());
    let data = Json(data);

    let stored = db::transaction(async |_| {
        let _: Option<i64> = db::table("users")
            .filter(col("id").eq(user.id))
            .lock_for_update()
            .value("id")
            .await?;

        let count = Passkey::query().filter(Passkey::user_id.eq(user.id)).count().await?;

        if count >= MAX_PER_USER {
            return Ok(None);
        }

        let passkey = create!(Passkey {
            uuid: laravel::str::uuid7(),
            user_id: user.id,
            name,
            credential_id,
            data,
            ..
        })
        .await?;

        Ok(Some(passkey))
    })
    .await;

    match stored {
        Err(error) if db::is_unique_violation(&error) => Ok(None),
        other => other,
    }
}

pub fn start_login(webauthn: &Webauthn, session: &Session) -> laravel::Result<Value> {
    let (mut challenge, state) = webauthn.start_discoverable_authentication()?;

    challenge.mediation = None;

    session.put(
        LOGIN_KEY,
        LoginCeremony {
            state,
            expires_at: expiry(),
        },
    );

    Ok(serde_json::to_value(challenge)?)
}

pub fn take_login(session: &Session) -> Option<LoginCeremony> {
    session
        .pull::<LoginCeremony>(LOGIN_KEY)
        .filter(|ceremony| !is_expired(ceremony.expires_at))
}

pub async fn finish_login(
    webauthn: &Webauthn,
    ceremony: Option<LoginCeremony>,
    credential: Value,
) -> laravel::Result<Option<User>> {
    let Some(ceremony) = ceremony else {
        return Ok(None);
    };

    let Ok(credential) = serde_json::from_value::<PublicKeyCredential>(credential) else {
        return Ok(None);
    };

    let Ok((webauthn_id, raw_credential_id)) = webauthn.identify_discoverable_authentication(&credential) else {
        return Ok(None);
    };

    let credential_id = encode_credential_id(raw_credential_id);

    db::transaction(async |_| {
        let locked: Option<i64> = db::table("passkeys")
            .filter(col("credential_id").eq(&credential_id))
            .lock_for_update()
            .value("id")
            .await?;

        let Some(id) = locked else {
            return Ok(None);
        };

        let Some(mut passkey) = Passkey::find(id).await? else {
            return Ok(None);
        };

        let Some(user) = User::find(passkey.user_id).await? else {
            return Ok(None);
        };

        if webauthn_uuid(&user) != webauthn_id {
            return Ok(None);
        }

        let result = match webauthn.finish_discoverable_authentication_v2(&credential, ceremony.state, &passkey.data.0)
        {
            Ok(result) if result.user_verified() => result,
            Ok(_) => return Ok(None),
            Err(WebauthnError::CredentialPossibleCompromise) => {
                error!(
                    user_id = user.id,
                    passkey_id = passkey.id,
                    "passkey counter did not increase, the credential may be cloned"
                );

                return Ok(None);
            }
            Err(error) => {
                warn!(user_id = user.id, passkey_id = passkey.id, %error, "passkey authentication rejected");

                return Ok(None);
            }
        };

        let mut data = passkey.data.0.clone();
        data.update_credential(&result);

        update!(passkey {
            data: Json(data),
            last_used_at: laravel::now(),
        })
        .await?;

        Ok(Some(user))
    })
    .await
}
