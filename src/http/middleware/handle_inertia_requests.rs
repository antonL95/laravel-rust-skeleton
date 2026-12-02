use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::models::{User, UserView};
use crate::support::translations;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }

    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        let auth_user = user.as_ref().map(UserView::from);
        let sidebar_open = !matches!(request.cookie("sidebar_state").as_deref(), Some("false"));

        Ok(props! {
            name => laravel::config().app.name.clone(),
            auth => props! { user => auth_user },
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            translations => props! {
                messages => translations::messages(),
            },
            sidebarOpen => sidebar_open,
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
