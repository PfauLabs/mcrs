use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget, system_chat, to_target};
use mcrs_minecraft_engine_player_death::DeathMessage;
use mcrs_minecraft_text::RawText;

pub(crate) fn announce_deaths(
    mut described: MessageReader<DeathMessage>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    for message in described.read() {
        let Ok(content) = RawText::from_text(&message.text) else {
            continue;
        };
        writer.write(to_target(PacketTarget::AllPlayers, system_chat(content)));
    }
}
