use laravel::cookie::EncryptCookies;
use laravel::foundation::ApplicationBuilder;
use laravel::prelude::*;
use laravel::{Application, inertia, model};
use webauthn_rs::prelude::Webauthn;

use crate::http::middleware::{HandleInertiaRequests, handle_appearance};
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|app| {
            app.singleton(async |app| {
                let config = app.config();

                crate::services::webauthn::build(&config.app.url, &config.app.name, &config.session.driver)
            });
        })
        .booted(async |app| app.resolve::<Webauthn>().await.map(drop))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.trust_proxies(["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"]);
            middleware.replace(EncryptCookies::except(["appearance", "sidebar_state"]));
            middleware.web(|web| {
                web.append(handle_appearance)
                    .append(inertia::middleware(HandleInertiaRequests));
            });
        })
        .with_errors(|errors, _| {
            errors.respond(|response, _error, request| {
                if response.status() == 419 && request.header("X-Inertia").is_some() {
                    return Redirect::back()
                        .status(303)
                        .with("status", "The page expired. Please try again.")
                        .into_response();
                }

                response
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
