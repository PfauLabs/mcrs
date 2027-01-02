use bevy_ecs::event::Event;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_text::{Color, Style, Text};

#[derive(Event, Clone, Debug)]
pub struct OperatorBroadcast {
    pub receiver: PlayerSession,
    pub source: Text,
    pub message: Text,
}

impl OperatorBroadcast {
    #[must_use]
    pub fn admin_text(&self) -> Text {
        Text::translate(
            "chat.type.admin",
            vec![self.source.clone(), self.message.clone()],
        )
        .styled(Style::new().color(Color::GRAY).italic())
    }
}
