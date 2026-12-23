use bevy_ecs::message::MessageReader;
use bevy_ecs::message::MessageWriter;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketTarget, announce_to};
use mcrs_minecraft_engine_player_death::DeathMessage;

pub(crate) fn announce_deaths(
    mut described: MessageReader<DeathMessage>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
) {
    writer.write_batch(
        described
            .read()
            .filter_map(|message| announce_to(PacketTarget::AllPlayers, &message.text)),
    );
}
