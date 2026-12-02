use std::sync::OnceLock;

use serde_json::Value;

static ENGLISH_MESSAGES: OnceLock<Value> = OnceLock::new();

pub fn messages() -> &'static Value {
    ENGLISH_MESSAGES.get_or_init(|| {
        serde_json::from_str(include_str!("../../resources/lang/en.json"))
            .expect("embedded en.json translations must be valid JSON")
    })
}
