use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Changed, DetectChangesMut, Populated, Query, Res, With};
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{
    CommandTreePackets, DefaultOpLevel, OpLevelAnnounced, OpList, PlayerOpLevel,
};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundEntityEvent;

#[derive(
    Component, Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize,
)]
pub struct AnnouncedOpLevel(pub PlayerOpLevel);

pub(crate) fn refresh_op_levels(
    ops: Res<OpList>,
    default_level: Res<DefaultOpLevel>,
    mut players: Query<(&EntityUuid, &mut PlayerOpLevel), With<Owner>>,
) {
    for (uuid, mut op_level) in &mut players {
        op_level.set_if_neq(ops.level_of(&uuid.0, *default_level));
    }
}

pub(crate) fn send_op_level(
    mut players: Populated<
        (Entity, &PlayerOpLevel, &mut AnnouncedOpLevel, &Owner),
        Changed<PlayerOpLevel>,
    >,
    commands: Option<Res<CommandTreePackets>>,
    mut packet_writer: MessageWriter<OutboundPlayerPacket>,
    mut announced_levels: MessageWriter<OpLevelAnnounced>,
) {
    for (player, op_level, announced, &Owner(session)) in &mut players {
        if !announced
            .map_unchanged(|announced| &mut announced.0)
            .set_if_neq(*op_level)
        {
            continue;
        }
        op_level_packets(session, *op_level, commands.as_deref(), |packet| {
            packet_writer.write(packet);
        });
        announced_levels.write(OpLevelAnnounced {
            player,
            session,
            level: *op_level,
        });
    }
}

pub(crate) fn op_level_packets(
    session: PlayerSession,
    op_level: PlayerOpLevel,
    commands: Option<&CommandTreePackets>,
    mut push: impl FnMut(OutboundPlayerPacket),
) {
    push(to(
        session,
        PacketPayload::OpLevelEntityEvent(ClientboundEntityEvent {
            entity_id: player_network_id(session),
            entity_status: op_level.entity_status(),
        }),
    ));
    if let Some(packet) = commands.and_then(|commands| commands.to_player(session, op_level)) {
        push(packet);
    }
}
