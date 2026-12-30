use alloc::vec::Vec;
use bevy_app::{FixedPostUpdate, FixedPreUpdate, FixedUpdate, Plugin};
use bevy_ecs::prelude::{
    Changed, Component, DetectChangesMut, Entity, MessageWriter, Mut, On, Populated, Query, Res,
    With, Without, on_message,
};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemParam;
use bevy_ecs::system::{If, Single};
use bevy_math::DVec3;
use mcrs_minecraft_engine_bus::{
    DisconnectCause, GameTime, OutboundPlayerPacket, PacketPayload, disconnect, to,
};
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_dimension::{Dimension, InDimension};
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_health::{HealthSet, LifeReset};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_shared::{DimInboxDrain, PlayerFlying};
use mcrs_minecraft_engine_tick::{TickSet, messages_pending};
use mcrs_minecraft_motion_state::{FallDistance, FluidContact, OnGround, Rotation, Transform};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundClientTickEnd, ServerboundMovePlayerPos,
    ServerboundMovePlayerPosRot, ServerboundMovePlayerRot, ServerboundMovePlayerStatusOnly,
    ServerboundMoveVehicle,
};

use crate::loaded_client::UnloadedClient;
use crate::player_dimensions::PlayerShape;
use crate::player_request::{
    LevelLoadStarts, PlayerMotionSet, PlayerRequest, apply_player_requests, send_level_packets,
};
use crate::teleport::{
    AcceptOutcome, MAX_XZ, MAX_Y, TeleportSync, landing, position_packet, teleport_to,
};
use mcrs_minecraft_collision_query::{NoEntities, Tables, View};
use mcrs_minecraft_collision_table::BlockWorld;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_core::{Look, RelativeFlags};
use mcrs_minecraft_engine_section::SectionMembershipSet;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_entity_tick::MovePath;
use mcrs_minecraft_entity_tick::block_effects::fluids_on_path;
use mcrs_minecraft_entity_tick::fluid_contact;
use mcrs_minecraft_player_motion_state::Teleport;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_trig::wrap_degrees;

const LONGEST_SWEPT_SQUARED: f64 = 300.0;

pub struct FallDistancePlugin;

impl Plugin for FallDistancePlugin {
    fn build(&self, app: &mut bevy_app::App) {
        if let Err(error) = app.try_register_required_components::<Player, FallDistance>() {
            tracing::error!("a player does not require its fall distance: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, FluidContact>() {
            tracing::error!("a player does not require its fluid contact: {error}");
        }
    }
}

pub struct LastMovePlugin;

impl Plugin for LastMovePlugin {
    fn build(&self, app: &mut bevy_app::App) {
        if let Err(error) = app.try_register_required_components::<Player, LastMove>() {
            tracing::error!("a player does not require its last movement: {error}");
        }
    }
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct LastMove {
    horizontal_sq: f64,
    moved_this_tick: bool,
}

impl LastMove {
    #[must_use]
    pub const fn horizontal_distance_sq(self) -> f64 {
        self.horizontal_sq
    }
}

const LONGEST_PATH: f64 = 10.0;

#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct AcceptedPath {
    ends: Option<[DVec3; 2]>,
}

impl AcceptedPath {
    fn extend(&mut self, from: DVec3, to: DVec3) {
        let start = match self.ends {
            Some([start, end]) if end == from => start,
            _ => from,
        };
        let sweeps = (to - start).length_squared() <= LONGEST_PATH * LONGEST_PATH;
        self.ends = Some([if sweeps { start } else { to }, to]);
    }

    #[must_use]
    pub fn take_start(&mut self, position: DVec3) -> DVec3 {
        match self.ends.take() {
            Some([start, end]) if end == position => start,
            _ => position,
        }
    }
}

pub struct MovementPlugin;

impl Plugin for MovementPlugin {
    fn build(&self, app: &mut bevy_app::App) {
        app.add_observer(handle_move_pos);
        app.add_observer(handle_move_pos_rot);
        app.add_observer(handle_move_rot);
        app.add_observer(handle_move_status_only);
        app.add_observer(handle_move_vehicle);
        app.add_observer(handle_client_tick_end);
        app.add_observer(handle_accept_teleportation);
        app.add_observer(end_revived_fall);
        app.add_message::<PlayerRequest>();
        app.add_message::<LevelLoadStarts>();
        if let Err(error) = app.try_register_required_components::<Player, OnGround>() {
            tracing::error!("a player does not require its on-ground flag: {error}");
        }
        if let Err(error) = app.try_register_required_components::<Player, AcceptedPath>() {
            tracing::error!("a player does not require its accepted path: {error}");
        }
        app.configure_sets(
            FixedPreUpdate,
            PlayerMotionSet::OrderRequests.after(DimInboxDrain::After),
        );
        app.configure_sets(
            FixedUpdate,
            (
                PlayerMotionSet::PacketRequests
                    .in_set(TickSet::ClientInput)
                    .after_ignore_deferred(DamageSet::PacketReport)
                    .before_ignore_deferred(SectionMembershipSet::AfterPlayerMoves),
                PlayerMotionSet::Requests
                    .in_set(TickSet::WorldWrite)
                    .after_ignore_deferred(HealthSet::Requests),
            ),
        );
        app.add_systems(
            FixedPreUpdate,
            sense_player_fluids
                .after(DimInboxDrain::After)
                .before(PlayerMotionSet::OrderRequests),
        );
        app.add_systems(
            FixedPreUpdate,
            (
                apply_player_requests.run_if(messages_pending::<PlayerRequest>),
                send_level_packets.run_if(on_message::<LevelLoadStarts>),
            )
                .chain_ignore_deferred()
                .in_set(PlayerMotionSet::OrderRequests),
        );
        app.add_systems(
            FixedUpdate,
            (
                (
                    apply_player_requests.run_if(messages_pending::<PlayerRequest>),
                    send_level_packets.run_if(on_message::<LevelLoadStarts>),
                )
                    .chain_ignore_deferred()
                    .in_set(PlayerMotionSet::PacketRequests),
                (
                    apply_player_requests.run_if(messages_pending::<PlayerRequest>),
                    send_level_packets.run_if(on_message::<LevelLoadStarts>),
                )
                    .chain_ignore_deferred()
                    .in_set(PlayerMotionSet::Requests),
            ),
        );
        app.add_systems(FixedPostUpdate, teleport.in_set(PlayerMotionSet::Teleport));
    }
}

fn sense_player_fluids(
    dimension: Single<Entity, With<Dimension>>,
    world: WorldView,
    tables: If<Res<Baked<Tables>>>,
    mut players: Populated<(&Transform, PlayerShape, &mut FluidContact), With<Player>>,
) {
    let Some(blocks) = world.get(*dimension) else {
        return;
    };
    let tables = &**tables;
    let world = BlockWorld {
        blocks: &blocks,
        table: &tables.collision,
    };
    let view = View::new(&world, &NoEntities, tables);
    for (transform, shape, mut contact) in &mut players {
        contact.set_if_neq(fluid_contact(
            view,
            transform.translation,
            shape.dimensions(),
        ));
    }
}

fn handle_move_pos(on: On<Received<ServerboundMovePlayerPos>>, mut players: MovingPlayers) {
    if let Some(p) = on.packet() {
        players.accept(
            on.entity,
            PlayerMove {
                position: Some(p.position.into()),
                on_ground: OnGround(p.flags.on_ground()),
                ..PlayerMove::default()
            },
        );
    }
}

fn handle_move_pos_rot(on: On<Received<ServerboundMovePlayerPosRot>>, mut players: MovingPlayers) {
    if let Some(p) = on.packet() {
        players.accept(
            on.entity,
            PlayerMove {
                position: Some(p.position.into()),
                look: Some(packet_rotation(p.look)),
                on_ground: OnGround(p.flags.on_ground()),
            },
        );
    }
}

fn handle_move_rot(on: On<Received<ServerboundMovePlayerRot>>, mut players: MovingPlayers) {
    if let Some(p) = on.packet() {
        players.accept(
            on.entity,
            PlayerMove {
                look: Some(packet_rotation(p.look)),
                on_ground: OnGround(p.flags.on_ground()),
                ..PlayerMove::default()
            },
        );
    }
}

fn handle_move_status_only(
    on: On<Received<ServerboundMovePlayerStatusOnly>>,
    mut players: MovingPlayers,
) {
    if let Some(p) = on.packet() {
        players.accept(
            on.entity,
            PlayerMove {
                on_ground: OnGround(p.flags.on_ground()),
                ..PlayerMove::default()
            },
        );
    }
}

fn handle_move_vehicle(on: On<Received<ServerboundMoveVehicle>>, mut players: MovingPlayers) {
    if on.packet().is_some() {
        players.answer_pending_teleport(on.entity, None);
    }
}

fn handle_client_tick_end(
    on: On<Received<ServerboundClientTickEnd>>,
    mut players: Query<&mut LastMove, Without<UnloadedClient>>,
) {
    if on.packet().is_some()
        && let Ok(mut last_move) = players.get_mut(on.entity)
    {
        let next = if last_move.moved_this_tick {
            LastMove {
                horizontal_sq: last_move.horizontal_sq,
                moved_this_tick: false,
            }
        } else {
            LastMove::default()
        };
        last_move.set_if_neq(next);
    }
}

fn end_revived_fall(reset: On<LifeReset>, mut players: Query<&mut FallDistance>) {
    if let Ok(mut fall_distance) = players.get_mut(reset.player) {
        fall_distance.set_if_neq(FallDistance::default());
    }
}

#[derive(Clone, Copy, Default)]
struct PlayerMove {
    position: Option<DVec3>,
    look: Option<Rotation>,
    on_ground: OnGround,
}

type MovingPlayer = (
    &'static Owner,
    &'static mut TeleportSync,
    &'static mut Transform,
    &'static mut OnGround,
    Option<&'static mut LastMove>,
    Option<&'static mut AcceptedPath>,
    Option<&'static mut FallDistance>,
    Option<&'static PlayerFlying>,
    Option<&'static mut FluidContact>,
    Option<&'static InDimension>,
    Option<PlayerShape>,
);

#[derive(SystemParam)]
struct MovingPlayers<'w, 's> {
    players: Query<'w, 's, MovingPlayer, Without<UnloadedClient>>,
    time: Res<'w, GameTime>,
    world: WorldView<'w, 's>,
    tables: Option<Res<'w, Baked<Tables>>>,
    packets: MessageWriter<'w, OutboundPlayerPacket>,
}

impl MovingPlayers<'_, '_> {
    fn answer_pending_teleport(&mut self, player: Entity, look: Option<Rotation>) -> bool {
        let Ok((owner, mut state, mut transform, ..)) = self.players.get_mut(player) else {
            return false;
        };
        if state.pending().is_none() {
            return false;
        }
        let time = *self.time;
        if let Some(look) = look {
            let in_sync = state.diverged_from(*transform).is_none();
            transform.set_if_neq(transform.with_rotation(look));
            if in_sync {
                state.client_moved_to(*transform);
            }
        }
        if let Some(destination) = state.resend_due(time) {
            let destination = destination.with_rotation(transform.rotation);
            let id = state.sent(destination, time);
            self.packets
                .write(resend(owner, id, destination, transform.rotation));
        }
        true
    }

    fn accept(&mut self, player: Entity, movement: PlayerMove) {
        if self.answer_pending_teleport(player, movement.look) {
            return;
        }
        let Ok((
            _,
            mut state,
            mut transform,
            mut on_ground,
            last_move,
            accepted_path,
            fall_distance,
            flying,
            mut fluid,
            dimension,
            shape,
        )) = self.players.get_mut(player)
        else {
            return;
        };
        let next = movement.position.map_or(transform.translation, reachable);
        let path = MovePath {
            start: transform.translation,
            end: next,
        };
        let delta = path.end - path.start;
        if let Some(mut accepted_path) = accepted_path
            && movement.position.is_some()
        {
            accepted_path.extend(path.start, path.end);
        }
        if let Some(contact) = fluid.as_mut()
            && let Some(dimension) = dimension
            && let Some(shape) = shape
            && let Some(tables) = self.tables.as_deref()
            && let Some(blocks) = self.world.get(dimension.0)
            && delta != DVec3::ZERO
            && delta.length_squared() <= LONGEST_SWEPT_SQUARED
        {
            let world = BlockWorld {
                blocks: &blocks,
                table: &tables.collision,
            };
            let view = View::new(&world, &NoEntities, tables);
            let swept = fluids_on_path(view, path, shape.dimensions());
            let known = **contact;
            contact.set_if_neq(FluidContact {
                path_water: known.path_water || swept.path_water,
                path_lava: known.path_lava || swept.path_lava,
                ..known
            });
        }
        transform.set_if_neq(transform.with_translation(next));
        if let Some(mut last_move) = last_move {
            last_move.set_if_neq(LastMove {
                horizontal_sq: delta.x * delta.x + delta.z * delta.z,
                moved_this_tick: true,
            });
        }
        if let Some(look) = movement.look {
            transform.set_if_neq(transform.with_rotation(look));
        }
        on_ground.set_if_neq(movement.on_ground);
        if let Some(mut fall_distance) = fall_distance {
            let stops_fall = on_ground.0 || delta.y > 0.0 || flying.is_some_and(|flying| flying.0);
            let next = if stops_fall {
                0.0
            } else {
                (fall_distance.0 - delta.y)
                    * fluid.as_deref().map_or(1.0, FluidContact::fall_multiplier)
            };
            fall_distance.set_if_neq(FallDistance(next));
        }
        state.client_moved_to(*transform);
    }
}

fn packet_rotation(look: Look) -> Rotation {
    Rotation::new(wrap_degrees(look.yaw), wrap_degrees(look.pitch))
}

fn reachable(position: DVec3) -> DVec3 {
    const MAX_POS: DVec3 = DVec3::new(MAX_XZ, MAX_Y, MAX_XZ);
    position.clamp(-MAX_POS, MAX_POS)
}

fn resend(
    owner: &Owner,
    teleport_id: i32,
    destination: Transform,
    rotation: Rotation,
) -> OutboundPlayerPacket {
    let teleport = Teleport {
        position: destination.translation,
        velocity: DVec3::ZERO,
        look: rotation.into(),
        relative: RelativeFlags::empty(),
    };
    position(owner, teleport_id, &teleport)
}

fn correction(owner: &Owner, teleport_id: i32, destination: Transform) -> OutboundPlayerPacket {
    position(owner, teleport_id, &teleport_to(destination, destination))
}

fn position(owner: &Owner, teleport_id: i32, teleport: &Teleport) -> OutboundPlayerPacket {
    to(
        owner.0,
        PacketPayload::PlayerPosition(position_packet(teleport_id, teleport)),
    )
}

fn teleport(
    mut clients: Populated<
        (&Owner, &mut TeleportSync, &Transform),
        (Changed<Transform>, With<Owner>),
    >,
    time: Res<GameTime>,
    mut packet_writer: MessageWriter<OutboundPlayerPacket>,
) {
    for (owner, mut state, transform) in &mut clients {
        let Some(known) = state.diverged_from(*transform) else {
            continue;
        };
        let teleport = teleport_to(known, *transform);
        let destination = landing(known, &teleport);
        let teleport_id = state.sent(destination, *time);
        packet_writer.write(to(
            owner.0,
            PacketPayload::PlayerPosition(position_packet(teleport_id, &teleport)),
        ));
    }
}

fn invalid_movement(owner: &Owner) -> OutboundPlayerPacket {
    disconnect(
        owner.0,
        DisconnectCause::IllegalMove,
        Text::translate("multiplayer.disconnect.invalid_player_movement", Vec::new()),
    )
}

fn handle_accept_teleportation(
    event: On<Received<ServerboundAcceptTeleportation>>,
    mut players: Query<(
        &Owner,
        &mut TeleportSync,
        Mut<Transform>,
        Option<&mut LastMove>,
    )>,
    time: Res<GameTime>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let Some(accept) = event.packet() else {
        return;
    };
    let Ok((owner, mut state, mut transform, last_move)) = players.get_mut(event.entity) else {
        return;
    };
    let position: DVec3 = accept.position.into();
    let newest_pending = state
        .pending()
        .is_some_and(|pending| pending.id == accept.teleport_id.0);
    if newest_pending && (position.is_nan() || !accept.look.is_finite()) {
        packets.write(invalid_movement(owner));
        return;
    }
    let look = packet_rotation(accept.look);
    match state.accept(accept.teleport_id.0, position, look) {
        AcceptOutcome::Mismatch { destination } => {
            let id = state.sent(destination, *time);
            packets.write(correction(owner, id, destination));
        }
        AcceptOutcome::Invalid => {
            packets.write(invalid_movement(owner));
        }
        AcceptOutcome::Confirmed => {
            transform.set_if_neq(transform.with_rotation(look));
            if let Some(mut last_move) = last_move {
                last_move.set_if_neq(LastMove::default());
            }
        }
        AcceptOutcome::Ignored => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use bevy_ecs::message::MessageRegistry;
    use bevy_ecs::message::Messages;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use mcrs_minecraft_core::Look;
    use mcrs_minecraft_engine_bus::PacketTarget;
    use mcrs_minecraft_engine_session::PlayerSession;
    use mcrs_minecraft_protocol_serverbound::Position;

    #[test]
    fn server_move_sends_one_position_with_the_next_teleport_id() {
        let mut world = World::new();
        MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
        world.init_resource::<GameTime>();
        let moved_session = PlayerSession(1);
        let moved = world
            .spawn((
                Owner(moved_session),
                Transform::default().with_translation(DVec3::new(1.0, 0.0, 0.0)),
                TeleportSync::default(),
            ))
            .id();
        let synced = world
            .spawn((
                Owner(PlayerSession(2)),
                Transform::default(),
                TeleportSync::default(),
            ))
            .id();

        world.run_system_once(teleport).unwrap();

        let sent: Vec<_> = world
            .resource_mut::<Messages<OutboundPlayerPacket>>()
            .drain()
            .collect();
        assert_eq!(sent.len(), 1, "only the moved player is told");
        assert!(
            matches!(sent[0].target, PacketTarget::SinglePlayer(session) if session == moved_session)
        );
        let PacketPayload::PlayerPosition(position) = &sent[0].data else {
            panic!("a move is sent as a player position");
        };
        assert_eq!(position.teleport_id.0, 1, "TP-CONFIRM-ID-001");
        assert_eq!(position.position, DVec3::new(1.0, 0.0, 0.0));

        let pending = |entity| {
            world
                .get::<TeleportSync>(entity)
                .unwrap()
                .pending()
                .map(|p| p.id)
        };
        assert_eq!((pending(moved), pending(synced)), (Some(1), None));
    }

    fn accept(world: &mut World, player: Entity, movement: PlayerMove) {
        world
            .run_system_once(move |mut players: MovingPlayers| players.accept(player, movement))
            .unwrap();
    }

    fn movement_world() -> World {
        let mut world = World::new();
        MessageRegistry::register_message::<OutboundPlayerPacket>(&mut world);
        world.init_resource::<GameTime>();
        world
    }

    fn sent_ids(world: &mut World) -> Vec<i32> {
        world
            .resource_mut::<Messages<OutboundPlayerPacket>>()
            .drain()
            .filter_map(|packet| match packet.data {
                PacketPayload::PlayerPosition(position) => Some(position.teleport_id.0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_move_while_a_teleport_is_pending_turns_the_player_without_a_new_teleport() {
        for (now, sent) in [(GameTime(0), vec![]), (GameTime(21), vec![2])] {
            let mut world = movement_world();
            world.insert_resource(now);
            let destination = Transform::default().with_translation(DVec3::new(3.0, 64.0, 0.0));
            let mut state = TeleportSync::default();
            state.sent(destination, GameTime(0));
            let player = world
                .spawn((
                    Owner(PlayerSession(1)),
                    destination,
                    state,
                    OnGround::default(),
                    FallDistance::default(),
                ))
                .id();
            let look = Rotation::new(90.0, -30.0);
            accept(
                &mut world,
                player,
                PlayerMove {
                    position: Some(DVec3::new(9.0, 64.0, 0.0)),
                    look: Some(look),
                    ..PlayerMove::default()
                },
            );
            world.run_system_once(teleport).unwrap();

            assert_eq!(
                *world.get::<Transform>(player).unwrap(),
                destination.with_rotation(look),
                "TP-CONFIRM-MOV-001 at {now:?}"
            );
            assert_eq!(sent_ids(&mut world), sent, "TP-CONFIRM-RES-002 at {now:?}");
        }
    }

    #[test]
    fn a_client_move_applies_only_once_the_teleport_is_confirmed() {
        let mut world = movement_world();
        let mut unconfirmed = TeleportSync::default();
        unconfirmed.sent(Transform::default(), GameTime(0));
        let awaiting = world
            .spawn((
                Owner(PlayerSession(1)),
                Transform::default(),
                unconfirmed,
                OnGround::default(),
                FallDistance::default(),
            ))
            .id();
        let confirmed = world
            .spawn((
                Owner(PlayerSession(2)),
                Transform::default(),
                TeleportSync::default(),
                OnGround::default(),
                FallDistance::default(),
            ))
            .id();
        let to = DVec3::new(5.0, 64.0, 5.0);
        for entity in [awaiting, confirmed] {
            accept(
                &mut world,
                entity,
                PlayerMove {
                    position: Some(to),
                    ..PlayerMove::default()
                },
            );
        }

        let at = |entity| world.get::<Transform>(entity).unwrap().translation;
        assert_eq!((at(awaiting), at(confirmed)), (DVec3::ZERO, to));
        assert_eq!(
            sent_ids(&mut world),
            [] as [i32; 0],
            "the teleport is fresh"
        );
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum AcceptResult {
        Confirmed,
        ConfirmedThenCorrected,
        Corrected,
        Disconnected,
        Unexpected,
    }

    struct AcceptCase {
        rule: &'static str,
        server_rotation: Rotation,
        moved_to: Option<DVec3>,
        position: DVec3,
        look: Look,
        result: AcceptResult,
    }

    fn run_accept(case: &AcceptCase, at: DVec3) -> AcceptResult {
        use mcrs_minecraft_protocol::Encode;

        let destination = Transform::default()
            .with_translation(at)
            .with_rotation(case.server_rotation);
        let mut world = movement_world();
        world.add_observer(handle_accept_teleportation);
        let mut state = TeleportSync::default();
        let id = state.sent(destination, GameTime(0));
        let start = case
            .moved_to
            .map_or(destination, |to| destination.with_translation(to));
        let player = world.spawn((Owner(PlayerSession(1)), start, state)).id();
        let mut body = Vec::new();
        ServerboundAcceptTeleportation {
            teleport_id: id.into(),
            position: case.position.into(),
            look: case.look,
        }
        .encode(&mut body)
        .unwrap();
        world.trigger(Received::<ServerboundAcceptTeleportation>::new(
            player,
            body.into(),
        ));

        let sent: Vec<_> = world
            .resource_mut::<Messages<OutboundPlayerPacket>>()
            .drain()
            .collect();
        let transform = *world.get::<Transform>(player).unwrap();
        let state = world.get::<TeleportSync>(player).unwrap();
        let look = packet_rotation(case.look);
        if sent.is_empty() {
            let confirmed = transform == start.with_rotation(look)
                && state.pending().is_none()
                && state
                    .diverged_from(destination.with_rotation(look))
                    .is_none();
            if !confirmed {
                return AcceptResult::Unexpected;
            }
            world.run_system_once(teleport).unwrap();
            return match sent_ids(&mut world).len() {
                0 => AcceptResult::Confirmed,
                1 => AcceptResult::ConfirmedThenCorrected,
                _ => AcceptResult::Unexpected,
            };
        }
        if transform != start || state.pending().is_none() {
            return AcceptResult::Unexpected;
        }
        match sent.as_slice() {
            [packet] => match packet.data {
                PacketPayload::PlayerPosition(_) => AcceptResult::Corrected,
                PacketPayload::Disconnect { .. } => AcceptResult::Disconnected,
                _ => AcceptResult::Unexpected,
            },
            _ => AcceptResult::Unexpected,
        }
    }

    #[test]
    fn an_accept_is_confirmed_corrected_or_disconnected() {
        let at = DVec3::new(3.0, 64.0, 0.0);
        let look = |yaw, pitch| Look { yaw, pitch };
        let table = [
            AcceptCase {
                rule: "TP-CONFIRM-ACC-009",
                server_rotation: Rotation::new(10.0, 5.0),
                moved_to: None,
                position: at,
                look: look(90.0, -20.0),
                result: AcceptResult::Confirmed,
            },
            AcceptCase {
                rule: "TP-CONFIRM-ACC-009",
                server_rotation: Rotation::new(0.0, 0.0),
                moved_to: None,
                position: at,
                look: look(720.0, 45.0),
                result: AcceptResult::Confirmed,
            },
            AcceptCase {
                rule: "TP-CONFIRM-ACC-009, MVC-LAT-008",
                server_rotation: Rotation::new(0.0, 0.0),
                moved_to: Some(DVec3::new(7.0, 64.0, 0.0)),
                position: at,
                look: look(90.0, 10.0),
                result: AcceptResult::ConfirmedThenCorrected,
            },
            AcceptCase {
                rule: "MVC-LAT-008",
                server_rotation: Rotation::new(0.0, 0.0),
                moved_to: None,
                position: DVec3::new(8.0, 64.0, 0.0),
                look: look(90.0, 10.0),
                result: AcceptResult::Corrected,
            },
            AcceptCase {
                rule: "TP-CONFIRM-ACC-011",
                server_rotation: Rotation::new(0.0, 0.0),
                moved_to: None,
                position: DVec3::new(f64::INFINITY, 64.0, 0.0),
                look: look(0.0, 0.0),
                result: AcceptResult::Corrected,
            },
            AcceptCase {
                rule: "TP-CONFIRM-ACC-011",
                server_rotation: Rotation::new(0.0, 0.0),
                moved_to: None,
                position: at,
                look: look(f32::NAN, 0.0),
                result: AcceptResult::Disconnected,
            },
            AcceptCase {
                rule: "TP-CONFIRM-ACC-011",
                server_rotation: Rotation::new(0.0, 0.0),
                moved_to: None,
                position: at,
                look: look(0.0, f32::INFINITY),
                result: AcceptResult::Disconnected,
            },
            AcceptCase {
                rule: "TP-CONFIRM-ACC-011",
                server_rotation: Rotation::new(0.0, 0.0),
                moved_to: None,
                position: DVec3::new(f64::NAN, 64.0, 0.0),
                look: look(0.0, 0.0),
                result: AcceptResult::Disconnected,
            },
        ];
        for case in table {
            assert_eq!(run_accept(&case, at), case.result, "{}", case.rule);
        }
    }

    #[test]
    fn a_packet_wraps_both_angles_before_the_player_holds_them() {
        use mcrs_minecraft_protocol::Encode;
        use mcrs_minecraft_protocol::table::Row;
        use mcrs_minecraft_protocol_serverbound::MoveFlags;

        fn received<P: Encode + Row>(world: &mut World, player: Entity, packet: &P)
        where
            for<'a> <Received<P> as bevy_ecs::event::Event>::Trigger<'a>: Default,
        {
            let mut body = Vec::new();
            packet.encode(&mut body).unwrap();
            world.trigger(Received::<P>::new(player, body.into()));
        }

        let cases = [
            ("MVC-VAN-002", [0.0, 120.0], [0.0, 90.0]),
            ("MVC-VAN-002", [0.0, 200.0], [0.0, -90.0]),
            ("MVC-VAN-002", [0.0, 300.0], [0.0, -60.0]),
            ("MVC-VAN-002", [180.0, 0.0], [-180.0, 0.0]),
            ("PHY-ROT-005", [400.0, 0.0], [40.0, 0.0]),
            ("PHY-ROT-005", [-540.0, 0.0], [-180.0, 0.0]),
            ("PHY-ROT-005", [-400.0, -90.0], [-40.0, -90.0]),
        ];
        for (rule, [yaw, pitch], expected) in cases {
            let look = Look { yaw, pitch };
            let at = DVec3::new(3.0, 64.0, 0.0);
            let flags = MoveFlags::new();
            let mut world = movement_world();
            world.add_observer(handle_move_rot);
            world.add_observer(handle_move_pos_rot);
            world.add_observer(handle_accept_teleportation);
            let start = Transform::default().with_translation(at);
            let mut held = [Entity::PLACEHOLDER; 3];
            let mut teleport_id = 0;
            for (index, player) in held.iter_mut().enumerate() {
                let mut state = TeleportSync::default();
                if index == 2 {
                    teleport_id = state.sent(start, GameTime(0));
                }
                *player = world
                    .spawn((
                        Owner(PlayerSession(1)),
                        start,
                        state,
                        OnGround::default(),
                        FallDistance::default(),
                    ))
                    .id();
            }
            let [rot, pos_rot, accept] = held;
            received(&mut world, rot, &ServerboundMovePlayerRot { look, flags });
            received(
                &mut world,
                pos_rot,
                &ServerboundMovePlayerPosRot {
                    position: at.into(),
                    look,
                    flags,
                },
            );
            received(
                &mut world,
                accept,
                &ServerboundAcceptTeleportation {
                    teleport_id: teleport_id.into(),
                    position: at.into(),
                    look,
                },
            );

            let rotations = held.map(|player| {
                let rotation = world.get::<Transform>(player).unwrap().rotation;
                [rotation.yaw(), rotation.pitch()]
            });
            assert_eq!(rotations, [expected; 3], "{rule}: {look:?}");
        }
    }

    #[test]
    fn a_vehicle_move_after_21_ticks_resends_the_pending_teleport() {
        use mcrs_minecraft_protocol::Encode;

        let mut world = movement_world();
        world.add_observer(handle_move_vehicle);
        let destination = Transform::default().with_translation(DVec3::new(3.0, 64.0, 0.0));
        let mut state = TeleportSync::default();
        state.sent(destination, GameTime(0));
        let player = world
            .spawn((
                Owner(PlayerSession(1)),
                destination,
                state,
                OnGround::default(),
                FallDistance::default(),
            ))
            .id();
        let mut body = Vec::new();
        ServerboundMoveVehicle {
            position: DVec3::new(9.0, 64.0, 0.0).into(),
            look: Look::default(),
            on_ground: false,
        }
        .encode(&mut body)
        .unwrap();
        let resent_at = |world: &mut World, tick| {
            world.insert_resource(GameTime(tick));
            world.trigger(Received::<ServerboundMoveVehicle>::new(
                player,
                body.clone().into(),
            ));
            sent_ids(world)
        };

        assert_eq!(
            resent_at(&mut world, 20),
            [] as [i32; 0],
            "TP-CONFIRM-RES-006"
        );
        assert_eq!(
            resent_at(&mut world, 21),
            [2],
            "TP-CONFIRM-RES-006, TP-CONFIRM-ID-002"
        );
        let state = world.get::<TeleportSync>(player).unwrap();
        assert_eq!(
            state.pending().map(|pending| pending.destination),
            Some(destination),
            "TP-CONFIRM-RES-004"
        );
        assert_eq!(world.get::<Transform>(player), Some(&destination));
    }

    #[test]
    fn the_on_ground_flag_follows_each_move_packet_of_the_player_and_no_vehicle_move() {
        use mcrs_minecraft_protocol::Encode;
        use mcrs_minecraft_protocol::table::Row;
        use mcrs_minecraft_protocol_serverbound::MoveFlags;

        fn flag_after<P: Row + Encode>(world: &mut World, player: Entity, packet: &P) -> bool {
            let mut body = Vec::new();
            packet.encode(&mut body).unwrap();
            world.trigger(Received::<P>::new(player, body.into()));
            world.get::<OnGround>(player).unwrap().0
        }
        let flags = |on_ground| MoveFlags::new().with_on_ground(on_ground);
        let vehicle = |on_ground| ServerboundMoveVehicle {
            position: Position::default(),
            look: Look::default(),
            on_ground,
        };

        let mut world = movement_world();
        world.add_observer(handle_move_pos);
        world.add_observer(handle_move_pos_rot);
        world.add_observer(handle_move_rot);
        world.add_observer(handle_move_status_only);
        world.add_observer(handle_move_vehicle);
        let player = world
            .spawn((
                Owner(PlayerSession(1)),
                Transform::default(),
                TeleportSync::default(),
                OnGround::default(),
                FallDistance::default(),
            ))
            .id();

        let reported = [
            flag_after(
                &mut world,
                player,
                &ServerboundMovePlayerStatusOnly { flags: flags(true) },
            ),
            flag_after(&mut world, player, &vehicle(false)),
            flag_after(
                &mut world,
                player,
                &ServerboundMovePlayerPos {
                    position: Position::default(),
                    flags: flags(false),
                },
            ),
            flag_after(
                &mut world,
                player,
                &ServerboundMovePlayerPosRot {
                    position: Position::default(),
                    look: Look::default(),
                    flags: flags(true),
                },
            ),
            flag_after(
                &mut world,
                player,
                &ServerboundMovePlayerRot {
                    look: Look::default(),
                    flags: flags(false),
                },
            ),
            flag_after(&mut world, player, &vehicle(true)),
        ];

        assert_eq!(
            reported,
            [true, true, false, true, false, false],
            "BRK-PRG-002"
        );
    }

    #[test]
    fn last_move_and_fall_distance_track_accepted_moves_and_tick_end() {
        use mcrs_minecraft_protocol::Encode;
        use mcrs_minecraft_protocol_serverbound::MoveFlags;

        let mut world = movement_world();
        world.add_observer(handle_move_pos);
        world.add_observer(handle_client_tick_end);
        let player = world
            .spawn((
                Owner(PlayerSession(1)),
                Transform::default().with_translation(DVec3::new(0.0, 10.0, 0.0)),
                TeleportSync::default(),
                OnGround(false),
                LastMove::default(),
                FallDistance::default(),
            ))
            .id();

        let send_pos = |world: &mut World, pos: DVec3, on_ground: bool| {
            let mut body = Vec::new();
            ServerboundMovePlayerPos {
                position: pos.into(),
                flags: MoveFlags::new().with_on_ground(on_ground),
            }
            .encode(&mut body)
            .unwrap();
            world.trigger(Received::<ServerboundMovePlayerPos>::new(
                player,
                body.into(),
            ));
        };
        let send_tick_end = |world: &mut World| {
            world.trigger(Received::<ServerboundClientTickEnd>::new(
                player,
                Vec::new().into(),
            ));
        };

        send_pos(&mut world, DVec3::new(0.3, 8.5, 0.4), false);
        assert!(
            (world
                .get::<LastMove>(player)
                .unwrap()
                .horizontal_distance_sq()
                - 0.25)
                .abs()
                < 1.0e-9
        );
        assert!((world.get::<FallDistance>(player).unwrap().0 - 1.5).abs() < 1.0e-9);

        send_tick_end(&mut world);
        assert!(
            (world
                .get::<LastMove>(player)
                .unwrap()
                .horizontal_distance_sq()
                - 0.25)
                .abs()
                < 1.0e-9,
            "tick end keeps movement from a tick that had a move packet"
        );
        send_tick_end(&mut world);
        assert_eq!(
            world
                .get::<LastMove>(player)
                .unwrap()
                .horizontal_distance_sq(),
            0.0,
            "tick end clears movement when no move packet arrived"
        );

        let fall_distance = |world: &World| world.get::<FallDistance>(player).unwrap().0;
        send_pos(&mut world, DVec3::new(0.3, 8.0, 0.4), true);
        assert_eq!(fall_distance(&world), 0.0, "PHY-FALL-001: the ground");

        send_pos(&mut world, DVec3::new(0.3, 6.0, 0.4), false);
        assert_eq!(fall_distance(&world), 2.0, "PHY-FALL-001: a fall");
        send_pos(&mut world, DVec3::new(0.3, 6.5, 0.4), false);
        assert_eq!(fall_distance(&world), 0.0, "PHY-FALL-003: a move up");

        send_pos(&mut world, DVec3::new(0.3, 5.0, 0.4), false);
        world.entity_mut(player).insert(PlayerFlying(true));
        send_pos(&mut world, DVec3::new(0.3, 4.0, 0.4), false);
        assert_eq!(fall_distance(&world), 0.0, "PHY-FALL-002: the flight state");
    }
}
