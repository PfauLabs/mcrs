use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use mcrs_command::Limits;
use mcrs_minecraft_core::LookAnchor;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_text::IntoText;

use mcrs_minecraft_protocol_clientbound::clientbound::LookAtEntity;

use crate::host_app::{self, PlayServer};
use crate::support::chats;

use crate::command::commands::{
    GUEST, OPERATOR, THIRD, command, red, start, start_in, transform, transform_in, translated,
};

#[test]
fn teleport_sends_the_relative_axes_and_reports_the_resolved_position() {
    use mcrs_minecraft_protocol_clientbound::{PositionFlag as F, PositionFlags};
    let mut server = start();
    let (op, _) = server.join(OPERATOR, "Op");
    let packets = command(&mut server, op, "tp ~1 ~ 3");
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
        PositionFlags::from_iter([F::DeltaX, F::DeltaY, F::X, F::XRot, F::Y, F::YRot])
    );
    assert_eq!(
        chats(&packets),
        [Text::translate(
            "commands.teleport.success.location.single",
            vec![
                "Op".into_text(),
                "9.500000".into_text(),
                "64.000000".into_text(),
                "3.500000".into_text()
            ]
        )]
    );
}

#[test]
fn teleport_facing_keeps_the_rotation_then_looks_at_the_target() {
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerLookAt;
    use mcrs_minecraft_protocol_clientbound::{PositionFlag as F, PositionFlags};
    let mut server = start();
    let (op, _) = server.join(OPERATOR, "Op");
    let packets = command(&mut server, op, "tp @s 0.5 64 0.5 facing 0.5 64 10.5");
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
    assert_eq!(position.flags, PositionFlags::from_iter([F::XRot, F::YRot]));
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
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundAcceptTeleportation;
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

#[test]
fn a_client_move_after_it_accepts_each_teleport_moves_the_player() {
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundMovePlayerPos;
    let mut server = start_in(
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_end", "minecraft:the_end"),
        ],
        Limits::default(),
    );
    let (op, joined) = server.join(OPERATOR, "Op");
    server.load(op);
    let overworld = server.dim;
    accept_teleports(&mut server, overworld, op, &teleport_ids(&joined));
    let end = host_app::label_of(&server.app, "minecraft:the_end");
    let cases = [
        ("tp @s 2 64 2", overworld, DVec3::new(3.0, 64.0, 2.0)),
        (
            "execute in minecraft:the_end run tp @s 0 100 0",
            end,
            DVec3::new(1.0, 100.0, 0.0),
        ),
    ];
    for (line, dim, step) in cases {
        let ids = teleport_ids(&command(&mut server, op, line));
        assert_eq!(ids.len(), 1, "{line}: one position per move");
        accept_teleports(&mut server, dim, op, &ids);
        server.load(op);
        let packets = server.send(
            op,
            &ServerboundMovePlayerPos {
                position: step.into(),
                flags: mcrs_minecraft_protocol_serverbound::MoveFlags::new().with_on_ground(true),
            },
        );
        assert_eq!(
            transform_in(&mut server, dim, op).translation,
            step,
            "{line}"
        );
        assert!(
            teleport_ids(&packets).is_empty(),
            "{line}: the server does not echo a client move"
        );
    }
}

#[test]
fn a_client_move_is_ignored_until_the_client_accepts_the_teleport() {
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundMovePlayerPos;
    let mut server = start();
    let (op, joined) = server.join(OPERATOR, "Op");
    server.load(op);
    let ids = teleport_ids(&command(&mut server, op, "tp @s 2 64 2"));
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
        move_to_step(&mut server),
        DVec3::new(2.5, 64.0, 2.5),
        "two teleports are unconfirmed"
    );
    let dim = server.dim;
    accept_teleports(&mut server, dim, op, &pending[..1]);
    assert_eq!(
        move_to_step(&mut server),
        DVec3::new(2.5, 64.0, 2.5),
        "TP-CONFIRM-ACC-002: an accept of a replaced teleport confirms nothing"
    );
    accept_teleports(&mut server, dim, op, &pending[1..]);
    assert_eq!(move_to_step(&mut server), step);
}

#[test]
fn a_command_after_a_teleport_in_the_same_tick_starts_from_the_new_position() {
    use mcrs_minecraft_engine_player_state::TeleportSync;
    use mcrs_minecraft_protocol::Bounded;
    use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundChatCommand;
    let mut server = start();
    let (op, _) = server.join(OPERATOR, "Op");
    for line in ["tp 0.5 64 20.5", "tp ~ ~ ~5"] {
        server.queue(
            op,
            &ServerboundChatCommand {
                command: Bounded(line),
            },
        );
    }
    let packets = server.ticks(op, 2);
    let player = server.player(op);
    let pending = server
        .world()
        .get::<TeleportSync>(player)
        .and_then(TeleportSync::pending)
        .map(|pending| (pending.id, pending.destination.translation));
    let end = DVec3::new(0.5, 64.0, 25.5);
    assert_eq!(
        (
            transform(&mut server, op).translation,
            teleport_ids(&packets),
            pending,
            chats(&packets).last().cloned(),
        ),
        (
            end,
            vec![2, 3],
            Some((3, end)),
            Some(Text::translate(
                "commands.teleport.success.location.single",
                vec![
                    "Op".into_text(),
                    "0.500000".into_text(),
                    "64.000000".into_text(),
                    "25.500000".into_text()
                ]
            )),
        ),
        "the second command reads the position that the first one placed"
    );
}

#[test]
fn teleport_rejects_non_finite_coordinates() {
    let mut server = start();
    let (op, _) = server.join(OPERATOR, "Op");
    let before = transform(&mut server, op).translation;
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
        let packets = command(&mut server, op, &line);
        assert!(teleport_ids(&packets).is_empty(), "{line}");
        assert_eq!(transform(&mut server, op).translation, before, "{line}");
        if !any_error {
            assert!(
                !chats(&packets).contains(&range_error),
                "{line}: the number is refused while parsing, before the range check"
            );
        }
    }
}

#[test]
fn login_sends_one_position_and_teleport_ids_follow_the_counter() {
    let mut server = start();
    let (op, joined) = server.join(OPERATOR, "Op");
    let first = teleport_ids(&command(&mut server, op, "tp 0 100 0"));
    let second = teleport_ids(&command(&mut server, op, "tp 0 101 0"));
    assert_eq!(
        (teleport_ids(&joined), first, second),
        (vec![1], vec![2], vec![3]),
        "TP-CONFIRM-ID-001: the first teleport of a connection has the id 1"
    );
}

#[test]
fn teleport_to_an_entity_takes_its_dimension_position_and_rotation() {
    use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerLookAt;
    let mut server = start_in(
        &[
            ("minecraft:overworld", "minecraft:overworld"),
            ("minecraft:the_nether", "minecraft:the_nether"),
        ],
        Limits::default(),
    );
    let (op, _) = server.join(OPERATOR, "Op");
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
    command(&mut server, op, "tp Guest 13.5 64 8.5 -30 5");
    command(
        &mut server,
        op,
        "execute in minecraft:the_nether run tp Nether 9.5 64 8.5 90 10",
    );

    let cases = [
        (
            "tp @s Guest",
            overworld,
            (13.5, 64.0, 8.5),
            (-30.0, 5.0),
            "Guest",
        ),
        (
            "tp @s Nether",
            nether,
            (9.5, 64.0, 8.5),
            (90.0, 10.0),
            "Nether",
        ),
    ];
    for (line, dim, (x, y, z), (yaw, pitch), destination) in cases {
        assert_eq!(
            chats(&command(&mut server, op, line)),
            [translated(
                "commands.teleport.success.entity.single",
                &["Op", destination]
            )],
            "{line}"
        );
        let at = transform_in(&mut server, dim, op);
        assert_eq!(
            (at.translation, at.rotation.yaw(), at.rotation.pitch()),
            (DVec3::new(x, y, z), yaw, pitch),
            "{line}"
        );
    }

    command(
        &mut server,
        op,
        "execute in minecraft:overworld run tp @s 0.5 64 0.5",
    );
    let packets = command(&mut server, op, "tp @s 0.5 64 0.5 facing entity Guest");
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
    let rotation = transform(&mut server, op).rotation;
    let yaw = 8.0f32.atan2(13.0).to_degrees() - 90.0;
    assert!(
        (rotation.yaw() - yaw).abs() < 1e-3 && rotation.pitch().abs() < 1e-3,
        "{rotation:?}"
    );
}
