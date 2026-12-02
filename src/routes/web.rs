use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::auth::{
    confirmations, email_verifications, new_passwords, passkey_login_options, passkey_logins, password_reset_links,
    registrations, sessions, social, two_factor_challenges,
};
use crate::http::handlers::checkout::{returns, sessions as checkout_sessions};
use crate::http::handlers::settings::{
    self, appearance, email_changes, passkey_options, passkeys, passwords, profiles, security,
};
use crate::http::handlers::two_factor::{
    authentications, confirmed_authentications, qr_codes, recovery_codes, secret_keys,
};
use crate::http::handlers::{billing::portal, dashboard, welcome};
use crate::http::middleware::{STRICT_CONFIRMATION_MINUTES, require_recent_confirmation};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route
            .post("/login", sessions::store)
            .middleware(Throttle::per_minute(30).bucket("login"));

        route.get("/register", registrations::create);
        route
            .post("/register", registrations::store)
            .middleware(Throttle::per_minute(5).bucket("register"));

        route.get("/forgot-password", password_reset_links::create);
        route
            .post("/forgot-password", password_reset_links::store)
            .middleware(Throttle::per_minute(6).bucket("forgot-password"));

        route.get("/reset-password/{token}", new_passwords::create);
        route
            .post("/reset-password", new_passwords::store)
            .middleware(Throttle::per_minute(5).bucket("reset-password"));

        route.get("/two-factor-challenge", two_factor_challenges::create);
        route
            .post("/two-factor-challenge", two_factor_challenges::store)
            .middleware(Throttle::per_minute(30).bucket("two-factor-challenge"));
        route.delete("/two-factor-challenge", two_factor_challenges::destroy);

        route
            .get("/auth/google/redirect", social::redirect)
            .middleware(Throttle::per_minute(10).bucket("social-login"));

        route
            .post("/passkeys/login/options", passkey_login_options::store)
            .middleware(Throttle::per_minute(10).bucket("passkey-login-options"));
        route
            .post("/passkeys/login", passkey_logins::store)
            .middleware(Throttle::per_minute(10).bucket("passkey-login"));
    });

    route
        .get("/auth/google/callback", social::callback)
        .middleware(Throttle::per_minute(10).bucket("social-login"));

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);

        route.get("/verify-email", email_verifications::show);
        route
            .post("/verify-email", email_verifications::store)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));
        route
            .get("/verify-email/{id}/{hash}", email_verifications::update)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));

        route.get("/confirm-password", confirmations::show);
        route
            .post("/confirm-password", confirmations::store)
            .middleware(Throttle::per_minute(6).bucket("confirm-password"));
        route
            .get("/confirm-auth/google/redirect", confirmations::google_redirect)
            .middleware(Throttle::per_minute(10).bucket("confirm-google"));

        route.get("/settings", settings::index);
        route.get("/settings/profile", profiles::edit);
        route
            .patch("/settings/profile", profiles::update)
            .middleware(Throttle::per_minute(6).bucket("profile-update"));
        route
            .delete("/settings/profile", profiles::destroy)
            .middleware(Throttle::per_minute(5).bucket("account-delete"));
        route.delete("/settings/email-change", email_changes::destroy);
        route
            .get("/settings/email-change/{id}/{hash}", email_changes::update)
            .middleware(Throttle::per_minute(6).bucket("email-change-verify"));
        route.get("/settings/password", passwords::edit);
        route
            .put("/settings/password", passwords::update)
            .middleware(Throttle::per_minute(6).bucket("password-update"));
        route.get("/settings/appearance", appearance::show);
    });

    route
        .middleware((
            Authenticate,
            RequireVerifiedEmail,
            require_recent_confirmation(STRICT_CONFIRMATION_MINUTES),
        ))
        .group(|route| {
            route.get("/settings/security", security::show);

            route
                .post("/user/two-factor-authentication", authentications::store)
                .middleware(Throttle::per_minute(6).bucket("two-factor-enable"));
            route
                .delete("/user/two-factor-authentication", authentications::destroy)
                .middleware(Throttle::per_minute(6).bucket("two-factor-disable"));
            route
                .post(
                    "/user/confirmed-two-factor-authentication",
                    confirmed_authentications::store,
                )
                .middleware(Throttle::per_minute(6).bucket("two-factor-confirm"));

            route
                .post("/settings/passkeys/options", passkey_options::store)
                .middleware(Throttle::per_minute(10).bucket("passkey-options"));
            route
                .post("/settings/passkeys", passkeys::store)
                .middleware(Throttle::per_minute(10).bucket("passkeys"));
            route
                .delete("/settings/passkeys/{passkey}", passkeys::destroy)
                .middleware(Throttle::per_minute(10).bucket("passkeys"));

            route.get("/user/two-factor-qr-code", qr_codes::show);
            route.get("/user/two-factor-secret-key", secret_keys::show);
            route.get("/user/two-factor-recovery-codes", recovery_codes::show);
            route
                .post("/user/two-factor-recovery-codes", recovery_codes::store)
                .middleware(Throttle::per_minute(6).bucket("two-factor-regenerate"));
        });

    route.middleware((Authenticate, RequireVerifiedEmail)).group(|route| {
        route.get("/dashboard", dashboard::show);

        route.get("/checkout", checkout_sessions::index);
        route
            .post("/checkout/sessions", checkout_sessions::store)
            .middleware(Throttle::per_minute(20).bucket("checkout-sessions"));
        route
            .get("/checkout/return", returns::show)
            .middleware(Throttle::per_minute(30).bucket("checkout-return"));

        route
            .get("/billing", portal::show)
            .middleware(Throttle::per_minute(30).bucket("billing-portal"));
    });

    route.fallback(async || laravel::abort(404));
}
