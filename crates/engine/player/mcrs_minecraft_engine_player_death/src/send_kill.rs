use alloc::vec::Vec;

use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::query::With;
use bevy_ecs::system::{Local, Query};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload};
use mcrs_minecraft_engine_damage::Died;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_text::Text;

use crate::DeathMessage;

pub(crate) fn send_kill(
    mut died: MessageReader<Died>,
    mut described: MessageReader<DeathMessage>,
    players: Query<&Owner, With<Player>>,
    mut writer: MessageWriter<OutboundPlayerPacket>,
    mut recent: Local<Vec<DeathMessage>>,
) {
    recent.clear();
    recent.extend(described.read().cloned());
    for death in died.read() {
        let Ok(&Owner(session)) = players.get(death.target) else {
            continue;
        };
        let message = recent
            .iter()
            .rev()
            .find(|message| message.player == death.target)
            .map_or_else(Text::default, |message| message.text.clone());
        writer.write(mcrs_minecraft_engine_bus::to(
            session,
            PacketPayload::PlayerCombatKill {
                player_id: VarInt(player_network_id(session)),
                message,
            },
        ));
    }
}
