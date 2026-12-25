use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut, Ref, Tick};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageWriter, Messages};
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::{Commands, Local, Query, Res, ResMut};
use bevy_ecs::world::Mut;
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity_key::RequestRun;

use crate::level_info::{LevelState, level_info_packets};
use crate::player_sprinting::PlayerSprinting;
use crate::teleport::{Arrival, ColumnLandings, LevelLoad, TeleportSync};

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayerMotionSet {
    OrderRequests,
    PacketRequests,
    Requests,
    Teleport,
}

#[derive(Message, Clone, Debug, PartialEq)]
pub struct PlayerRequest {
    pub(crate) player: Entity,
    pub(crate) write: PlayerWrite,
}

impl PlayerRequest {
    #[must_use]
    pub const fn place(player: Entity, arrival: Arrival) -> Self {
        Self {
            player,
            write: PlayerWrite::Place(arrival),
        }
    }

    #[must_use]
    pub const fn stop_sprint(player: Entity, read_at: Tick) -> Self {
        Self {
            player,
            write: PlayerWrite::StopSprint { read_at },
        }
    }
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LevelLoadStarts(PlayerSession);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PlayerWrite {
    Place(Arrival),
    StopSprint { read_at: Tick },
}

type Targets<'w, 's> = Query<
    'w,
    's,
    (
        &'static Owner,
        Option<(Mut<'static, Transform>, Mut<'static, TeleportSync>)>,
        Option<Ref<'static, PlayerSprinting>>,
    ),
>;

pub(crate) fn apply_player_requests(
    mut messages: ResMut<Messages<PlayerRequest>>,
    mut run: Local<RequestRun<PlayerRequest>>,
    mut targets: Targets,
    game_time: Res<GameTime>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut landings: ColumnLandings,
    mut level_loads: MessageWriter<LevelLoadStarts>,
    mut commands: Commands,
) {
    for (target, group) in run.groups(messages.drain(), |request| request.player) {
        let Ok((&Owner(session), placed, sprinting)) = targets.get_mut(target) else {
            continue;
        };
        let placement = group
            .clone()
            .rev()
            .find_map(|request| match &request.write {
                PlayerWrite::Place(arrival) => Some(arrival),
                PlayerWrite::StopSprint { .. } => None,
            });
        if let Some(arrival) = placement
            && let Some((mut transform, mut sync)) = placed
        {
            transform.set_if_neq(arrival.transform);
            let misses_column = landings.misses_column(target, &sync, arrival.transform);
            let teleport_id = sync.sent(arrival.transform, *game_time);
            packets.write(to(
                session,
                PacketPayload::PlayerPosition(arrival.position_packet(teleport_id)),
            ));
            if let Some(look_at) = arrival.look_at.clone() {
                packets.write(to(session, PacketPayload::PlayerLookAt(look_at)));
            }
            if misses_column {
                landings.land_with_column(session, &mut sync, arrival.transform, *game_time);
            }
        }
        let mut level_load = LevelLoad::Kept;
        for request in group {
            match request.write {
                PlayerWrite::Place(Arrival {
                    level_load: LevelLoad::Starts,
                    ..
                }) => level_load = LevelLoad::Starts,
                PlayerWrite::Place(_) => {}
                PlayerWrite::StopSprint { read_at } => {
                    if let Some(sprinting) = sprinting.as_ref()
                        && sprinting.is_sprinting()
                        && sprinting.last_changed() == read_at
                    {
                        commands.entity(target).insert(PlayerSprinting(false));
                    }
                }
            }
        }
        if level_load == LevelLoad::Starts {
            level_loads.write(LevelLoadStarts(session));
        }
    }
}

pub(crate) fn send_level_packets(
    mut starts: ResMut<Messages<LevelLoadStarts>>,
    level: LevelState,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    for LevelLoadStarts(session) in starts.drain() {
        level_info_packets(session, level.level_info(), |packet| {
            packets.write(packet);
        });
    }
}
