use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::stripe::webhooks;

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route.post("/stripe/webhook", webhooks::store);
}
