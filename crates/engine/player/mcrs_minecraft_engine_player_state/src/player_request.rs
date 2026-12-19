use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut, Tick};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageWriter, Messages};
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::{Local, Query, Res, ResMut};
use bevy_ecs::world::Mut;
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_key::{RequestOrder, RequestRun};

use crate::player_sprinting::PlayerSprinting;
use crate::respawn_packet::level_load_start;
use crate::teleport::{Arrival, LevelLoad, TeleportSync};

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayerMotionSet {
    OrderRequests,
    Movement,
    PacketRequests,
    Requests,
    Teleport,
}

#[derive(Message, Clone, Debug, PartialEq)]
pub struct PlayerRequest {
    pub(crate) player: Entity,
    pub(crate) order: RequestOrder,
    pub(crate) write: PlayerWrite,
}

impl PlayerRequest {
    #[must_use]
    pub const fn place(player: Entity, arrival: Arrival) -> Self {
        Self {
            player,
            order: RequestOrder::Arrival,
            write: PlayerWrite::Place(arrival),
        }
    }

    #[must_use]
    pub const fn stop_sprint(player: Entity, read_at: Tick) -> Self {
        Self {
            player,
            order: RequestOrder::Arrival,
            write: PlayerWrite::StopSprint { read_at },
        }
    }
}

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
        Option<Mut<'static, PlayerSprinting>>,
    ),
>;

pub(crate) fn apply_player_requests(
    mut messages: ResMut<Messages<PlayerRequest>>,
    mut run: Local<RequestRun<PlayerRequest>>,
    mut targets: Targets,
    time: Res<GameTime>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    for (target, group) in run.groups(messages.drain(), |request| (request.player, request.order)) {
        let Ok((&Owner(session), placed, mut sprinting)) = targets.get_mut(target) else {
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
            let teleport_id = sync.sent(arrival.transform, *time);
            packets.write(to(
                session,
                PacketPayload::PlayerPosition(arrival.position_packet(teleport_id)),
            ));
            if let Some(look_at) = arrival.look_at.clone() {
                packets.write(to(session, PacketPayload::PlayerLookAt(look_at)));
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
                    if let Some(sprinting) = sprinting.as_mut()
                        && sprinting.last_changed() == read_at
                    {
                        sprinting.set_if_neq(PlayerSprinting(false));
                    }
                }
            }
        }
        if level_load == LevelLoad::Starts {
            packets.write(to(session, level_load_start()));
        }
    }
}
