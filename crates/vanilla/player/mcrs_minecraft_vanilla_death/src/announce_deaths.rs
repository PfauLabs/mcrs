use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_player_death::DeathMessage;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSystemChatPacket;
use mcrs_minecraft_text::RawText;

pub(crate) fn announce_deaths(
    mut described: MessageReader<DeathMessage>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    for message in described.read() {
        let Ok(content) = RawText::from_text(&message.text) else {
            continue;
        };
        for target in [
            PacketTarget::AllPlayers,
            PacketTarget::SinglePlayer(PlayerSession::SERVER),
        ] {
            writer.write(mcrs_minecraft_engine_bus::to_target(
                target,
                PacketPayload::SystemChat(ClientboundSystemChatPacket {
                    content: content.clone(),
                    overlay: false,
                }),
            ));
        }
    }
}
