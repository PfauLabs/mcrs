use bevy_ecs::entity::Entity;
use mcrs_minecraft_engine_entity_data::Glowing;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_player_motion_state::MoveRules;
use mcrs_minecraft_pose::Pose;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSetEntityData;
use mcrs_minecraft_protocol_field::entity::{MetaDataValue, MetadataEntry};
use mcrs_minecraft_protocol_field::entity_data_index::{HEALTH, SHARED_FLAG_GLOWING, SHARED_FLAGS};
use mcrs_minecraft_protocol_serverbound::serverbound::{
    PlayerCommandAction, PlayerInputFlags, ServerboundPlayerCommand, ServerboundPlayerInput,
};
use mcrs_minecraft_server::{
    VanillaEntityAttributesPlugin, VanillaEntityPhysicsPlugin, VanillaPlayerPosePlugin,
};
use mcrs_minecraft_wire::{Decode, VarInt};

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, PlayServer, own_decoded, replicated, sent_to};

#[test]
fn the_pose_of_a_player_follows_its_input_its_space_and_its_move_rules() {
    pose_net_003_a_shift_input_reaches_each_tracker_as_crouching_and_the_shift_flag();
    phy_box_006_a_crawling_player_with_free_space_above_stands_up_without_a_new_input();
    pose_move_rules_a_forced_pose_replaces_the_selected_pose();
}

#[test]
fn a_player_is_told_its_health_only_when_the_server_holds_one() {
    for damage in [false, true] {
        let mut app = host_app::make_host_app();
        if damage {
            app.add_plugins(VanillaEntityAttributesPlugin);
        }
        let mut server = PlayServer::start(app, &[], 0);
        queue_stone_column(&server, 0, 0);
        let (_, packets) = server.join(Uuid::from_u128(1), "Entrant");

        let told = own_decoded::<ClientboundSetEntityData>(&packets)
            .flat_map(|data| data.metadata.0)
            .any(|entry| entry.index == HEALTH);
        assert_eq!(told, damage, "with damage: {damage}");
    }
}

fn entries_of(records: &[(i32, Vec<u8>)], player: i32) -> Vec<MetadataEntry<'_>> {
    records
        .iter()
        .filter(|(id, _)| *id == ClientboundSetEntityData::ID)
        .map(|(_, bytes)| ClientboundSetEntityData::decode(&mut bytes.as_slice()).unwrap())
        .filter(|data| data.entity_id.0 == player)
        .flat_map(|data| data.metadata.0)
        .collect()
}

fn flags(value: i8) -> MetadataEntry<'static> {
    MetadataEntry {
        index: SHARED_FLAGS,
        value: MetaDataValue::Byte(value),
    }
}

#[test]
fn the_flags_of_a_player_share_one_byte_and_a_late_viewer_gets_the_held_values() {
    let mut app = host_app::make_host_app();
    app.add_plugins(VanillaEntityPhysicsPlugin);
    let mut server = PlayServer::start(app, &[], 0);
    queue_stone_column(&server, 0, 0);
    let dim = server.dim;
    let runner = server.admit(dim, Uuid::from_u128(1), "Runner");
    let watcher = server.admit(dim, Uuid::from_u128(2), "Watcher");
    server.ticks_all(3);
    server.load(runner);
    let id = player_network_id(server.session_of(runner).unwrap());
    let steps = [
        (Step::Shift(true), 0x02),
        (Step::Sprint(PlayerCommandAction::StartSprinting), 0x0a),
        (Step::Shift(false), 0x08),
    ];
    for (step, expected) in steps {
        match step {
            Step::Shift(shift) => {
                let input = PlayerInputFlags::new().with_shift(shift);
                server.queue(runner, &ServerboundPlayerInput { input });
            }
            Step::Sprint(action) => server.queue(
                runner,
                &ServerboundPlayerCommand {
                    entity_id: VarInt(id),
                    action,
                    data: VarInt(0),
                },
            ),
        }
        let packets = server.ticks_all(2);
        for anchor in [runner, watcher] {
            let session = server.session_of(anchor).unwrap();
            let sent = sent_to(session, packets.clone());
            let records = replicated(&sent);
            let told: Vec<_> = if anchor == runner {
                own_decoded::<ClientboundSetEntityData>(&sent)
                    .flat_map(|data| data.metadata.0)
                    .collect()
            } else {
                entries_of(&records, id)
            };
            assert_eq!(told, [flags(expected)], "{step:?}");
        }
    }

    let late = server.admit(dim, Uuid::from_u128(3), "Late");
    let packets = server.ticks_all(6);
    let late = server.session_of(late).unwrap();
    let records = replicated(&sent_to(late, packets));
    let health = MetadataEntry {
        index: HEALTH,
        value: MetaDataValue::Float(20.0),
    };
    assert_eq!(entries_of(&records, id), [flags(0x08), health]);
}

#[test]
fn the_shared_values_of_a_player_reach_its_viewers_without_the_motion_plugins() {
    let mut server = PlayServer::start(host_app::make_host_app(), &[], 0);
    queue_stone_column(&server, 0, 0);
    let dim = server.dim;
    let glower = server.admit(dim, Uuid::from_u128(1), "Glower");
    let watcher = server.admit(dim, Uuid::from_u128(2), "Watcher");
    server.ticks_all(3);
    let id = player_network_id(server.session_of(glower).unwrap());
    server.on_player(glower, |world, player| {
        world.entity_mut(player).insert(Glowing(true));
    });
    let packets = server.ticks_all(2);
    let session = server.session_of(watcher).unwrap();
    let records = replicated(&sent_to(session, packets));
    assert_eq!(
        entries_of(&records, id),
        [flags(SHARED_FLAG_GLOWING.cast_signed())]
    );
}

fn pose_after_a_tick(server: &mut PlayServer, anchor: Entity) -> Option<Pose> {
    let session = server.session_of(anchor).unwrap();
    server
        .ticks_all_to(1, move |world| {
            let player =
                host_app::player_of(world, session).expect("the player is in the dimension");
            world.get::<Pose>(player).copied()
        })
        .1
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Shift(bool),
    Sprint(PlayerCommandAction),
}

fn pose_net_003_a_shift_input_reaches_each_tracker_as_crouching_and_the_shift_flag() {
    let mut app = host_app::make_host_app();
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaPlayerPosePlugin));
    let mut server = PlayServer::start(app, &[], 0);
    queue_stone_column(&server, 0, 0);
    let dim = server.dim;
    let shifter = server.admit(dim, Uuid::from_u128(1), "Shifter");
    let watcher = server.admit(dim, Uuid::from_u128(2), "Watcher");
    server.ticks_all(3);
    server.load(shifter);
    let shifter_id = player_network_id(server.session_of(shifter).unwrap());
    let watcher_session = server.session_of(watcher).unwrap();

    server.queue(
        shifter,
        &ServerboundPlayerInput {
            input: PlayerInputFlags::new().with_shift(true),
        },
    );
    let packets = sent_to(watcher_session, server.ticks_all(2));

    let records = replicated(&packets);
    let entries = entries_of(&records, shifter_id);
    assert_eq!(
        entries,
        [
            MetadataEntry {
                index: 0,
                value: MetaDataValue::Byte(0x02),
            },
            MetadataEntry {
                index: 6,
                value: MetaDataValue::Pose(Pose::Crouching),
            },
        ]
    );
}

fn phy_box_006_a_crawling_player_with_free_space_above_stands_up_without_a_new_input() {
    let mut app = host_app::make_host_app();
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaPlayerPosePlugin));
    let mut server = PlayServer::start(app, &[], 0);
    queue_stone_column(&server, 0, 0);
    let dim = server.dim;
    let anchor = server.admit(dim, Uuid::from_u128(1), "Crawler");
    server.ticks_all(3);
    server.on_player(anchor, |world, player| {
        world.entity_mut(player).insert(Pose::Swimming);
    });

    assert_eq!(pose_after_a_tick(&mut server, anchor), Some(Pose::Standing));
}

fn pose_move_rules_a_forced_pose_replaces_the_selected_pose() {
    let mut app = host_app::make_host_app();
    app.add_plugins((VanillaEntityPhysicsPlugin, VanillaPlayerPosePlugin));
    let mut server = PlayServer::start(app, &[], 0);
    queue_stone_column(&server, 0, 0);
    let dim = server.dim;
    let anchor = server.admit(dim, Uuid::from_u128(1), "Forced");
    server.ticks_all(3);
    server.on_player(anchor, |world, player| {
        world.entity_mut(player).insert(MoveRules {
            pose: Some(Pose::Swimming),
            ..Default::default()
        });
    });

    assert_eq!(pose_after_a_tick(&mut server, anchor), Some(Pose::Swimming));
}
