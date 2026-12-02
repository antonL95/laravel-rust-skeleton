use laravel::event::Event;
use laravel::inertia;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FlashMessageType {
    Success,
    Error,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FlashToast {
    #[serde(rename = "type")]
    pub kind: FlashMessageType,
    pub title: String,
    pub description: Option<String>,
}

impl FlashToast {
    pub fn new(kind: FlashMessageType, title: impl Into<String>) -> Self {
        Self {
            kind,
            title: title.into(),
            description: None,
        }
    }

    pub fn success(title: impl Into<String>) -> Self {
        Self::new(FlashMessageType::Success, title)
    }

    pub fn error(title: impl Into<String>) -> Self {
        Self::new(FlashMessageType::Error, title)
    }

    pub fn info(title: impl Into<String>) -> Self {
        Self::new(FlashMessageType::Info, title)
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn flash(self) -> laravel::Result<()> {
        inertia::flash("toast", self)
    }
}

#[derive(Event)]
#[event(broadcast(private = "users.{user_id}"))]
pub struct FlashMessage {
    #[event(skip)]
    pub user_id: i64,
    #[event(rename = "type")]
    pub kind: FlashMessageType,
    pub title: String,
    pub description: Option<String>,
}
