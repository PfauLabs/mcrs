use alloc::string::ToString;
use alloc::vec::Vec;
use bevy_ecs::change_detection::{DetectChangesMut, Mut};
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::error::BevyError;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Command;
use bevy_ecs::world::World;
use bevy_math::DVec3;
use core::fmt;
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_dimension::{RunningDimensions, own_dimension_key};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_motion_state::{BodyRotation, OnGround, Rotation, Transform, Velocity};
use mcrs_minecraft_player_motion_state::{DimensionChange, Teleport, teleported};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::KeptPlayerData;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundPlayerLookAt, ClientboundPlayerPosition,
};

use mcrs_minecraft_resource::ResourceKeyBuf;

use crate::player_request::{EnterLevel, PlayerRequest, Waiting, take_waiting};
use crate::saved_transform;
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket, PacketPayload, to};

pub const MAX_XZ_BLOCKS: i32 = 30_000_000;
pub const MAX_XZ: f64 = MAX_XZ_BLOCKS as f64;
pub const MAX_Y: f64 = 20_000_000.0;

#[must_use]
pub fn within_world_bounds(position: DVec3) -> bool {
    let block = position.floor();
    (-MAX_XZ..MAX_XZ).contains(&block.x)
        && (-MAX_XZ..MAX_XZ).contains(&block.z)
        && (-MAX_Y..MAX_Y).contains(&block.y)
}

pub const OFFSET_THRESHOLD: f64 = 0.001;

pub const RESEND_INTERVAL: i64 = 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub dimension: ResourceKeyBuf<Dimension>,
    pub transform: Transform,
}

#[derive(EntityEvent, Clone, Debug, PartialEq)]
pub struct EntityTeleportChange {
    pub entity: Entity,
    pub from: Place,
    pub to: Place,
    pub cancelled: bool,
}

#[derive(EntityEvent, Clone, Debug, PartialEq)]
pub struct EntityTeleported {
    pub entity: Entity,
    pub from: Place,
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
        match mover {
            Mover::Mob if !stays => return Err(TeleportRefusal::OtherDimension),
            Mover::Mob => place_mob(world, entity, destination.transform, velocity, body_yaw),
            Mover::Player(session) => {
                let arrival = if destination.dimension != asked.dimension {
                    arrival.redirected(destination.transform, DimensionChange::Changes)
                } else if destination.transform != asked.transform || left != held {
                    arrival.redirected(destination.transform, DimensionChange::Stays)
                } else {
                    arrival
                }
                .leaving(from.clone());
                if move_player(world, entity, session, &destination, arrival)? == Placement::Waits {
                    return Ok(destination);
                }
            }
        }
        world.trigger(EntityTeleported { entity, from });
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

pub(crate) fn place_player(
    arrival: &Arrival,
    session: PlayerSession,
    now: GameTime,
    mut transform: Mut<'_, Transform>,
    mut sync: Mut<'_, TeleportSync>,
    mut on_ground: Mut<'_, OnGround>,
) -> impl Iterator<Item = OutboundPlayerPacket> + use<> {
    transform.set_if_neq(arrival.transform);
    if arrival.from.is_some() {
        on_ground.set_if_neq(OnGround(true));
    }
    let teleport_id = sync.sent(arrival.transform, now);
    let position = PacketPayload::PlayerPosition(arrival.position_packet(teleport_id));
    let look_at = arrival.look_at.clone().map(PacketPayload::PlayerLookAt);
    core::iter::once(position)
        .chain(look_at)
        .map(move |payload| to(session, payload))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Arrival {
    pub(crate) from: Option<Place>,
    pub(crate) transform: Transform,
    position: DVec3,
    look: Look,
    flags: RelativeFlags,
    look_at: Option<ClientboundPlayerLookAt>,
    pub(crate) level_load: LevelLoad,
    kept: KeptPlayerData,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LevelLoad {
    #[default]
    Kept,
    Starts,
}

impl Arrival {
    pub fn absolute(transform: Transform) -> Self {
        Self {
            from: None,
            transform,
            position: transform.translation,
            look: transform.rotation.into(),
            flags: RelativeFlags::default(),
            look_at: None,
            level_load: LevelLoad::Kept,
            kept: KeptPlayerData::new()
                .with_attribute_modifiers(true)
                .with_entity_data(true),
        }
    }

    #[must_use]
    pub fn stepped(transform: Transform, step: &Teleport) -> Self {
        Self {
            position: step.position,
            look: step.look,
            flags: step.relative,
            ..Self::absolute(transform)
        }
    }

    #[must_use]
    pub fn respawned(transform: Transform) -> Self {
        Self {
            level_load: LevelLoad::Starts,
            kept: KeptPlayerData::new(),
            ..Self::absolute(transform)
        }
    }

    #[must_use]
    pub fn facing(self, look_at: Option<ClientboundPlayerLookAt>) -> Self {
        Self { look_at, ..self }
    }

    #[must_use]
    pub fn starting_level_load(self) -> Self {
        Self {
            level_load: LevelLoad::Starts,
            ..self
        }
    }

    #[must_use]
    pub const fn transform(&self) -> Transform {
        self.transform
    }

    #[must_use]
    pub const fn kept(&self) -> KeptPlayerData {
        self.kept
    }

    #[must_use]
    fn leaving(self, from: Place) -> Self {
        Self {
            from: Some(from),
            ..self
        }
    }

    #[must_use]
    fn taking_over(self, replaced: &Self) -> Self {
        Self {
            from: replaced.from.clone().or(self.from),
            look_at: self.look_at,
            level_load: LevelLoad::Starts,
            kept: replaced.kept,
            ..Self::absolute(self.transform)
        }
    }

    #[must_use]
    fn redirected(self, to: Transform, dimension: DimensionChange) -> Self {
        let turned = to.rotation != self.transform.rotation;
        let look_at = self
            .look_at
            .filter(|_| dimension == DimensionChange::Stays && !turned);
        Self {
            from: self.from,
            look_at,
            level_load: self.level_load,
            kept: self.kept,
            ..Self::absolute(to)
        }
    }

    pub fn position_packet(&self, teleport_id: i32) -> ClientboundPlayerPosition {
        ClientboundPlayerPosition {
            teleport_id: VarInt(teleport_id),
            position: self.position,
            velocity: DVec3::ZERO,
            look: self.look,
            flags: self.flags,
        }
    }
}

#[derive(Resource, Default)]
pub struct DepartureRequests(Vec<DepartureRequest>);

pub struct DepartureRequest {
    pub player: Entity,
    pub to: ResourceKeyBuf<Dimension>,
    pub arrival: Arrival,
}

impl DepartureRequests {
    pub fn destination(&self, player: Entity) -> Option<&ResourceKeyBuf<Dimension>> {
        self.0
            .iter()
            .find(|request| request.player == player)
            .map(|request| &request.to)
    }

    pub fn players(&self) -> impl Iterator<Item = Entity> + '_ {
        self.0.iter().map(|request| request.player)
    }

    pub fn order(&mut self, request: DepartureRequest) {
        self.cancel(request.player);
        self.0.push(request);
    }

    pub fn cancel(&mut self, player: Entity) -> Option<DepartureRequest> {
        let waiting = self.0.iter().position(|request| request.player == player)?;
        Some(self.0.remove(waiting))
    }

    pub fn take(&mut self) -> Vec<DepartureRequest> {
        core::mem::take(&mut self.0)
    }
}

#[derive(Component, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct TeleportSync {
    last_id: Option<i32>,
    pending: Option<PendingTeleport>,
    #[serde(with = "saved_transform")]
    synced_transform: Transform,
    client_level: ClientLevel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ClientLevel {
    #[default]
    Current,
    Previous,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PendingTeleport {
    pub id: i32,
    #[serde(with = "saved_transform")]
    pub destination: Transform,
    pub sent_at: GameTime,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AcceptOutcome {
    Confirmed,
    Ignored,
    Invalid,
    Mismatch { destination: Transform },
}

impl TeleportSync {
    pub fn pending(&self) -> Option<&PendingTeleport> {
        self.pending.as_ref()
    }

    pub fn client_level(&self) -> ClientLevel {
        self.client_level
    }

    pub fn arrived(&mut self) {
        self.client_level = ClientLevel::Previous;
    }

    pub fn sent(&mut self, destination: Transform, now: GameTime) -> i32 {
        let id = self.last_id.map_or(1, |id| {
            id.checked_add(1).filter(|id| *id != i32::MAX).unwrap_or(0)
        });
        self.last_id = Some(id);
        self.pending = Some(PendingTeleport {
            id,
            destination,
            sent_at: now,
        });
        self.synced_transform = destination;
        id
    }

    pub fn resend_due(&self, now: GameTime) -> Option<Transform> {
        self.pending
            .filter(|pending| now.0.saturating_sub(pending.sent_at.0) > RESEND_INTERVAL)
            .map(|pending| pending.destination)
    }

    pub(crate) fn accept(&mut self, id: i32, position: DVec3, look: Rotation) -> AcceptOutcome {
        let Some(pending) = self.pending else {
            return if self.last_id == Some(id) {
                AcceptOutcome::Invalid
            } else {
                AcceptOutcome::Ignored
            };
        };
        if pending.id != id {
            return AcceptOutcome::Ignored;
        }
        self.client_level = ClientLevel::Current;
        if position.distance(pending.destination.translation) < OFFSET_THRESHOLD {
            self.pending = None;
            self.synced_transform = pending.destination.with_rotation(look);
            AcceptOutcome::Confirmed
        } else {
            AcceptOutcome::Mismatch {
                destination: pending.destination,
            }
        }
    }

    pub fn diverged_from(&self, transform: Transform) -> Option<Transform> {
        (self.synced_transform != transform).then_some(self.synced_transform)
    }

    pub(crate) fn client_moved_to(&mut self, transform: Transform) {
        self.synced_transform = transform;
    }
}

#[must_use]
pub fn teleport_to(known: Transform, destination: Transform) -> Teleport {
    let mut relative = RelativeFlags::VELOCITY;
    let look = if destination.rotation == known.rotation {
        relative |= RelativeFlags::ROTATION;
        Look::default()
    } else {
        destination.rotation.into()
    };
    Teleport {
        position: destination.translation,
        velocity: DVec3::ZERO,
        look,
        relative,
    }
}

#[must_use]
pub fn landing(known: Transform, teleport: &Teleport) -> Transform {
    let moved = teleported(
        known.translation,
        DVec3::ZERO,
        known.rotation.into(),
        teleport,
    );
    Transform {
        translation: moved.position,
        rotation: moved.rotation,
    }
}

#[must_use]
pub(crate) fn position_packet(teleport_id: i32, teleport: &Teleport) -> ClientboundPlayerPosition {
    ClientboundPlayerPosition {
        teleport_id: VarInt(teleport_id),
        position: teleport.position,
        velocity: teleport.velocity,
        look: teleport.look,
        flags: teleport.relative,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64) -> Transform {
        Transform::default().with_translation(DVec3::new(x, 64.0, 0.0))
    }

    #[test]
    fn a_teleport_that_keeps_the_rotation_sends_it_relative_and_keeps_the_velocity() {
        let known = at(0.0).with_rotation(Rotation::new(720.0, 10.0));
        let destination = at(5.0).with_rotation(known.rotation);
        let packet = position_packet(7, &teleport_to(known, destination));
        let relative = RelativeFlags::ROTATION | RelativeFlags::VELOCITY;
        assert_eq!(
            (packet.teleport_id.0, packet.position, packet.velocity),
            (7, DVec3::new(5.0, 64.0, 0.0), DVec3::ZERO),
            "MVC-RSP-001: an absolute position"
        );
        assert_eq!(
            (packet.look.yaw, packet.look.pitch, packet.flags),
            (0.0, 0.0, relative),
            "MVC-RSP-001: yaw and pitch 0 with both rotation bits"
        );
    }

    #[test]
    fn a_turn_sends_the_raw_rotation_and_the_client_lands_on_the_server_transform() {
        let known = at(0.0);
        let destination = at(5.0).with_rotation(Rotation::new(720.0, -30.0));
        let teleport = teleport_to(known, destination);
        let packet = position_packet(1, &teleport);
        assert_eq!((packet.look.yaw, packet.look.pitch), (720.0, -30.0));
        assert!(!packet.flags.contains(RelativeFlags::YAW));
        assert_eq!(landing(known, &teleport), destination, "PHY-SRV-010");
    }

    #[test]
    fn the_first_teleport_has_id_1_and_each_later_one_the_next_id() {
        let mut state = TeleportSync::default();
        let ids = [
            state.sent(at(0.0), GameTime(0)),
            state.sent(at(1.0), GameTime(0)),
            state.sent(at(1.0), GameTime(0)),
        ];
        assert_eq!(ids, [1, 2, 3], "TP-CONFIRM-ID-001, TP-CONFIRM-ID-002");

        let mut state = TeleportSync {
            last_id: Some(i32::MAX - 2),
            ..TeleportSync::default()
        };
        let ids = [
            state.sent(at(0.0), GameTime(0)),
            state.sent(at(0.0), GameTime(0)),
        ];
        assert_eq!(ids, [i32::MAX - 1, 0], "TP-CONFIRM-ID-003");
    }

    #[test]
    fn only_an_accept_of_the_newest_id_at_the_destination_confirms() {
        let mut state = TeleportSync::default();
        let older = state.sent(at(0.0), GameTime(0));
        let newest = state.sent(at(10.0), GameTime(0));
        let destination = DVec3::new(10.0, 64.0, 0.0);
        let look = Rotation::new(0.0, 0.0);

        assert_eq!(
            state.accept(older, destination, look),
            AcceptOutcome::Ignored
        );
        assert_eq!(state.accept(99, destination, look), AcceptOutcome::Ignored);
        assert_eq!(
            state.accept(newest, destination + DVec3::X * 5.0, look),
            AcceptOutcome::Mismatch {
                destination: at(10.0)
            },
            "MVC-LAT-008: an accept away from the destination is a correction",
        );
        assert!(state.pending().is_some(), "TP-CONFIRM-ACC-002");
        assert_eq!(
            state.accept(newest, destination + DVec3::X * 0.0005, look),
            AcceptOutcome::Confirmed
        );
        assert!(state.pending().is_none());
        assert_eq!(
            state.accept(newest, destination, look),
            AcceptOutcome::Invalid,
            "TP-CONFIRM-ACC-005"
        );
        assert_eq!(
            state.accept(newest + 1000, destination, look),
            AcceptOutcome::Ignored,
            "TP-CONFIRM-ACC-006"
        );
    }

    #[test]
    fn a_move_resends_the_pending_teleport_once_more_than_20_ticks_passed() {
        let mut state = TeleportSync::default();
        state.sent(at(3.0), GameTime(100));
        assert_eq!(state.resend_due(GameTime(120)), None, "TP-CONFIRM-RES-006");
        assert_eq!(
            state.resend_due(GameTime(121)),
            Some(at(3.0)),
            "TP-CONFIRM-RES-002, TP-CONFIRM-RES-006"
        );
    }
}
