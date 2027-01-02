use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::system::{Commands, Query, ResMut};
use glam::DVec3;
use mcrs_engine_tile_delta::EntityEvent;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, send_own_entity_state};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityMotion;
use mcrs_minecraft_protocol_field::LpVec3;
use mcrs_minecraft_replication::{MobSignal, PlayerData};
use mcrs_minecraft_wire::VarInt;

use crate::replicated::Replicated;
use mcrs_minecraft_engine_shared::TileEvents;

#[derive(Message, Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct PlayerSignal {
    pub player: Entity,
    pub signal: MobSignal,
}

impl PlayerSignal {
    #[must_use]
    pub const fn new(player: Entity, signal: MobSignal) -> Self {
        Self { player, signal }
    }
}

#[derive(bevy_ecs::event::EntityEvent, Clone, Copy, Debug, PartialEq)]
pub struct VelocitySent {
    pub entity: Entity,
    pub velocity: DVec3,
}

pub fn send_velocity(
    commands: &mut Commands<'_, '_>,
    packets: &mut MessageWriter<'_, OutboundPlayerPacket>,
    owner: &Owner,
    sent: VelocitySent,
) {
    let packet = ClientboundSetEntityMotion {
        entity_id: VarInt(player_network_id(owner.0)),
        velocity: LpVec3(sent.velocity),
    };
    send_own_entity_state(packets, owner.0, &packet, "velocity");
    commands.trigger(sent);
}

pub(crate) fn publish_player_signals(
    mut signals: MessageReader<PlayerSignal>,
    players: Query<&Replicated>,
    mut events: ResMut<TileEvents>,
) {
    for signal in signals.read() {
        if let Ok(replicated) = players.get(signal.player) {
            events.push(
                replicated.tile,
                replicated.id,
                EntityEvent::Data(PlayerData::Signal(signal.signal).into()),
            );
        }
    }
}
