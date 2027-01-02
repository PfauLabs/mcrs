use std::collections::HashMap;

use crate::support::{give_effect, set_game_mode, test_item_table, test_registries};
use bevy_app::{App, FixedFirst};
use bevy_ecs::entity::Entity;
use bevy_ecs::prelude::{Res, ResMut, Resource};
use bevy_math::DVec3;
use mcrs_command::Limits;
use mcrs_minecraft_command_engine::{CommandLimits, CommandPlugin};
use mcrs_minecraft_core::MainArm;
use mcrs_minecraft_core::{Direction, Look};
use mcrs_minecraft_engine_bus::{ColumnRequest, ColumnVersion, PacketPayload, SubscriptionId};
use mcrs_minecraft_engine_column_streams::ColumnRequests;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_host::{BirthClockPlugin, WorldClockHostPlugin};
use mcrs_minecraft_engine_item::{ItemCommandsExt, StackCommandsExt};
use mcrs_minecraft_engine_player::PlayerSwingBroadcastPlugin;
use mcrs_minecraft_engine_registries::WorldClockPlugin;
use mcrs_minecraft_environment::AdvanceTime;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_item_registries::registry_names::RegistryNames;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack_saved::read_saved;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_motion_state::Transform;
use mcrs_minecraft_protocol::Packet;
use mcrs_minecraft_protocol::bytes::Bytes;
use mcrs_minecraft_protocol::client_information::ClientInformation;
use mcrs_minecraft_protocol::client_information::{ChatMode, DisplayedSkinParts, ParticleStatus};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundSwingAnimation;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundChatCommand, ServerboundChunkBatchReceived,
    ServerboundClientInformation, ServerboundPlayerAction, ServerboundPlayerLoaded,
    ServerboundPunch, ServerboundSetCarriedItem, ServerboundUseItemOn,
};
use mcrs_minecraft_server::VanillaChatPlugin;
use mcrs_minecraft_server::{
    VanillaBlockPlacePlugin, VanillaBlocksPlugin, VanillaEntityPhysicsPlugin,
    VanillaItemEntityPlugin, VanillaSwingPlugin,
};
use mcrs_minecraft_snbt::parse_compound;
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;
use mcrs_minecraft_vanilla_inventory_persistence::InventoryPersistencePlugin;
use mcrs_minecraft_wire::{Bounded, VarInt};
use mcrs_voxel::{BlockPos, ColumnPos};

use crate::command::commands::queue_stone_column;
use crate::host_app::{self, PlayServer, decoded, label_of, replicated, sent_to};

const ALICE: Uuid = Uuid::from_u128(101);
const BOB: Uuid = Uuid::from_u128(202);
const CHARLIE: Uuid = Uuid::from_u128(303);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ObservedSwing {
    entity_id: i32,
    hand: Hand,
    animation: SwingAnimationKind,
    duration: i32,
}

fn start_swing_server(dimensions: &[(&str, &str)]) -> PlayServer {
    start_in(swing_app(), dimensions)
}

fn swing_app() -> App {
    let mut app = host_app::make_host_app();
    app.insert_resource(test_item_table());
    app.insert_resource(CommandLimits(Limits::default()));
    app.add_plugins(WorldClockPlugin);
    app.insert_resource(AdvanceTime(false));
    app.add_plugins(WorldClockHostPlugin);
    app.add_plugins(BirthClockPlugin);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaChatPlugin);
    app.add_plugins((
        VanillaEntityPhysicsPlugin,
        VanillaBlocksPlugin,
        VanillaItemEntityPlugin,
        InventoryPersistencePlugin,
        VanillaBlockPlacePlugin,
        PlayerSwingBroadcastPlugin,
        VanillaSwingPlugin,
        VanillaCommandsPlugin,
    ));
    app
}

fn start_in(app: App, dimensions: &[(&str, &str)]) -> PlayServer {
    let mut server = PlayServer::start_in(app, dimensions, &[(ALICE, 2)], 0);
    server.leave_missing_columns_unanswered(server.dim);
    queue_stone_column(&server, 0, 0);
    server
}

fn step_and_collect(
    server: &mut PlayServer,
    anchors: &[Entity],
    ticks: usize,
) -> Vec<Vec<PacketPayload>> {
    let raw = server.ticks_all(ticks);
    anchors
        .iter()
        .map(|&anchor| {
            let session = server.session_of(anchor).unwrap();
            sent_to(session, raw.clone())
        })
        .collect()
}

fn extract_swings(packets: &[PacketPayload]) -> Vec<ObservedSwing> {
    decoded::<ClientboundSwingAnimation>(packets)
        .into_iter()
        .map(|swing| ObservedSwing {
            entity_id: swing.entity_id.0,
            hand: swing.hand,
            animation: swing.animation,
            duration: swing.duration.0,
        })
        .collect()
}

fn extract_order(packets: &[PacketPayload]) -> Vec<&'static str> {
    let mut out = Vec::new();
    for packet in packets {
        match packet {
            PacketPayload::BlockUpdate(_) | PacketPayload::SectionBlocksUpdate(_) => {
                out.push("block_update");
            }
            PacketPayload::Replication(_) => {
                for (id, _) in replicated(std::slice::from_ref(packet)) {
                    if id == ClientboundSwingAnimation::ID {
                        out.push("swing");
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn action(action: PlayerAction) -> ServerboundPlayerAction {
    ServerboundPlayerAction {
        action,
        pos: BlockPos::new(0, 0, 0),
        direction: Direction::Up,
        sequence: VarInt(1),
    }
}

fn confirm_move(server: &mut PlayServer, anchor: Entity, dim: Entity, to: DVec3) {
    let player = server.on_player_in(dim, anchor, move |world, player| {
        world.get_mut::<Transform>(player).unwrap().translation = to;
        player
    });
    let _ = server.ticks_all(1);
    let player = player.take().expect("the dimension ran its tick");
    let (_, pending) = server.ticks_all_to_in(dim, 1, move |world| {
        host_app::pending_teleport(world, player).map(|(id, _)| id)
    });
    if let Some(id) = pending {
        server.queue(
            anchor,
            &ServerboundAcceptTeleportation {
                teleport_id: VarInt(id),
                position: to.into(),
                look: Look::default(),
            },
        );
        let _ = server.ticks_all(2);
    }
}

struct JoinedPair {
    alice: Entity,
    bob: Entity,
    alice_entity: Entity,
    bob_entity: Entity,
}

fn join_pair(server: &mut PlayServer) -> JoinedPair {
    let (alice, _) = server.join(ALICE, "Alice");
    let (bob, _) = server.join(BOB, "Bob");
    let sessions = [alice, bob].map(|anchor| server.session_of(anchor).unwrap());
    let (_, [alice_entity, bob_entity]) = server.ticks_all_to(5, move |world| {
        sessions.map(|session| {
            host_app::player_of(world, session).expect("the player is in the dimension")
        })
    });
    JoinedPair {
        alice,
        bob,
        alice_entity,
        bob_entity,
    }
}

#[test]
fn swg_loaded_client_punch_fallback_and_main_arm_invariance() {
    let mut server = start_swing_server(&[("minecraft:overworld", "minecraft:overworld")]);
    let pair = join_pair(&mut server);

    server.queue(pair.alice, &ServerboundPunch);
    let packets = step_and_collect(&mut server, &[pair.alice, pair.bob], 1);
    assert!(
        extract_swings(&packets[0]).is_empty(),
        "actor never receives observer-only punch"
    );
    assert!(
        extract_swings(&packets[1]).is_empty(),
        "SWG-SRC-002: punch before ServerboundPlayerLoaded or 60-tick fallback must be ignored"
    );

    server.queue(pair.alice, &ServerboundPlayerLoaded);
    server.queue(
        pair.alice,
        &ServerboundClientInformation(ClientInformation {
            locale: "en_us",
            view_distance: 2,
            chat_mode: ChatMode::Enabled,
            chat_colors: true,
            displayed_skin_parts: DisplayedSkinParts::new(),
            main_arm: MainArm::Left,
            enable_text_filtering: false,
            allow_server_listings: true,
            particle_status: ParticleStatus::All,
        }),
    );
    let _ = server.ticks_all(1);

    server.queue(pair.alice, &ServerboundPunch);
    let packets = step_and_collect(&mut server, &[pair.alice, pair.bob], 1);
    assert!(
        extract_swings(&packets[0]).is_empty(),
        "SWG-SRC-001: punch is observer-only"
    );
    let bob_swings = extract_swings(&packets[1]);
    assert_eq!(bob_swings.len(), 1);
    assert_eq!(
        (
            bob_swings[0].hand,
            bob_swings[0].animation,
            bob_swings[0].duration
        ),
        (Hand::Main, SwingAnimationKind::Whack, 6),
        "SWG-PKT-001: left main_arm still wires as Main"
    );

    let _ = server.ticks_all(55);
    server.queue(pair.bob, &ServerboundPunch);
    let packets = step_and_collect(&mut server, &[pair.alice, pair.bob], 1);
    assert_eq!(
        extract_swings(&packets[0]).len(),
        1,
        "SWG-SRC-001: 60-tick fallback enables punch without ServerboundPlayerLoaded"
    );
}

fn saved_stack(table: &ItemTable, saved: &str) -> ItemStack {
    let saved = parse_compound(saved).unwrap();
    let names = RegistryNames::new(test_registries(), table);
    ItemStack::normalize(read_saved(&saved, &names).unwrap(), table)
}

fn equip_test_items(server: &mut PlayServer, player: Entity) {
    let table = test_item_table();
    let items = [
        (
            0,
            saved_stack(
                &table,
                r#"{id:"minecraft:stick",components:{"minecraft:attack_animation":{type:"none",duration:10}}}"#,
            ),
        ),
        (
            1,
            saved_stack(
                &table,
                r#"{id:"minecraft:stick",count:3,components:{"minecraft:piercing_weapon":{},"minecraft:attack_animation":{type:"stab",duration:12}}}"#,
            ),
        ),
        (
            2,
            saved_stack(
                &table,
                r#"{id:"minecraft:stick",components:{"minecraft:attack_animation":{type:"whack",duration:0}}}"#,
            ),
        ),
    ];
    server.at_tick_start(move |world| {
        for (slot, stack) in items {
            world.commands().spawn_stack(stack).put_at(player, slot);
        }
    });
}

fn swings_for(server: &mut PlayServer, viewer: Entity) -> Vec<ObservedSwing> {
    extract_swings(&step_and_collect(server, &[viewer], 1)[0])
}

#[test]
fn swg_item_components_effects_and_cooldowns() {
    let mut server = start_swing_server(&[("minecraft:overworld", "minecraft:overworld")]);
    let pair = join_pair(&mut server);
    server.queue(pair.alice, &ServerboundPlayerLoaded);
    let _ = server.ticks_all(1);
    equip_test_items(&mut server, pair.alice_entity);

    server.queue(pair.alice, &ServerboundPunch);
    let swing = swings_for(&mut server, pair.bob)[0];
    assert_eq!(
        (swing.animation, swing.duration),
        (SwingAnimationKind::None, 10)
    );
    for _ in 0..5 {
        server.queue(pair.alice, &ServerboundPunch);
        assert!(
            swings_for(&mut server, pair.bob).is_empty(),
            "SWG-STA-005: cooldown must block ticks T+1..T+5"
        );
    }

    server.queue(pair.alice, &ServerboundSetCarriedItem { slot: 1 });
    server.queue(pair.alice, &action(PlayerAction::Stab));
    let swing = swings_for(&mut server, pair.bob)[0];
    assert_eq!(
        (swing.animation, swing.duration),
        (SwingAnimationKind::Stab, 12),
        "SWG-SRC-003: stab must work immediately on same tick as equip"
    );

    let _ = server.ticks_all(7);
    server.queue(pair.alice, &ServerboundPunch);
    server.queue(pair.alice, &action(PlayerAction::DropItem));
    assert_eq!(
        swings_for(&mut server, pair.bob).len(),
        1,
        "SWG-STA-004: at most one swing per actor per tick"
    );

    let _ = server.ticks_all(7);
    server.queue(pair.alice, &action(PlayerAction::DropItem));
    let bob_swings = swings_for(&mut server, pair.bob);
    assert_eq!(bob_swings.len(), 1);
    assert_eq!(
        (
            bob_swings[0].hand,
            bob_swings[0].animation,
            bob_swings[0].duration
        ),
        (Hand::Main, SwingAnimationKind::Whack, 6),
        "SWG-CMP-002: drop must use default main whack 6 regardless of item components"
    );

    server.queue(pair.alice, &ServerboundSetCarriedItem { slot: 2 });
    let _ = server.ticks_all(4);
    server.queue(pair.alice, &ServerboundPunch);
    assert_eq!(swings_for(&mut server, pair.bob)[0].duration, 0);
    server.queue(pair.alice, &ServerboundPunch);
    assert_eq!(
        swings_for(&mut server, pair.bob).len(),
        1,
        "SWG-STA-003: duration 0 must unlock immediately at T + 1"
    );

    server.queue(pair.alice, &ServerboundSetCarriedItem { slot: 3 });
    give_effect(&server, pair.alice_entity, MobEffect::MiningFatigue, 1, 10);
    server.queue(pair.alice, &ServerboundPunch);
    assert_eq!(
        swings_for(&mut server, pair.bob)[0].duration,
        6,
        "SWG-CMP-003: wire duration must stay unscaled under mining fatigue"
    );
    for _ in 0..5 {
        server.queue(pair.alice, &ServerboundPunch);
        assert!(
            swings_for(&mut server, pair.bob).is_empty(),
            "SWG-STA-002: fatigue D=10 blocks up to T+5"
        );
    }
    server.queue(pair.alice, &ServerboundPunch);
    assert_eq!(
        swings_for(&mut server, pair.bob).len(),
        1,
        "SWG-STA-002: fatigue D=10 unlocks at T+6"
    );
}

#[test]
fn swg_spectator_range_late_viewer_and_dimension_change() {
    let mut server = start_swing_server(&[
        ("minecraft:overworld", "minecraft:overworld"),
        ("minecraft:the_nether", "minecraft:the_nether"),
    ]);
    let pair = join_pair(&mut server);
    server.queue(pair.alice, &ServerboundPlayerLoaded);
    server.queue(pair.bob, &ServerboundPlayerLoaded);
    let _ = server.ticks_all(1);

    set_game_mode(&server, pair.bob_entity, GameMode::Spectator);
    let _ = server.ticks_all(1);
    server.queue(pair.bob, &ServerboundPunch);
    assert!(
        extract_swings(&step_and_collect(&mut server, &[pair.alice, pair.bob], 1)[0]).is_empty(),
        "SWG-SRC-002: spectator punch must emit nothing"
    );
    server.queue(pair.alice, &ServerboundPunch);
    assert_eq!(
        extract_swings(&step_and_collect(&mut server, &[pair.alice, pair.bob], 1)[1]).len(),
        1,
        "SWG-DST-001: spectator viewer still receives observer swings"
    );

    let (charlie, charlie_packets) = server.join(CHARLIE, "Charlie");
    assert!(
        extract_swings(&charlie_packets).is_empty(),
        "SWG-DST-002: late viewer joining must never replay old swings"
    );

    let dim = server.dim;
    confirm_move(&mut server, charlie, dim, DVec3::new(500.5, 64.0, 500.5));
    let _ = server.ticks_all(6);
    server.queue(pair.alice, &ServerboundPunch);
    let packets = step_and_collect(&mut server, &[pair.bob, charlie], 1);
    assert_eq!(
        extract_swings(&packets[0]).len(),
        1,
        "SWG-DST-001: tracking observer in range receives swing"
    );
    assert!(
        extract_swings(&packets[1]).is_empty(),
        "SWG-DST-001: player outside tracking range receives no swing"
    );

    server.queue(
        pair.alice,
        &ServerboundChatCommand {
            command: Bounded("execute in minecraft:the_nether run tp @s 8 64 8"),
        },
    );
    let _ = server.ticks_all(4);
    let nether = label_of(&server.app, "minecraft:the_nether");
    let (bob_nether, _) = server.join_in(nether, Uuid::from_u128(404), "BobNether");
    let _ = server.ticks_all(4);

    server.queue(pair.alice, &ServerboundPunch);
    assert!(
        extract_swings(&step_and_collect(&mut server, &[bob_nether], 1)[0]).is_empty(),
        "SWG-SRC-002: client load state must reset after dimension change"
    );
    server.queue(pair.alice, &ServerboundPlayerLoaded);
    let _ = server.ticks_all(1);
    server.queue(pair.alice, &ServerboundPunch);
    let nether_swings = extract_swings(&step_and_collect(&mut server, &[bob_nether], 1)[0]);
    assert_eq!(nether_swings.len(), 1);
    assert_ne!(
        nether_swings[0].entity_id, 0,
        "SWG-PKT-001: swing carries valid protocol entity id"
    );
}

#[derive(Resource, Default)]
struct Subscriptions(HashMap<ColumnPos, SubscriptionId>);

fn note_subscriptions(requests: Res<ColumnRequests>, mut noted: ResMut<Subscriptions>) {
    for request in &requests.0 {
        if let ColumnRequest::Want {
            column,
            subscription,
        } = *request
        {
            noted.0.insert(column, subscription);
        }
    }
}

#[test]
fn plc_block_place_swing_precedes_block_update_and_ignores_refusal() {
    let mut app = swing_app();
    app.add_dimension_plugin(|app: &mut App| {
        app.init_resource::<Subscriptions>();
        app.add_systems(FixedFirst, note_subscriptions);
    });
    let mut server = start_in(app, &[("minecraft:overworld", "minecraft:overworld")]);
    let pair = join_pair(&mut server);
    server.queue(pair.alice, &ServerboundPlayerLoaded);
    let dim = server.dim;
    confirm_move(&mut server, pair.alice, dim, DVec3::new(8.5, 64.0, 8.5));
    confirm_move(&mut server, pair.bob, dim, DVec3::new(10.5, 64.0, 8.5));
    server.queue(
        pair.alice,
        &ServerboundChunkBatchReceived {
            desired_chunks_per_tick: 64.0,
        },
    );
    server.queue(
        pair.bob,
        &ServerboundChunkBatchReceived {
            desired_chunks_per_tick: 64.0,
        },
    );
    let column = ColumnPos::new(0, 0);
    server.at_tick_start(move |world| {
        let subscription = world.resource::<Subscriptions>().0[&column];
        world.write_message(ColumnVersion {
            column,
            subscription,
            packet: Bytes::from_static(b"chunk"),
        });
    });
    let _ = server.ticks_all(3);

    let off_stack = saved_stack(
        &test_item_table(),
        r#"{id:"minecraft:stone",count:16,components:{"minecraft:interact_animation":{type:"stab",duration:8}}}"#,
    );
    server.at_tick_start(move |world| {
        world
            .commands()
            .spawn_stack(off_stack)
            .put_at(pair.alice_entity, 40);
    });

    let place = ServerboundUseItemOn {
        hand: Hand::Off,
        block_pos: BlockPos::new(6, 63, 8),
        face: Direction::Up,
        cursor_x: 0.5,
        cursor_y: 1.0,
        cursor_z: 0.5,
        inside_block: false,
        world_border_hit: false,
        sequence: VarInt(1),
    };
    server.queue(pair.alice, &place);
    let packets = step_and_collect(&mut server, &[pair.alice, pair.bob], 2);

    assert!(
        extract_swings(&packets[0]).is_empty(),
        "SWG-SRC-006: client-predicted block placement swing must be observer-only"
    );
    let bob_swings = extract_swings(&packets[1]);
    assert_eq!(bob_swings.len(), 1);
    assert_eq!(
        (
            bob_swings[0].hand,
            bob_swings[0].animation,
            bob_swings[0].duration
        ),
        (Hand::Off, SwingAnimationKind::Stab, 8)
    );
    let order = extract_order(&packets[1]);
    let swing_index = order.iter().position(|&kind| kind == "swing").unwrap();
    let block_index = order
        .iter()
        .position(|&kind| kind == "block_update")
        .unwrap();
    assert!(
        swing_index < block_index,
        "SWG-DST-003: swing_animation must precede block_update in {order:?}"
    );

    let _ = server.ticks_all(5);
    let out_of_reach = ServerboundUseItemOn {
        block_pos: BlockPos::new(100, 63, 100),
        sequence: VarInt(2),
        ..place
    };
    server.queue(pair.alice, &out_of_reach);
    let packets = step_and_collect(&mut server, &[pair.alice, pair.bob], 2);
    assert!(
        extract_swings(&packets[1]).is_empty(),
        "SWG-SRC-006: refused block place must emit no swing"
    );
}
