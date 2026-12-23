use bevy_ecs::world::World;
use mcrs_minecraft_engine_bus::{PacketTarget, system_chat, to_target};
use mcrs_minecraft_engine_shared::{GameProfile, player_display_name};
use mcrs_minecraft_text::{Color, IntoText, RawText, Text};

pub(crate) fn presence_text(profile: &GameProfile, key: &'static str) -> Text {
    let name = player_display_name(&profile.username, profile.id);
    Text::translate(key, vec![name]).color(Color::YELLOW)
}

pub(crate) fn send_line(world: &mut World, message: Option<Text>, audience: PacketTarget) {
    let Some(message) = message else {
        return;
    };
    match RawText::from_text(&message) {
        Ok(content) => {
            world.write_message(to_target(audience, system_chat(content)));
        }
        Err(error) => tracing::warn!(%error, "a join or leave line does not encode; it is dropped"),
    }
}
