use laravel::event::Event;

mod flash_message;

pub use flash_message::{FlashMessage, FlashMessageType, FlashToast};

#[derive(Event)]
pub struct ExampleEvent {
    pub id: u64,
}
