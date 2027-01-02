use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Query, ResMut};
use bevy_math::DVec3;
use mcrs_command::Limits;
use mcrs_minecraft_core::{Look, LookAnchor, RelativeFlags};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_player_state::EntityTeleported;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_motion_state::{FallDistance, OnGround, Transform, Velocity};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundChatCommand,
};
use mcrs_minecraft_wire::{Bounded, VarInt};
use serde_json::{Value, json};

use mcrs_minecraft_protocol_clientbound::clientbound::LookAtEntity;

use crate::host_app::{self, PlayServer};
use crate::mob::mob_loot::{self, Observing};
use crate::mob::summon_keys::rows_of;
use crate::support::{chats, player_display_name};

use crate::command::commands::{
    GUEST, THIRD, command, command_host, command_to, moved_to, red, transform, transform_in,
    translated,
};

const RELATIVE: Uuid = Uuid::from_u128(11);
const FACING: Uuid = Uuid::from_u128(12);
const ACCEPTING: Uuid = Uuid::from_u128(13);
const UNCONFIRMED: Uuid = Uuid::from_u128(14);
const CHAINED: Uuid = Uuid::from_u128(15);
const NON_FINITE: Uuid = Uuid::from_u128(16);
const COUNTED: Uuid = Uuid::from_u128(17);
const FOLLOWER: Uuid = Uuid::from_u128(18);

#[test]
fn teleport_moves_validates_and_confirms_each_player() {
    let mut server = PlayServer::start_in(
        command_host(Limits::default()),
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_nether", "minecraft:the_nether"),
        ],
        &[
            (RELATIVE, 2),
            (FACING, 2),
            (ACCEPTING, 2),
            (UNCONFIRMED, 2),
            (CHAINED, 2),
            (NON_FINITE, 2),
            (COUNTED, 2),
            (FOLLOWER, 2),
        ],
        0,
    );
    the_relative_axes_are_sent_and_the_position_reported(&mut server);
    facing_keeps_the_rotation_then_looks_at_the_target(&mut server);
    a_move_after_each_accept_moves_the_player(&mut server);
    a_move_is_ignored_until_the_accept(&mut server);
    a_command_starts_from_the_teleported_position(&mut server);
    non_finite_coordinates_are_rejected(&mut server);
    teleport_ids_follow_the_counter(&mut server);
    an_entity_gives_dimension_position_and_rotation(&mut server);
}

fn teleport_ids(packets: &[PacketPayload]) -> Vec<i32> {
    packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::PlayerPosition(position) => Some(position.teleport_id.0),
            _ => None,
        })
        .collect()
}

fn accept_teleports(server: &mut PlayServer, dim: Entity, anchor: Entity, ids: &[i32]) {
    let at = transform_in(server, dim, anchor).translation;
    for &id in ids {
        server.queue(
            anchor,
            &ServerboundAcceptTeleportation {
                teleport_id: VarInt(id),
                position: at.into(),
                look: mcrs_minecraft_core::Look::default(),
            },
        );
    }
    server.ticks(anchor, 2);
}

fn the_relative_axes_are_sent_and_the_position_reported(server: &mut PlayServer) {
    let (op, _) = server.join(RELATIVE, "Relative");
    let packets = command(server, op, "tp ~1 ~ 3");
    let position = packets
        .iter()
        .find_map(|packet| match packet {
            PacketPayload::PlayerPosition(position) => Some(position),
            _ => None,
        })
        .expect("the player is moved");
    assert_eq!(position.position, DVec3::new(1.0, 0.0, 3.5));
    assert_eq!(
        position.flags,
        RelativeFlags::X
            | RelativeFlags::Y
            | RelativeFlags::ROTATION
            | RelativeFlags::VELOCITY_X
            | RelativeFlags::VELOCITY_Y
    );
    assert_eq!(
        chats(&packets),
        [moved_to(
            player_display_name("Relative", RELATIVE),
            ["9.500000", "64.000000", "3.500000"]
        )]
    );
}

fn facing_keeps_the_rotation_then_looks_at_the_target(server: &mut PlayServer) {
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerLookAt;
    let (op, _) = server.join(FACING, "Facing");
    let packets = command(server, op, "tp @s 0.5 64 0.5 facing 0.5 64 10.5");
    let moves: Vec<_> = packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::PlayerPosition(position) => Some(position),
            _ => None,
        })
        .collect();
    let [position] = moves[..] else {
        panic!("{packets:?}");
    };
    assert_eq!((position.look.yaw, position.look.pitch), (0.0, 0.0));
    assert_eq!(position.flags, RelativeFlags::ROTATION);
    let looks: Vec<_> = packets
        .iter()
        .skip_while(|packet| !matches!(packet, PacketPayload::PlayerPosition(_)))
        .filter_map(|packet| match packet {
            PacketPayload::PlayerLookAt(look_at) => Some(look_at),
            _ => None,
        })
        .collect();
    assert_eq!(
        looks,
        [&ClientboundPlayerLookAt {
            from: LookAnchor::Feet,
            target: DVec3::new(0.5, 64.0, 10.5),
            entity: None,
        }]
    );
}

fn a_move_after_each_accept_moves_the_player(server: &mut PlayServer) {
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundMovePlayerPos;
    let (op, joined) = server.join(ACCEPTING, "Accepting");
    server.load(op);
    let overworld = server.dim;
    accept_teleports(server, overworld, op, &teleport_ids(&joined));
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    let cases = [
        ("tp @s 2 64 2", overworld, DVec3::new(3.0, 64.0, 2.0)),
        (
            "execute in minecraft:the_nether run tp @s 0 100 0",
            nether,
            DVec3::new(1.0, 100.0, 0.0),
        ),
    ];
    for (line, dim, step) in cases {
        let ids = teleport_ids(&command(server, op, line));
        assert_eq!(ids.len(), 1, "{line}: one position per move");
        accept_teleports(server, dim, op, &ids);
        server.load(op);
        let packets = server.send(
            op,
            &ServerboundMovePlayerPos {
                position: step.into(),
                flags: mcrs_minecraft_protocol_serverbound::MoveFlags::new().with_on_ground(true),
            },
        );
        assert_eq!(transform_in(server, dim, op).translation, step, "{line}");
        assert!(
            teleport_ids(&packets).is_empty(),
            "{line}: the server does not echo a client move"
        );
    }
}

fn a_move_is_ignored_until_the_accept(server: &mut PlayServer) {
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundMovePlayerPos;
    let (op, joined) = server.join(UNCONFIRMED, "Unconfirmed");
    server.load(op);
    let ids = teleport_ids(&command(server, op, "tp @s 2 64 2"));
    let pending = [teleport_ids(&joined), ids].concat();
    let step = DVec3::new(3.0, 64.0, 2.0);
    let move_to_step = |server: &mut PlayServer| {
        server.send(
            op,
            &ServerboundMovePlayerPos {
                position: step.into(),
                flags: mcrs_minecraft_protocol_serverbound::MoveFlags::new().with_on_ground(true),
            },
        );
        transform(server, op).translation
    };
    assert_eq!(
        move_to_step(server),
        DVec3::new(2.5, 64.0, 2.5),
        "two teleports are unconfirmed"
    );
    let dim = server.dim;
    accept_teleports(server, dim, op, &pending[..1]);
    assert_eq!(
        move_to_step(server),
        DVec3::new(2.5, 64.0, 2.5),
        "TP-CONFIRM-ACC-002: an accept of a replaced teleport confirms nothing"
    );
    accept_teleports(server, dim, op, &pending[1..]);
    assert_eq!(move_to_step(server), step);
}

fn a_command_starts_from_the_teleported_position(server: &mut PlayServer) {
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
    use mcrs_minecraft_wire::Bounded;
    let (op, _) = server.join(CHAINED, "Chained");
    for line in ["tp 0.5 64 20.5", "tp ~ ~ ~5"] {
        server.queue(
            op,
            &ServerboundChatCommand {
                command: Bounded(line),
            },
        );
    }
    let (packets, pending) = server.ticks_to_player(op, 2, |world, player| {
        host_app::pending_teleport(world, player)
    });
    let end = DVec3::new(0.5, 64.0, 25.5);
    assert_eq!(
        (
            transform(server, op).translation,
            teleport_ids(&packets),
            pending,
            chats(&packets).last().cloned(),
        ),
        (
            end,
            vec![2, 3],
            Some((3, end)),
            Some(moved_to(
                player_display_name("Chained", CHAINED),
                ["0.500000", "64.000000", "25.500000"]
            )),
        ),
        "the second command reads the position that the first one placed"
    );
}

fn non_finite_coordinates_are_rejected(server: &mut PlayServer) {
    let (op, _) = server.join(NON_FINITE, "NonFinite");
    let before = transform(server, op).translation;
    let huge = "9".repeat(400);
    let range_error = red(translated("commands.teleport.invalidPosition", &[]));
    let cases = [
        ("tp NaN 0 0".to_owned(), true),
        ("tp inf 0 0".to_owned(), true),
        ("tp 0 -Infinity 0".to_owned(), true),
        (format!("tp {huge} 0 0"), false),
        (format!("tp 0 -{huge} 0"), false),
    ];
    for (line, any_error) in cases {
        let packets = command(server, op, &line);
        assert!(teleport_ids(&packets).is_empty(), "{line}");
        assert_eq!(transform(server, op).translation, before, "{line}");
        if !any_error {
            assert!(
                !chats(&packets).contains(&range_error),
                "{line}: the number is refused while parsing, before the range check"
            );
        }
    }
}

fn teleport_ids_follow_the_counter(server: &mut PlayServer) {
    let (op, joined) = server.join(COUNTED, "Counted");
    let first = teleport_ids(&command(server, op, "tp 0 100 0"));
    let second = teleport_ids(&command(server, op, "tp 0 101 0"));
    assert_eq!(
        (teleport_ids(&joined), first, second),
        (vec![1], vec![2], vec![3]),
        "TP-CONFIRM-ID-001: the first teleport of a connection has the id 1"
    );
}

fn an_entity_gives_dimension_position_and_rotation(server: &mut PlayServer) {
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerLookAt;
    let (op, _) = server.join(FOLLOWER, "Follower");
    let (_, joined) = server.join(GUEST, "Guest");
    let guest_id = joined
        .iter()
        .find_map(|packet| match packet {
            PacketPayload::PlayerLogin(login) => Some(login.player_id),
            _ => None,
        })
        .unwrap();
    let overworld = server.dim;
    let nether = host_app::label_of(&server.app, "minecraft:the_nether");
    server.join_in(nether, THIRD, "Nether");
    command(server, op, "tp Guest 13.5 64 8.5 -30 5");
    command(
        server,
        op,
        "execute in minecraft:the_nether run tp Nether 9.5 64 8.5 90 10",
    );

    let cases = [
        (
            "tp @s Guest",
            overworld,
            (13.5, 64.0, 8.5),
            (-30.0, 5.0),
            player_display_name("Guest", GUEST),
        ),
        (
            "tp @s Nether",
            nether,
            (9.5, 64.0, 8.5),
            (90.0, 10.0),
            player_display_name("Nether", THIRD),
        ),
    ];
    for (line, dim, (x, y, z), (yaw, pitch), destination) in cases {
        assert_eq!(
            chats(&command(server, op, line)),
            [Text::translate(
                "commands.teleport.success.entity.single",
                vec![player_display_name("Follower", FOLLOWER), destination]
            )],
            "{line}"
        );
        let at = transform_in(server, dim, op);
        assert_eq!(
            (at.translation, at.rotation.yaw(), at.rotation.pitch()),
            (DVec3::new(x, y, z), yaw, pitch),
            "{line}"
        );
    }

    command(
        server,
        op,
        "execute in minecraft:overworld run tp @s 0.5 64 0.5",
    );
    let packets = command(server, op, "tp @s 0.5 64 0.5 facing entity Guest");
    let looks: Vec<_> = packets
        .iter()
        .filter_map(|packet| match packet {
            PacketPayload::PlayerLookAt(look_at) => Some(look_at),
            _ => None,
        })
        .collect();
    assert_eq!(
        looks,
        [&ClientboundPlayerLookAt {
            from: LookAnchor::Feet,
            target: DVec3::new(13.5, 64.0, 8.5),
            entity: Some(LookAtEntity {
                id: VarInt(guest_id),
                anchor: LookAnchor::Feet,
            }),
        }]
    );
    let rotation = transform(server, op).rotation;
    let yaw = 8.0f32.atan2(13.0).to_degrees() - 90.0;
    assert!(
        (rotation.yaw() - yaw).abs() < 1e-3 && rotation.pitch().abs() < 1e-3,
        "{rotation:?}"
    );
}

fn command_of(row: &Value, index: usize) -> &str {
    row["commands"][index].as_str().expect("a command")
}

fn angles(value: &Value) -> Look {
    let [yaw, pitch] = serde_json::from_value(value.clone()).expect("two angles");
    Look { yaw, pitch }
}

#[derive(Resource, Default)]
struct Teleported(Vec<Value>);

fn record_teleport(
    teleported: On<EntityTeleported>,
    moved: Query<(&Transform, &Velocity, &FallDistance, &OnGround)>,
    mut states: ResMut<Teleported>,
) {
    let Ok((transform, velocity, fallen, on_ground)) = moved.get(teleported.entity) else {
        return;
    };
    let look = Look::from(transform.rotation);
    states.0.push(json!({
        "Rotation": [look.yaw, look.pitch],
        "Motion": velocity.0.to_array(),
        "fall_distance": fallen.0,
        "OnGround": i8::from(on_ground.0),
        "Pos": transform.translation.to_array(),
    }));
}

#[test]
fn a_teleport_gives_the_recorded_state_of_each_pig() {
    const LAUNCHED: &str = "Motion:[1d,-2d,3d],fall_distance:7.5d,";
    let (mut server, operator) = mob_loot::start(Observing::Nothing);
    command(&mut server, operator, "tp @s 8 64 8 0 0");
    server.at_tick_start(|world| {
        world.init_resource::<Teleported>();
        world.add_observer(record_teleport);
    });
    let rows = rows_of("command");
    let runnable = rows.iter().filter(|row| {
        command_of(row, 0).starts_with("summon pig ") && command_of(row, 1).starts_with("tp ")
    });
    let mut count = 0;
    for (row, number) in runnable.zip(100..) {
        let summon = command_of(row, 0);
        let teleport = command_of(row, 1);
        let launched = summon.contains(LAUNCHED);
        let key = Uuid::from_u128(number);
        let summon =
            summon
                .replace(LAUNCHED, "")
                .replacen('{', &format!("{{UUID:[I;0,0,0,{number}],"), 1);
        command(&mut server, operator, &summon);
        server.ticks(operator, 2);
        server.at_tick_start(move |world| {
            let pig = world
                .query::<(Entity, &EntityUuid)>()
                .iter(world)
                .find_map(|(entity, uuid)| (uuid.0 == key).then_some(entity))
                .expect("the pig is summoned");
            if launched {
                world
                    .entity_mut(pig)
                    .insert((Velocity(DVec3::new(1.0, -2.0, 3.0)), FallDistance(7.5)));
            }
        });
        let line = teleport.replace("@e[tag=t]", &key.to_string());
        let (_, states) = command_to(&mut server, operator, &line, |world| {
            std::mem::take(&mut world.resource_mut::<Teleported>().0)
        });
        let [states] = states.as_slice() else {
            panic!("{teleport}: {states:?}");
        };
        for (name, expected) in row["values"].as_object().expect("the values") {
            assert_eq!(states[name], *expected, "CMD-TP-005: {name}: {teleport}");
        }
        count += 1;
    }
    assert_eq!(count, 13);
}

#[test]
fn a_teleport_sends_the_recorded_rotation_to_a_player_and_stores_the_accepted_one() {
    let (mut server, operator) = mob_loot::start(Observing::Nothing);
    command(&mut server, operator, "tp @s 8 64 8 0 0");
    let (probe, _) = server.join(Uuid::from_u128(19), "Probe");
    let rows = rows_of("player_command");
    let runnable = rows
        .iter()
        .filter(|row| command_of(row, 0).starts_with("tp "));
    let mut count = 0;
    for row in runnable {
        let line = command_of(row, 0);
        server.queue(
            operator,
            &ServerboundChatCommand {
                command: Bounded(line),
            },
        );
        let packets = server.ticks(probe, 2);
        let sent = packets
            .iter()
            .find_map(|packet| match packet {
                PacketPayload::PlayerPosition(position) => Some(position),
                _ => None,
            })
            .expect("the player is moved");
        let expected = &row["player_position"];
        assert_eq!(
            json!({
                "yaw": sent.look.yaw,
                "pitch": sent.look.pitch,
                "relative_flags": sent.flags.bits(),
            }),
            *expected,
            "CMD-TP-005: {line}"
        );
        server.send(
            probe,
            &ServerboundAcceptTeleportation {
                teleport_id: sent.teleport_id,
                position: DVec3::new(8.5, -60.0, 8.5).into(),
                look: angles(&row["client"]),
            },
        );
        let held = transform(&mut server, probe).rotation;
        assert_eq!(
            Look::from(held),
            angles(&row["server_after_accept"]),
            "CMD-TP-005: {line}"
        );
        count += 1;
    }
    assert_eq!(count, 8);
}
