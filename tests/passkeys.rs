use app::models::{Passkey, User};
use app::services::webauthn;
use laravel::config::session::Driver;
use laravel::db::Json;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use webauthn_authenticator_rs::WebauthnAuthenticator;
use webauthn_authenticator_rs::prelude::{
    CreationChallengeResponse, PublicKeyCredential, RequestChallengeResponse, Url,
};
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

struct Device {
    soft: SoftPasskey,
    origin: Url,
    credential_id: Vec<u8>,
    webauthn_id: Vec<u8>,
    skip_user_verification: bool,
    omit_user_handle: bool,
}

impl Device {
    fn new(user: &User) -> Self {
        Self {
            soft: SoftPasskey::new(true),
            origin: Url::parse(&laravel::config().app.url).expect("APP_URL"),
            credential_id: Vec::new(),
            webauthn_id: user.webauthn_id.as_bytes().to_vec(),
            skip_user_verification: false,
            omit_user_handle: false,
        }
    }

    fn on_origin(mut self, origin: &str) -> Self {
        self.origin = Url::parse(origin).expect("origin");

        self
    }

    fn without_user_verification(mut self) -> Self {
        self.skip_user_verification = true;

        self
    }

    fn without_user_handle(mut self) -> Self {
        self.omit_user_handle = true;

        self
    }

    fn register(&mut self, options: &Value) -> Value {
        let mut options = options.clone();

        if self.skip_user_verification {
            options["publicKey"]["authenticatorSelection"]["userVerification"] = json!("discouraged");
        }

        let mut creation: CreationChallengeResponse = serde_json::from_value(options).expect("creation options");

        let selection = creation.public_key.authenticator_selection.as_mut().expect("selection");
        selection.require_resident_key = false;
        selection.resident_key = None;

        let credential = self
            .soft
            .do_registration(self.origin.clone(), creation)
            .expect("registration");

        self.credential_id = credential.raw_id.to_vec();

        serde_json::to_value(credential).expect("credential json")
    }

    fn authenticate(&mut self, options: &Value) -> Value {
        let mut options = options.clone();

        if self.skip_user_verification {
            options["publicKey"]["userVerification"] = json!("discouraged");
        }

        let mut request: RequestChallengeResponse = serde_json::from_value(options).expect("request options");

        request.public_key.allow_credentials = vec![
            serde_json::from_value(json!({ "type": "public-key", "id": self.credential_id_base64() }))
                .expect("allow credential"),
        ];

        let mut credential: PublicKeyCredential = self
            .soft
            .do_authentication(self.origin.clone(), request)
            .expect("authentication");

        credential.response.user_handle = (!self.omit_user_handle).then(|| self.webauthn_id.clone());

        serde_json::to_value(credential).expect("credential json")
    }

    fn credential_id_base64(&self) -> String {
        use base64::Engine;

        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&self.credential_id)
    }
}

fn now() -> i64 {
    laravel::now().timestamp().as_second()
}

fn confirmed() -> Value {
    json!({ "auth.confirmed_at": now() })
}

async fn registered(app: &Application, user: &User) -> laravel::Result<(Device, Passkey)> {
    let mut device = Device::new(user);

    let options = app
        .post("/settings/passkeys/options")
        .acting_as(user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    options.assert_ok();

    let credential = device.register(&options.json());

    app.post("/settings/passkeys")
        .with_cookies_from(&options)
        .acting_as(user)
        .json(json!({ "name": "Laptop", "credential": credential }))
        .await
        .assert_status(201);

    let passkey = Passkey::first_where(Passkey::user_id.eq(user.id))
        .await?
        .expect("passkey stored");

    Ok((device, passkey))
}

async fn login_options(app: &Application) -> TestResponse {
    let response = app.post("/passkeys/login/options").json(json!({})).await;

    response.assert_ok();

    response
}

async fn sign_in(app: &Application, device: &mut Device) -> (TestResponse, TestResponse) {
    let options = login_options(app).await;
    let credential = device.authenticate(&options.json());

    let response = app
        .post("/passkeys/login")
        .with_cookies_from(&options)
        .json(credential)
        .await;

    (options, response)
}

async fn stored_counter(passkey: &Passkey) -> laravel::Result<i64> {
    let fresh = Passkey::find_or_fail(passkey.id).await?;
    let data = serde_json::to_value(&fresh.data.0)?;

    Ok(data["cred"]["counter"].as_i64().expect("counter"))
}

#[laravel::test]
async fn a_user_can_register_a_discoverable_passkey(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let options = app
        .post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    options
        .assert_ok()
        .assert_json_path("publicKey.authenticatorSelection.residentKey", "required")
        .assert_json_path("publicKey.authenticatorSelection.requireResidentKey", true)
        .assert_json_path("publicKey.authenticatorSelection.userVerification", "required")
        .assert_json_path("publicKey.rp.id", "localhost")
        .assert_json_count_at("publicKey.excludeCredentials", 0);

    let mut device = Device::new(&user);
    let credential = device.register(&options.json());

    let stored = app
        .post("/settings/passkeys")
        .with_cookies_from(&options)
        .acting_as(&user)
        .json(json!({ "name": "  Work laptop ", "credential": credential }))
        .await;

    stored
        .assert_status(201)
        .assert_json_path("name", "Work laptop")
        .assert_json_missing_path("data")
        .assert_json_missing_path("credential_id");

    let passkey = Passkey::first_where(Passkey::user_id.eq(user.id))
        .await?
        .expect("passkey stored");

    assert_eq!(passkey.name, "Work laptop");
    assert_eq!(passkey.credential_id, device.credential_id_base64());
    assert!(passkey.last_used_at.is_none());

    Ok(())
}

#[laravel::test]
async fn registration_excludes_the_passkeys_a_user_already_has(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let passkey = Passkey::factory().for_(Passkey::user, &user).create().await?;

    app.post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await
        .assert_ok()
        .assert_json_count_at("publicKey.excludeCredentials", 1)
        .assert_json_path("publicKey.excludeCredentials.0.id", passkey.credential_id.as_str());

    Ok(())
}

#[laravel::test]
async fn a_user_cannot_hold_more_than_ten_passkeys(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    Passkey::factory().count(10).for_(Passkey::user, &user).create().await?;

    app.post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn the_limit_is_enforced_when_the_ceremony_finishes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let options = app
        .post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    Passkey::factory().count(10).for_(Passkey::user, &user).create().await?;

    let credential = Device::new(&user).register(&options.json());

    app.post("/settings/passkeys")
        .with_cookies_from(&options)
        .acting_as(&user)
        .json(json!({ "name": "Eleventh", "credential": credential }))
        .await
        .assert_status(422);

    app.assert_database_count("passkeys", 10).await;

    Ok(())
}

#[laravel::test]
async fn registration_state_is_single_use_even_when_the_request_fails(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let options = app
        .post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    let credential = Device::new(&user).register(&options.json());

    app.post("/settings/passkeys")
        .with_cookies_from(&options)
        .acting_as(&user)
        .json(json!({ "name": "   ", "credential": credential }))
        .await
        .assert_status(422);

    app.post("/settings/passkeys")
        .with_cookies_from(&options)
        .acting_as(&user)
        .json(json!({ "name": "Laptop", "credential": credential }))
        .await
        .assert_status(422);

    app.assert_database_count("passkeys", 0).await;

    Ok(())
}

#[laravel::test]
async fn registration_without_options_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let options = app
        .post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    let credential = Device::new(&user).register(&options.json());

    app.post("/settings/passkeys")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({ "name": "Laptop", "credential": credential }))
        .await
        .assert_status(422);

    app.assert_database_count("passkeys", 0).await;

    Ok(())
}

#[laravel::test]
async fn registration_state_expires_after_five_minutes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let options = app
        .post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    let credential = Device::new(&user).register(&options.json());

    app.travel(6.minutes());

    app.post("/settings/passkeys")
        .with_cookies_from(&options)
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({ "name": "Laptop", "credential": credential }))
        .await
        .assert_status(422);

    app.assert_database_count("passkeys", 0).await;

    Ok(())
}

#[laravel::test]
async fn registering_requires_a_recent_confirmation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/settings/passkeys/options")
        .acting_as(&user)
        .json(json!({}))
        .await
        .assert_status(423);

    app.post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(json!({ "auth.confirmed_at": now() - 16 * 60 }))
        .json(json!({}))
        .await
        .assert_status(423);

    app.post("/settings/passkeys")
        .acting_as(&user)
        .json(json!({ "name": "Laptop", "credential": {} }))
        .await
        .assert_status(423);

    app.delete("/settings/passkeys/anything")
        .acting_as(&user)
        .json(json!({}))
        .await
        .assert_status(423);

    Ok(())
}

#[laravel::test]
async fn registering_requires_a_verified_email(app: Application) -> laravel::Result<()> {
    let user = User::factory().unverified().create().await?;

    app.post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await
        .assert_status(403);

    app.assert_database_count("passkeys", 0).await;

    Ok(())
}

#[laravel::test]
async fn guests_cannot_manage_passkeys(app: Application) {
    app.post("/settings/passkeys/options")
        .json(json!({}))
        .await
        .assert_status(401);

    app.post("/settings/passkeys")
        .json(json!({ "name": "Laptop", "credential": {} }))
        .await
        .assert_status(401);
}

#[laravel::test]
async fn a_user_can_delete_their_own_passkey(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let passkey = Passkey::factory().for_(Passkey::user, &user).create().await?;

    app.delete(format!("/settings/passkeys/{}", passkey.uuid))
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await
        .assert_status(204);

    app.assert_database_count("passkeys", 0).await;

    Ok(())
}

#[laravel::test]
async fn another_users_passkey_looks_like_it_does_not_exist(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let intruder = User::factory().create().await?;
    let passkey = Passkey::factory().for_(Passkey::user, &owner).create().await?;

    app.delete(format!("/settings/passkeys/{}", passkey.uuid))
        .acting_as(&intruder)
        .with_session(confirmed())
        .json(json!({}))
        .await
        .assert_status(404);

    app.assert_database_count("passkeys", 1).await;

    Ok(())
}

#[laravel::test]
async fn the_security_page_lists_only_the_users_passkeys(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    Passkey::factory().for_(Passkey::user, &user).create().await?;
    Passkey::factory().for_(Passkey::user, &other).create().await?;

    app.get("/settings/security")
        .acting_as(&user)
        .with_session(confirmed())
        .await
        .assert_ok()
        .assert_inertia()
        .component("settings/Security")
        .has_count("passkeys", 1);

    Ok(())
}

#[laravel::test]
async fn a_user_can_sign_in_with_a_passkey(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (mut device, passkey) = registered(&app, &user).await?;

    app.post("/passkeys/login/options")
        .json(json!({}))
        .await
        .assert_ok()
        .assert_json_missing_path("mediation")
        .assert_json_path("publicKey.userVerification", "required")
        .assert_json_count_at("publicKey.allowCredentials", 0);

    let (_, response) = sign_in(&app, &mut device).await;

    response
        .assert_ok()
        .assert_json_path("redirect", format!("{}/dashboard", laravel::config().app.url))
        .assert_authenticated_as(&user);

    let passkey = Passkey::find_or_fail(passkey.id).await?;

    assert!(passkey.last_used_at.is_some());
    assert_eq!(stored_counter(&passkey).await?, 1);

    let (_, again) = sign_in(&app, &mut device).await;

    again.assert_ok();

    assert_eq!(stored_counter(&passkey).await?, 2);

    Ok(())
}

#[laravel::test]
async fn a_passkey_skips_the_two_factor_challenge(app: Application) -> laravel::Result<()> {
    let user = User::factory().two_factor().create().await?;
    let (mut device, _) = registered(&app, &user).await?;

    let (_, response) = sign_in(&app, &mut device).await;

    response.assert_ok().assert_authenticated_as(&user);
    response.assert_session_missing("auth.two_factor_pending");

    Ok(())
}

#[laravel::test]
async fn signing_in_clears_a_pending_login_and_the_recent_confirmation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (mut device, _) = registered(&app, &user).await?;

    let options = login_options(&app).await;
    let credential = device.authenticate(&options.json());

    let response = app
        .post("/passkeys/login")
        .with_cookies_from(&options)
        .with_session(json!({ "auth.confirmed_at": now(), "auth.two_factor_pending": { "user_id": 1 } }))
        .json(credential)
        .await;

    response.assert_ok();
    response.assert_session_missing("auth.confirmed_at");
    response.assert_session_missing("auth.two_factor_pending");

    Ok(())
}

#[laravel::test]
async fn sign_in_returns_to_the_intended_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (mut device, _) = registered(&app, &user).await?;

    let options = login_options(&app).await;
    let credential = device.authenticate(&options.json());

    app.post("/passkeys/login")
        .with_cookies_from(&options)
        .with_session(json!({ "url.intended": format!("{}/settings/profile", laravel::config().app.url) }))
        .json(credential)
        .await
        .assert_ok()
        .assert_json_path("redirect", format!("{}/settings/profile", laravel::config().app.url));

    Ok(())
}

#[laravel::test]
async fn the_login_challenge_is_single_use(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (mut device, _) = registered(&app, &user).await?;

    let options = login_options(&app).await;
    let credential = device.authenticate(&options.json());

    app.post("/passkeys/login")
        .with_cookies_from(&options)
        .json(credential.clone())
        .await
        .assert_ok();

    app.post("/passkeys/login")
        .with_cookies_from(&options)
        .json(credential)
        .await
        .assert_status(422)
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn the_login_challenge_is_consumed_even_by_a_failed_attempt(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (mut device, _) = registered(&app, &user).await?;

    let options = login_options(&app).await;
    let credential = device.authenticate(&options.json());

    app.post("/passkeys/login")
        .with_cookies_from(&options)
        .json(json!({ "id": "nonsense" }))
        .await
        .assert_status(422);

    app.post("/passkeys/login")
        .with_cookies_from(&options)
        .json(credential)
        .await
        .assert_status(422)
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn the_login_challenge_expires_after_five_minutes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (mut device, _) = registered(&app, &user).await?;

    let options = login_options(&app).await;
    let credential = device.authenticate(&options.json());

    app.travel(6.minutes());

    app.post("/passkeys/login")
        .with_cookies_from(&options)
        .json(credential)
        .await
        .assert_status(422)
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_counter_that_goes_backwards_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (mut device, passkey) = registered(&app, &user).await?;

    let mut data = serde_json::to_value(&passkey.data.0)?;
    data["cred"]["counter"] = json!(100);

    let mut passkey = passkey;
    let tampered = serde_json::from_value(data)?;

    update!(passkey { data: Json(tampered) }).await?;

    let (_, response) = sign_in(&app, &mut device).await;

    response.assert_status(422).assert_guest();

    assert_eq!(stored_counter(&passkey).await?, 100);

    Ok(())
}

#[laravel::test]
async fn a_deleted_passkey_gets_the_same_failure_as_garbage(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (mut device, passkey) = registered(&app, &user).await?;

    passkey.delete().await?;

    let (_, deleted) = sign_in(&app, &mut device).await;

    deleted.assert_status(422).assert_guest();

    let options = login_options(&app).await;

    let garbage = app
        .post("/passkeys/login")
        .with_cookies_from(&options)
        .json(json!({}))
        .await;

    garbage.assert_status(422);

    assert_eq!(deleted.json()["message"], garbage.json()["message"]);

    Ok(())
}

#[laravel::test]
async fn a_credential_for_the_wrong_user_handle_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let (mut device, _) = registered(&app, &user).await?;

    device.webauthn_id = other.webauthn_id.as_bytes().to_vec();

    let (_, response) = sign_in(&app, &mut device).await;

    response.assert_status(422).assert_guest();

    Ok(())
}

#[laravel::test]
async fn signed_in_users_are_redirected_away_from_passkey_login(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/passkeys/login/options")
        .acting_as(&user)
        .await
        .assert_redirect();

    Ok(())
}

#[laravel::test]
async fn passkey_login_is_throttled(app: Application) {
    for _ in 0..10 {
        app.post("/passkeys/login/options").json(json!({})).await.assert_ok();
    }

    app.post("/passkeys/login/options")
        .json(json!({}))
        .await
        .assert_status(429);
}

#[laravel::test]
async fn deleting_a_user_deletes_their_passkeys(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    Passkey::factory().count(2).for_(Passkey::user, &user).create().await?;

    user.delete().await?;

    app.assert_database_count("passkeys", 0).await;

    Ok(())
}

#[test]
fn the_relying_party_comes_from_the_app_url_only() {
    let webauthn = webauthn::build("https://example.com:8443/some/path", "Example", &Driver::Database)
        .expect("a valid relying party");

    let origins: Vec<String> = webauthn
        .get_allowed_origins()
        .iter()
        .map(|origin| origin.origin().ascii_serialization())
        .collect();

    assert_eq!(origins, vec!["https://example.com:8443".to_owned()]);
}

#[test]
fn passkeys_refuse_to_run_on_cookie_sessions() {
    assert!(webauthn::build("https://example.com", "Example", &Driver::Cookie).is_err());
}

#[laravel::test]
async fn a_credential_id_owned_by_another_account_is_rejected_without_an_error(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let user = User::factory().create().await?;

    let options = app
        .post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    let mut device = Device::new(&user);
    let credential = device.register(&options.json());

    let credential_id = device.credential_id_base64();

    Passkey::factory()
        .for_(Passkey::user, &owner)
        .state(move |passkey, _| passkey.credential_id(credential_id.clone()))
        .create()
        .await?;

    app.post("/settings/passkeys")
        .with_cookies_from(&options)
        .acting_as(&user)
        .json(json!({ "name": "Laptop", "credential": credential }))
        .await
        .assert_status(422);

    app.assert_database_count("passkeys", 1).await;

    Ok(())
}

#[laravel::test]
async fn registration_without_user_verification_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let options = app
        .post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    let credential = Device::new(&user).without_user_verification().register(&options.json());

    app.post("/settings/passkeys")
        .with_cookies_from(&options)
        .acting_as(&user)
        .json(json!({ "name": "Laptop", "credential": credential }))
        .await
        .assert_status(422);

    app.assert_database_count("passkeys", 0).await;

    Ok(())
}

#[laravel::test]
async fn registration_signed_for_another_origin_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let options = app
        .post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    let credential = Device::new(&user)
        .on_origin("http://localhost:3000")
        .register(&options.json());

    app.post("/settings/passkeys")
        .with_cookies_from(&options)
        .acting_as(&user)
        .json(json!({ "name": "Laptop", "credential": credential }))
        .await
        .assert_status(422);

    app.assert_database_count("passkeys", 0).await;

    Ok(())
}

#[laravel::test]
async fn registration_state_cannot_be_used_by_another_user(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;

    let options = app
        .post("/settings/passkeys/options")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await;

    let credential = Device::new(&other).register(&options.json());

    app.post("/settings/passkeys")
        .with_cookies_from(&options)
        .acting_as(&other)
        .json(json!({ "name": "Laptop", "credential": credential }))
        .await
        .assert_status(422);

    app.assert_database_count("passkeys", 0).await;

    Ok(())
}

#[laravel::test]
async fn login_without_user_verification_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (device, _) = registered(&app, &user).await?;

    let mut device = device.without_user_verification();

    let (_, response) = sign_in(&app, &mut device).await;

    response.assert_status(422).assert_guest();

    Ok(())
}

#[laravel::test]
async fn login_signed_for_another_origin_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (device, _) = registered(&app, &user).await?;

    let mut device = device.on_origin("http://localhost:3000");

    let (_, response) = sign_in(&app, &mut device).await;

    response.assert_status(422).assert_guest();

    Ok(())
}

#[laravel::test]
async fn login_without_a_user_handle_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let (device, _) = registered(&app, &user).await?;

    let mut device = device.without_user_handle();

    let (_, response) = sign_in(&app, &mut device).await;

    response.assert_status(422).assert_guest();

    Ok(())
}

#[laravel::test]
async fn the_relying_party_ignores_the_host_header(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/passkeys/login/options")
        .header("host", "evil.test")
        .json(json!({}))
        .await
        .assert_ok()
        .assert_json_path("publicKey.rpId", "localhost");

    app.post("/settings/passkeys/options")
        .header("host", "evil.test")
        .acting_as(&user)
        .with_session(confirmed())
        .json(json!({}))
        .await
        .assert_ok()
        .assert_json_path("publicKey.rp.id", "localhost");

    Ok(())
}
