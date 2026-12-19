use alloc::vec::Vec;
use bevy_app::{FixedPostUpdate, FixedPreUpdate, FixedUpdate, Plugin};
use bevy_ecs::prelude::{
    Changed, Component, DetectChangesMut, Entity, Message, MessageReader, MessageWriter, Mut, On,
    Populated, Query, Res, With, Without, on_message,
};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_math::DVec3;
use mcrs_minecraft_engine_bus::{GameTime, OutboundPlayerPacket, PacketPayload, to};
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_engine_entity::{Player, Rotation, Transform};
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_shared::DimInboxDrain;
use mcrs_minecraft_engine_tick::{CommandSettle, SettleSet, TickSet, messages_pending};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundMovePlayerPos, ServerboundMovePlayerPosRot,
    ServerboundMovePlayerRot, ServerboundMovePlayerStatusOnly, ServerboundMoveVehicle,
};
use serde::{Deserialize, Serialize};

use crate::loaded_client::{LoadedClientTickSet, UnloadedClient};
use crate::player_request::{PlayerMotionSet, PlayerRequest, apply_player_requests};
use crate::teleport::{
    AcceptOutcome, MAX_XZ, MAX_Y, TeleportSync, landing, position_packet, teleport_to,
};
use mcrs_minecraft_engine_session::Owner;
use mcrs_minecraft_player_motion_state::{Relative, Teleport};
use mcrs_minecraft_text::Text;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ClientOnGround(pub bool);

pub struct MovementPlugin;

impl Plugin for MovementPlugin {
    fn build(&self, app: &mut bevy_app::App) {
        app.add_observer(handle_move_pos);
        app.add_observer(handle_move_pos_rot);
        app.add_observer(handle_move_rot);
        app.add_observer(handle_move_status_only);
        app.add_observer(handle_move_vehicle);
        app.add_observer(handle_accept_teleportation);
        app.add_message::<PlayerMovement>();
        app.add_message::<PlayerRequest>();
        if let Err(error) = app.try_register_required_components::<Player, ClientOnGround>() {
            tracing::error!("a player does not require its on-ground flag: {error}");
        }
        app.configure_sets(
            FixedPreUpdate,
            PlayerMotionSet::OrderRequests.after(DimInboxDrain::After),
        );
        app.configure_sets(
            FixedUpdate,
            (
                PlayerMotionSet::Movement
                    .in_set(TickSet::ClientInput)
                    .before(LoadedClientTickSet),
                PlayerMotionSet::PacketRequests
                    .after(DamageSet::PacketReport)
                    .before(DamageSet::Count),
                PlayerMotionSet::Requests
                    .in_set(TickSet::WorldWrite)
                    .after(DamageSet::Requests),
            ),
        );
        app.add_systems(
            FixedPreUpdate,
            apply_player_requests
                .run_if(messages_pending::<PlayerRequest>)
                .in_set(PlayerMotionSet::OrderRequests),
        );
        app.add_systems(
            FixedUpdate,
            (
                process_movement
                    .run_if(on_message::<PlayerMovement>)
                    .in_set(PlayerMotionSet::Movement),
                apply_player_requests
                    .run_if(messages_pending::<PlayerRequest>)
                    .in_set(PlayerMotionSet::PacketRequests),
                apply_player_requests
                    .run_if(messages_pending::<PlayerRequest>)
                    .in_set(PlayerMotionSet::Requests),
            ),
        );
        app.add_systems(
            CommandSettle,
            apply_player_requests
                .run_if(messages_pending::<PlayerRequest>)
                .in_set(SettleSet::Player),
        );
        app.add_systems(FixedPostUpdate, teleport.in_set(PlayerMotionSet::Teleport));
    }
}

fn handle_move_pos(
    on: On<Received<ServerboundMovePlayerPos>>,
    mut writer: MessageWriter<PlayerMovement>,
) {
    if let Some(p) = on.packet() {
        write_movement(
            &mut writer,
            on.entity,
            Some(p.position.into()),
            None,
            Some(p.flags.on_ground()),
        );
    }
}

fn handle_move_pos_rot(
    on: On<Received<ServerboundMovePlayerPosRot>>,
    mut writer: MessageWriter<PlayerMovement>,
) {
    if let Some(p) = on.packet() {
        write_movement(
            &mut writer,
            on.entity,
            Some(p.position.into()),
            Some(Rotation::new(p.look.yaw, p.look.pitch)),
            Some(p.flags.on_ground()),
        );
    }
}

fn handle_move_rot(
    on: On<Received<ServerboundMovePlayerRot>>,
    mut writer: MessageWriter<PlayerMovement>,
) {
    if let Some(p) = on.packet() {
        write_movement(
            &mut writer,
            on.entity,
            None,
            Some(Rotation::new(p.look.yaw, p.look.pitch)),
            Some(p.flags.on_ground()),
        );
    }
}

fn handle_move_status_only(
    on: On<Received<ServerboundMovePlayerStatusOnly>>,
    mut writer: MessageWriter<PlayerMovement>,
) {
    if let Some(p) = on.packet() {
        write_movement(
            &mut writer,
            on.entity,
            None,
            None,
            Some(p.flags.on_ground()),
        );
    }
}

fn handle_move_vehicle(
    on: On<Received<ServerboundMoveVehicle>>,
    mut writer: MessageWriter<PlayerMovement>,
) {
    if on.packet().is_some() {
        write_movement(&mut writer, on.entity, None, None, None);
    }
}

fn write_movement(
    writer: &mut MessageWriter<PlayerMovement>,
    entity: Entity,
    position: Option<DVec3>,
    look: Option<Rotation>,
    on_ground: Option<bool>,
) {
    writer.write(PlayerMovement {
        entity,
        position,
        look,
        on_ground: on_ground.map(ClientOnGround),
    });
}

#[derive(Message)]
pub struct PlayerMovement {
    entity: Entity,
    position: Option<DVec3>,
    look: Option<Rotation>,
    on_ground: Option<ClientOnGround>,
}

fn process_movement(
    mut reader: MessageReader<PlayerMovement>,
    mut query: Query<
        (
            &Owner,
            Mut<TeleportSync>,
            Mut<Transform>,
            Mut<ClientOnGround>,
        ),
        Without<UnloadedClient>,
    >,
    time: Res<GameTime>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    for movement in reader.read() {
        let Ok((owner, mut state, mut transform, mut on_ground)) = query.get_mut(movement.entity)
        else {
            continue;
        };
        if state.pending().is_some() {
            if let Some(look) = movement.look {
                let in_sync = state.diverged_from(*transform).is_none();
                transform.set_if_neq(transform.with_rotation(look));
                if in_sync {
                    state.client_moved_to(*transform);
                }
            }
            if let Some(destination) = state.resend_due(*time) {
                let destination = destination.with_rotation(transform.rotation);
                let id = state.sent(destination, *time);
                packets.write(resend(owner, id, destination, transform.rotation));
            }
            continue;
        }
        if let Some(position) = movement.position {
            transform.set_if_neq(transform.with_translation(reachable(position)));
        }
        if let Some(look) = movement.look {
            transform.set_if_neq(transform.with_rotation(look));
        }
        if let Some(reported) = movement.on_ground {
            on_ground.set_if_neq(reported);
        }
        state.client_moved_to(*transform);
    }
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
        yaw: rotation.yaw(),
        pitch: rotation.pitch(),
        relative: Relative::empty(),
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
    to(
        owner.0,
        PacketPayload::Disconnect(Text::translate(
            "multiplayer.disconnect.invalid_player_movement",
            Vec::new(),
        )),
    )
}

fn handle_accept_teleportation(
    event: On<Received<ServerboundAcceptTeleportation>>,
    mut players: Query<(&Owner, &mut TeleportSync, Mut<Transform>)>,
    time: Res<GameTime>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
) {
    let Some(accept) = event.packet() else {
        return;
    };
    let Ok((owner, mut state, mut transform)) = players.get_mut(event.entity) else {
        return;
    };
    let position: DVec3 = accept.position.into();
    let newest_pending = state
        .pending()
        .is_some_and(|pending| pending.id == accept.teleport_id.0);
    if newest_pending
        && (position.is_nan() || !accept.look.yaw.is_finite() || !accept.look.pitch.is_finite())
    {
        packets.write(invalid_movement(owner));
        return;
    }
    let look = Rotation::new(accept.look.yaw, accept.look.pitch);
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

    fn movement(entity: Entity, position: DVec3) -> PlayerMovement {
        PlayerMovement {
            entity,
            position: Some(position),
            look: None,
            on_ground: None,
        }
    }

    fn movement_world() -> World {
        let mut world = World::new();
        MessageRegistry::register_message::<PlayerMovement>(&mut world);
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
                    ClientOnGround::default(),
                ))
                .id();
            let look = Rotation::new(90.0, -30.0);
            world.write_message(PlayerMovement {
                entity: player,
                position: Some(DVec3::new(9.0, 64.0, 0.0)),
                look: Some(look),
                on_ground: None,
            });

            world.run_system_once(process_movement).unwrap();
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
                ClientOnGround::default(),
            ))
            .id();
        let confirmed = world
            .spawn((
                Owner(PlayerSession(2)),
                Transform::default(),
                TeleportSync::default(),
                ClientOnGround::default(),
            ))
            .id();
        let to = DVec3::new(5.0, 64.0, 5.0);
        for entity in [awaiting, confirmed] {
            world.write_message(movement(entity, to));
        }

        world.run_system_once(process_movement).unwrap();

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
        let look = Rotation::new(case.look.yaw, case.look.pitch);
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
                PacketPayload::Disconnect(_) => AcceptResult::Disconnected,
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
                ClientOnGround::default(),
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
            world.run_system_once(process_movement).unwrap();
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
            world.run_system_once(process_movement).unwrap();
            world.get::<ClientOnGround>(player).unwrap().0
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
                ClientOnGround::default(),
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
}
