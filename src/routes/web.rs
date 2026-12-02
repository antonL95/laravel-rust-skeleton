use laravel::auth::{Authenticate, RedirectIfAuthenticated, RequireVerifiedEmail};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::auth::{
    confirmations, email_verifications, new_passwords, password_reset_links, registrations, sessions, social,
};
use crate::http::handlers::{dashboard, welcome};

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

        route
            .get("/auth/google/redirect", social::redirect)
            .middleware(Throttle::per_minute(10).bucket("social-login"));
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
    });

    route.middleware((Authenticate, RequireVerifiedEmail)).group(|route| {
        route.get("/dashboard", dashboard::show);
    });

    route.fallback(async || laravel::abort(404));
}
