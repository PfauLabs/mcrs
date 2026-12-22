use bevy_ecs::event::Event;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_text::{Color, IntoText, Text};

#[derive(Event, Clone, Debug)]
pub struct OperatorBroadcast {
    pub receiver: PlayerSession,
    pub source_name: String,
    pub message: Text,
}

impl OperatorBroadcast {
    #[must_use]
    pub fn admin_text(&self) -> Text {
        Text::translate(
            "chat.type.admin",
            vec![self.source_name.clone().into_text(), self.message.clone()],
        )
        .color(Color::GRAY)
        .italic()
    }
}
