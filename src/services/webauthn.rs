use laravel::config::session::Driver;
use webauthn_rs::prelude::{Url, Webauthn, WebauthnBuilder};

pub fn build(app_url: &str, app_name: &str, session_driver: &Driver) -> laravel::Result<Webauthn> {
    if *session_driver == Driver::Cookie {
        return Err(laravel::Error::msg(
            "Passkey ceremonies need a server side session driver (database or redis), not cookie",
        ));
    }

    let url = Url::parse(app_url)?;
    let rp_id = url
        .host_str()
        .ok_or_else(|| laravel::Error::msg("APP_URL has no host"))?;
    let rp_origin = Url::parse(&url.origin().ascii_serialization())?;

    Ok(WebauthnBuilder::new(rp_id, &rp_origin)?.rp_name(app_name).build()?)
}
