use laravel::auth::{Access, policy};
use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::json;
use webauthn_rs::prelude::Passkey as Credential;

use crate::models::User;

#[model(route_key = "uuid")]
pub struct Passkey {
    pub id: i64,
    pub uuid: Uuid,
    #[serde(skip)]
    pub user_id: i64,
    pub name: String,
    #[serde(skip)]
    pub credential_id: String,
    #[serde(skip)]
    pub data: Json<Credential>,
    pub authenticator: Option<String>,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[derive(Serialize)]
pub struct PasskeyView {
    pub id: String,
    pub name: String,
    pub authenticator: Option<String>,
    pub last_used_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

impl From<&Passkey> for PasskeyView {
    fn from(passkey: &Passkey) -> Self {
        Self {
            id: passkey.uuid.to_string(),
            name: passkey.name.clone(),
            authenticator: passkey.authenticator.clone(),
            last_used_at: passkey.last_used_at,
            created_at: passkey.created_at,
        }
    }
}

pub struct PasskeyPolicy;

#[policy]
impl PasskeyPolicy {
    pub fn delete(user: &User, passkey: &Passkey) -> Access {
        if user.id == passkey.user_id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[factory(Passkey)]
pub struct PasskeyFactory;

impl PasskeyFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<Passkey> {
        let credential_id = laravel::str::random(44);
        let data = Json(fake_credential(&credential_id));

        create!(Passkey {
            uuid: laravel::str::uuid7(),
            name: "Laptop",
            credential_id,
            data,
            ..
        })
    }
}

fn fake_credential(credential_id: &str) -> Credential {
    let coordinate = vec![7u8; 32];

    serde_json::from_value(json!({
        "cred": {
            "cred_id": credential_id,
            "cred": {
                "type_": "ES256",
                "key": { "EC_EC2": { "curve": "SECP256R1", "x": coordinate, "y": coordinate } }
            },
            "counter": 0,
            "transports": null,
            "user_verified": true,
            "backup_eligible": true,
            "backup_state": true,
            "registration_policy": "required",
            "extensions": { "cred_protect": "NotRequested", "hmac_create_secret": "NotRequested" },
            "attestation": { "data": "None", "metadata": "None" },
            "attestation_format": "None"
        }
    }))
    .expect("a valid credential")
}
