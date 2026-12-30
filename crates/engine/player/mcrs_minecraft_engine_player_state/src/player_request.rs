use alloc::vec::Vec;
use bevy_ecs::change_detection::{DetectChanges, Ref, Tick};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageWriter, Messages};
use bevy_ecs::query::With;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::{Commands, Local, Query, Res, ResMut};
use bevy_ecs::world::{Mut, World};
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity_key::RequestRun;
use mcrs_minecraft_entity_value::PlayerSprinting;
use mcrs_minecraft_motion_state::{OnGround, Transform};

use crate::level_info::{LevelState, level_info_packets};
use crate::teleport::{
    Arrival, DepartureRequests, EntityTeleported, LevelLoad, TeleportSync, place_player,
};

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

#[derive(Message, Clone, Debug)]
pub struct EnterLevel {
    pub player: Entity,
    pub arrival: Arrival,
}

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LevelLoadStarts(PlayerSession);

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PlayerWrite {
    Place(Arrival),
    StopSprint { read_at: Tick },
}

pub(crate) enum Waiting {
    LevelEntry(Arrival),
    LevelLoad(Arrival),
}

pub(crate) fn take_waiting(world: &mut World, player: Entity) -> Option<Waiting> {
    let departure = world
        .get_resource_mut::<DepartureRequests>()
        .and_then(|mut departures| departures.cancel(player))
        .map(|departure| departure.arrival)
        .filter(|arrival| arrival.level_load == LevelLoad::Starts);
    let entry = take_of(world, |entry: &EnterLevel| entry.player == player)
        .pop()
        .map(|entry| entry.arrival);
    let placement = take_of(world, |request: &PlayerRequest| {
        request.player == player && matches!(request.write, PlayerWrite::Place(_))
    })
    .into_iter()
    .rev()
    .find_map(|request| match request.write {
        PlayerWrite::Place(arrival) if arrival.level_load == LevelLoad::Starts => Some(arrival),
        _ => None,
    });
    entry
        .or(departure)
        .map(Waiting::LevelEntry)
        .or(placement.map(Waiting::LevelLoad))
}

fn take_of<M: Message>(world: &mut World, taken: impl Fn(&M) -> bool) -> Vec<M> {
    let Some(mut messages) = world.get_resource_mut::<Messages<M>>() else {
        return Vec::new();
    };
    if messages.is_empty() {
        return Vec::new();
    }
    let (taken, left): (Vec<M>, Vec<M>) = messages.drain().partition(taken);
    messages.write_batch(left);
    taken
}

type Targets<'w, 's> = Query<
    'w,
    's,
    (
        &'static Owner,
        Option<(
            Mut<'static, Transform>,
            Mut<'static, TeleportSync>,
            Mut<'static, OnGround>,
        )>,
        Option<Ref<'static, PlayerSprinting>>,
    ),
    With<Player>,
>;

pub(crate) fn apply_player_requests(
    mut messages: ResMut<Messages<PlayerRequest>>,
    mut run: Local<RequestRun<PlayerRequest>>,
    mut targets: Targets,
    game_time: Res<GameTime>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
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
            && let Some((transform, sync, on_ground)) = placed
        {
            packets.write_batch(place_player(
                arrival, session, *game_time, transform, sync, on_ground,
            ));
            if let Some(from) = arrival.from.clone() {
                commands.trigger(EntityTeleported {
                    entity: target,
                    from,
                });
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
                        && sprinting.0
                        && sprinting.last_changed() == read_at
                    {
                        commands.entity(target).try_insert(PlayerSprinting(false));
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
