use crate::op_level::{AnnouncedOpLevel, op_level_packets};
use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageWriter, Messages};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::With;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::{Query, Res, ResMut, SystemParam};
use mcrs_minecraft_core::WorldDifficulty;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_bus::{OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_dimension::{Dimension, DimensionTypeId};
use mcrs_minecraft_engine_player_state::{
    Arrival, EntityTeleported, PlayerRequest, SentAbilities, respawn_packet,
};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_shared::{
    CommandTreePackets, DefaultOpLevel, OpList, PlayerEnteredWorld, PlayerFlying, PlayerOpLevel,
    change_difficulty,
};
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_game_mode::{AbilitySpeeds, PlayerGameMode};
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerAbilities;
use mcrs_minecraft_resource::ResourceKeyBuf;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EnterLevelSet;

#[derive(Message, Clone, Debug)]
pub struct EnterLevel {
    pub player: Entity,
    pub arrival: Arrival,
}

type EnteringPlayer = (
    &'static Owner,
    &'static EntityUuid,
    &'static PlayerGameMode,
    &'static AbilitySpeeds,
    &'static PlayerFlying,
    &'static mut SentAbilities,
    &'static mut PlayerOpLevel,
    &'static mut AnnouncedOpLevel,
);

pub(crate) fn enter_levels(
    mut entries: ResMut<Messages<EnterLevel>>,
    level: LevelResources,
    dimension: Query<(&ResourceKeyBuf<DimensionKey>, &DimensionTypeId), With<Dimension>>,
    ops: Res<OpList>,
    default_op_level: Res<DefaultOpLevel>,
    mut players: Query<EnteringPlayer>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut placements: MessageWriter<PlayerRequest>,
    mut entered: MessageWriter<PlayerEnteredWorld>,
) {
    for EnterLevel { player, arrival } in entries.drain() {
        let Ok((key, dimension_type)) = dimension.single() else {
            tracing::error!(?player, "a player enters a world without one dimension");
            continue;
        };
        let Ok((
            &Owner(session),
            uuid,
            game_mode,
            &speeds,
            &flying,
            mut sent,
            mut op_level,
            mut announced,
        )) = players.get_mut(player)
        else {
            tracing::error!(?player, "a player lacks the state its level entry sends");
            continue;
        };
        op_level.set_if_neq(ops.level_of(&uuid.0, *default_op_level));
        let op_level = *op_level;
        announced.set_if_neq(AnnouncedOpLevel(op_level));
        let abilities = ClientboundPlayerAbilities::new(game_mode.0, speeds, flying.0);
        sent.set_if_neq(SentAbilities::from(&abilities));
        packets.write(to(
            session,
            respawn_packet(dimension_type.0, key.clone(), game_mode.0, arrival.kept()),
        ));
        level.entry_packets(session, op_level, |packet| {
            packets.write(packet);
        });
        packets.write(to(session, PacketPayload::PlayerAbilities(abilities)));
        placements.write(PlayerRequest::place(player, arrival.starting_level_load()));
        entered.write(PlayerEnteredWorld { player });
    }
}

pub(crate) fn redirect_level_entries(
    teleported: On<EntityTeleported>,
    placed: Query<&Transform>,
    mut entries: ResMut<Messages<EnterLevel>>,
) {
    let player = teleported.entity;
    let Ok(&transform) = placed.get(player) else {
        return;
    };
    if entries.is_empty() {
        return;
    }
    let redirected: Vec<EnterLevel> = entries
        .drain()
        .map(|entry| {
            if entry.player == player {
                EnterLevel {
                    arrival: entry.arrival.moved_to(transform),
                    ..entry
                }
            } else {
                entry
            }
        })
        .collect();
    entries.write_batch(redirected);
}

#[derive(SystemParam)]
pub(crate) struct LevelResources<'w> {
    commands: Option<Res<'w, CommandTreePackets>>,
    difficulty: Option<Res<'w, WorldDifficulty>>,
}

impl LevelResources<'_> {
    pub(crate) fn entry_packets(
        &self,
        session: PlayerSession,
        op_level: PlayerOpLevel,
        mut push: impl FnMut(OutboundPlayerPacket),
    ) {
        let difficulty = self.difficulty.as_deref().copied().unwrap_or_default();
        push(to(session, change_difficulty(difficulty)));
        op_level_packets(session, op_level, self.commands.as_deref(), push);
    }
}
