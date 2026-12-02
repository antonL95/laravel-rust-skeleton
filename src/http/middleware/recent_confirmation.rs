use laravel::http::{Method, Next, middleware};
use laravel::prelude::*;

use crate::actions::auth::confirmed_within;

pub const STANDARD_CONFIRMATION_MINUTES: i64 = 180;
pub const STRICT_CONFIRMATION_MINUTES: i64 = 15;

#[middleware]
pub async fn require_recent_confirmation(session: Session, request: Request, next: Next, minutes: i64) -> Response {
    if confirmed_within(&session, minutes) {
        return next.run(request).await;
    }

    confirmation_required(&session, &request, session.previous_url())
}

pub fn confirmation_required(session: &Session, request: &Request, return_to: Option<String>) -> Response {
    if request.expects_json() {
        return (
            StatusCode::LOCKED,
            Json(serde_json::json!({ "message": "Confirmation required." })),
        )
            .into_response();
    }

    let intended = match *request.method() {
        Method::GET => Some(request.full_url()),
        _ => return_to,
    };

    if let Some(intended) = intended {
        session.put("url.intended", intended);
    }

    Redirect::to("/confirm-password").into_response()
}
