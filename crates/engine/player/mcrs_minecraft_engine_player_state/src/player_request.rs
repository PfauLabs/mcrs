use alloc::string::ToString;
use alloc::vec::Vec;
use bevy_ecs::change_detection::{DetectChanges, DetectChangesMut, Ref, Tick};
use bevy_ecs::entity::Entity;
use bevy_ecs::error::BevyError;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::{Message, MessageWriter, Messages};
use bevy_ecs::query::With;
use bevy_ecs::schedule::SystemSet;
use bevy_ecs::system::{Command, Commands, Local, Query, Res, ResMut};
use bevy_ecs::world::{Mut, World};
use bevy_math::DVec3;
use core::fmt;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket};
use mcrs_minecraft_engine_dimension::{RunningDimensions, own_dimension_key};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity_key::RequestRun;
use mcrs_minecraft_entity_value::PlayerSprinting;
use mcrs_minecraft_motion_state::{BodyRotation, OnGround, Transform, Velocity};
use mcrs_minecraft_player_motion_state::DimensionChange;
use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::level_info::{LevelState, level_info_packets};
use crate::teleport::{
    Arrival, ArrivalSpot, DepartureRequest, DepartureRequests, EntityTeleported, LevelLoad, Place,
    TeleportSync, place_player, within_world_bounds,
};

#[derive(EntityEvent, Clone, Debug, PartialEq)]
pub struct EntityTeleportChange {
    pub entity: Entity,
    pub from: Place,
    pub to: Place,
    pub cancelled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EntityTeleportRequest {
    pub entity: Entity,
    pub dimension: Option<ResourceKeyBuf<Dimension>>,
    pub arrival: Arrival,
    pub velocity: TeleportVelocity,
    pub body_yaw: TeleportBodyYaw,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TeleportVelocity {
    Keep,
    Set(DVec3),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeleportBodyYaw {
    Keep,
    FollowRotation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeleportRefusal {
    NoEntity,
    NoMotion,
    NoDimension,
    OtherDimension,
    OutOfWorld,
    NotFinite,
    Cancelled,
}

impl fmt::Display for TeleportRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoEntity => "a teleport names no entity",
            Self::NoMotion => "a teleport names an entity that lacks the state of a move",
            Self::NoDimension => "a teleport names a dimension that does not run",
            Self::OtherDimension => "only a player moves to another dimension",
            Self::OutOfWorld => "a teleport states a position outside the world",
            Self::NotFinite => "a teleport states a number that is not finite",
            Self::Cancelled => "an observer cancelled the teleport",
        })
    }
}

impl From<TeleportRefusal> for BevyError {
    fn from(refusal: TeleportRefusal) -> Self {
        let message = refusal.to_string();
        if refusal == TeleportRefusal::Cancelled {
            BevyError::debug(message)
        } else {
            BevyError::warning(message)
        }
    }
}

impl EntityTeleportRequest {
    #[must_use]
    pub fn to(entity: Entity, transform: Transform) -> Self {
        Self {
            entity,
            dimension: None,
            arrival: Arrival::absolute(transform),
            velocity: TeleportVelocity::Keep,
            body_yaw: TeleportBodyYaw::Keep,
        }
    }
}

impl Command for EntityTeleportRequest {
    type Out = Result<Place, TeleportRefusal>;

    fn apply(self, world: &mut World) -> Result<Place, TeleportRefusal> {
        let Self {
            entity,
            dimension,
            arrival,
            velocity,
            body_yaw,
        } = self;
        let (mover, held) = mover(world, entity)?;
        if mover == Mover::Mob
            && matches!(velocity, TeleportVelocity::Set(velocity) if !velocity.is_finite())
        {
            return Err(TeleportRefusal::NotFinite);
        }
        let from = Place {
            dimension: own_dimension_key(world)
                .ok_or(TeleportRefusal::NoDimension)?
                .clone(),
            transform: held,
        };
        let asked = Place {
            dimension: dimension.unwrap_or_else(|| from.dimension.clone()),
            transform: arrival.transform,
        };
        let origin = from.dimension.clone();
        let mut change = EntityTeleportChange {
            entity,
            from,
            to: asked.clone(),
            cancelled: false,
        };
        world.trigger_ref(&mut change);
        world.flush();
        if change.cancelled {
            return Err(TeleportRefusal::Cancelled);
        }
        let destination = change.to;
        let Transform {
            translation,
            rotation,
        } = destination.transform;
        if !within_world_bounds(translation) {
            return Err(TeleportRefusal::OutOfWorld);
        }
        if !(rotation.yaw().is_finite() && rotation.pitch().is_finite()) {
            return Err(TeleportRefusal::NotFinite);
        }
        let (mover, left) = self::mover(world, entity)?;
        let from = Place {
            dimension: origin,
            transform: left,
        };
        let stays = destination.dimension == from.dimension;
        let spot = match mover {
            Mover::Mob if !stays => return Err(TeleportRefusal::OtherDimension),
            Mover::Mob => {
                place_mob(world, entity, destination.transform, velocity, body_yaw);
                ArrivalSpot::Exact
            }
            Mover::Player(session) => {
                let arrival = if destination.dimension != asked.dimension {
                    arrival.redirected(destination.transform, DimensionChange::Changes)
                } else if destination.transform != asked.transform || left != held {
                    arrival.redirected(destination.transform, DimensionChange::Stays)
                } else {
                    arrival
                }
                .leaving(from.clone());
                let spot = arrival.spot();
                if move_player(world, entity, session, &destination, arrival)? == Placement::Waits {
                    return Ok(destination);
                }
                spot
            }
        };
        world.trigger(EntityTeleported { entity, from, spot });
        Ok(destination)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mover {
    Player(PlayerSession),
    Mob,
}

fn mover(world: &World, entity: Entity) -> Result<(Mover, Transform), TeleportRefusal> {
    let moved = world
        .get_entity(entity)
        .map_err(|_| TeleportRefusal::NoEntity)?;
    let held = moved.get().copied().ok_or(TeleportRefusal::NoMotion)?;
    if !moved.contains::<Player>() {
        return moved
            .contains::<Velocity>()
            .then_some((Mover::Mob, held))
            .ok_or(TeleportRefusal::NoMotion);
    }
    moved
        .get::<Owner>()
        .filter(|_| moved.contains::<TeleportSync>() && moved.contains::<OnGround>())
        .map(|&Owner(session)| (Mover::Player(session), held))
        .ok_or(TeleportRefusal::NoMotion)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Placement {
    Done,
    Waits,
}

fn move_player(
    world: &mut World,
    player: Entity,
    session: PlayerSession,
    to: &Place,
    arrival: Arrival,
) -> Result<Placement, TeleportRefusal> {
    let stays = own_dimension_key(world) == Some(&to.dimension);
    if !stays
        && !world
            .get_resource::<RunningDimensions>()
            .is_some_and(|running| running.iter().any(|open| open.key == to.dimension))
    {
        return Err(TeleportRefusal::NoDimension);
    }
    let waiting = take_waiting(world, player);
    let arrival = match &waiting {
        Some(Waiting::LevelEntry(replaced) | Waiting::LevelLoad(replaced)) => {
            arrival.taking_over(replaced)
        }
        None => arrival,
    };
    if !stays {
        world
            .get_resource_or_init::<DepartureRequests>()
            .order(DepartureRequest {
                player,
                to: to.dimension.clone(),
                arrival,
            });
        return Ok(Placement::Waits);
    }
    match waiting {
        Some(Waiting::LevelEntry(_)) => {
            world.write_message(EnterLevel { player, arrival });
            Ok(Placement::Waits)
        }
        Some(Waiting::LevelLoad(_)) => {
            world.write_message(PlayerRequest::place(player, arrival));
            Ok(Placement::Waits)
        }
        None => {
            let now = world.get_resource().copied().unwrap_or_default();
            let mut placed = world.entity_mut(player);
            let Ok((transform, sync, on_ground)) =
                placed.get_components_mut::<(&mut Transform, &mut TeleportSync, &mut OnGround)>()
            else {
                return Err(TeleportRefusal::NoMotion);
            };
            let packets = place_player(&arrival, session, now, transform, sync, on_ground);
            world.write_message_batch(packets);
            Ok(Placement::Done)
        }
    }
}

fn place_mob(
    world: &mut World,
    mob: Entity,
    to: Transform,
    velocity: TeleportVelocity,
    body_yaw: TeleportBodyYaw,
) {
    let mut moved = world.entity_mut(mob);
    if let TeleportVelocity::Set(velocity) = velocity
        && let Some(mut held) = moved.get_mut::<Velocity>()
    {
        held.set_if_neq(Velocity(velocity));
    }
    if let Some(mut held) = moved.get_mut::<OnGround>() {
        held.set_if_neq(OnGround(true));
    }
    if let Some(mut held) = moved.get_mut::<BodyRotation>() {
        let body_yaw = match body_yaw {
            TeleportBodyYaw::Keep => held.body_yaw,
            TeleportBodyYaw::FollowRotation => to.rotation.yaw(),
        };
        held.set_if_neq(BodyRotation {
            head_yaw: to.rotation.yaw(),
            body_yaw,
        });
    }
    if moved.get::<Transform>() != Some(&to) {
        moved.insert(to);
    }
}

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

enum Waiting {
    LevelEntry(Arrival),
    LevelLoad(Arrival),
}

fn take_waiting(world: &mut World, player: Entity) -> Option<Waiting> {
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
                    spot: arrival.spot(),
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
