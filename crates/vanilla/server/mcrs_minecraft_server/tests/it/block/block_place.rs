use crate::support::test_item_table;
use bevy_app::{App, Last};
use bevy_ecs::bundle::Bundle;
use bevy_ecs::entity::Entity;
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::world::World;
use bevy_math::{DVec3, IVec3, Vec3};
use mcrs_minecraft_block_support::SupportAndConnections;
use mcrs_minecraft_core::{Baked, Direction, Look};
use mcrs_minecraft_dimension_job_fixtures::TickEndJobs;
use mcrs_minecraft_engine_block::BlockRules;
use mcrs_minecraft_engine_bus::{ColumnAudience, PacketPayload, PacketTarget};
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_entity_data::NoAi;
use mcrs_minecraft_engine_item::HolderCommandsExt;
use mcrs_minecraft_engine_mob::Mob;
use mcrs_minecraft_engine_player_state::TeleportSync;
use mcrs_minecraft_engine_session::PlayerSession;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_entity_kind::BlocksPlacement;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_stack::{Count, Kind};
use mcrs_minecraft_motion_state::{OnGround, Transform};
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundAcceptTeleportation, ServerboundUseItemOn,
};
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_server::{
    VanillaBlocksPlugin, VanillaEntityPhysicsPlugin, VanillaItemEntityPlugin,
};
use mcrs_minecraft_text::TextContent;
use mcrs_minecraft_wire::VarInt;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos};

use crate::host_app::{self, PlayServer};
use crate::support::{
    Captured, Out, WATCHER, add_placing_plugins, add_section, capture, chats, hears,
    placing_app_with, rows_hold, run_case, standalone_corpus, stone_items, take_captured, ticks,
    write_block,
};

const PLACER: Uuid = Uuid::from_u128(1);
const STONE: Kind = Kind(1);

pub(super) struct Placer {
    pub(super) anchor: Entity,
    pub(super) player: Entity,
    pub(super) session: PlayerSession,
    pub(super) dimension: Entity,
}

pub(super) fn stone() -> BlockStateId {
    standalone_corpus()
        .0
        .default_state("minecraft:stone")
        .unwrap()
}

fn placing_app() -> App {
    let mut app = host_app::make_host_app();
    app.insert_resource(stone_items());
    add_placing_plugins(&mut app);
    app
}

pub(super) fn placer_beside(
    ground: impl Fn(&DimensionTypeConfig) -> BlockPos,
) -> (PlayServer, Placer, BlockPos) {
    placer_in(placing_app(), ground)
}

pub(super) fn placer_in(
    app: App,
    ground: impl Fn(&DimensionTypeConfig) -> BlockPos,
) -> (PlayServer, Placer, BlockPos) {
    let mut server = PlayServer::start(app, &[], 0);
    server.leave_missing_columns_unanswered(server.dim);
    let sub_app = host_app::sub_app(&mut server.app, server.dim);
    sub_app.init_resource::<Captured>();
    sub_app.add_systems(Last, capture.before(TickEndJobs));
    let anchor = server.admit(server.dim, PLACER, "Placer");
    let session = server.session_of(anchor).unwrap();
    let (_, (player, dimension, config)) = server.ticks_to(anchor, 3, move |world| {
        let player = host_app::player_of(world, session).unwrap();
        world.get_mut::<PlayerGameMode>(player).unwrap().0 = GameMode::Creative;
        let dimension = world.get::<InDimension>(player).unwrap().0;
        let config = *world.get::<DimensionTypeConfig>(dimension).unwrap();
        (player, dimension, config)
    });
    server.load(anchor);
    let ground = ground(&config);
    server.at_tick_start(move |world| host_app::want_column(world, ColumnPos::from(ground)));
    ticks(&mut server, 1);
    server.at_tick_start(move |world| {
        add_section(world, dimension, ground);
        write_block(world, ground, stone(), BlockUpdateFlags::all());
    });
    ticks(&mut server, 2);
    server.at_tick_start(move |world| {
        world
            .commands()
            .entity(player)
            .give(ItemStack::new(STONE, Count::new(64).unwrap()));
        world.flush();
    });
    let placer = Placer {
        anchor,
        player,
        session,
        dimension,
    };
    move_to(
        &mut server,
        &placer,
        ground.as_dvec3() + DVec3::new(0.5, 0.0, -1.5),
    );
    (server, placer, ground)
}

fn place_player(server: &PlayServer, placer: &Placer, to: DVec3) {
    let player = placer.player;
    server.at_tick_start(move |world| {
        world.get_mut::<Transform>(player).unwrap().translation = to;
    });
}

fn move_to(server: &mut PlayServer, placer: &Placer, to: DVec3) {
    place_player(server, placer, to);
    let player = placer.player;
    let (_, id) = server.ticks_all_to(2, move |world| {
        take_captured(world);
        world
            .get::<TeleportSync>(player)
            .and_then(|teleport| teleport.pending())
            .map(|pending| pending.id)
            .unwrap()
    });
    server.queue(
        placer.anchor,
        &ServerboundAcceptTeleportation {
            teleport_id: VarInt(id),
            position: to.into(),
            look: Look::default(),
        },
    );
    ticks(server, 2);
}

fn held_stack(world: &mut World, player: Entity) -> Option<Entity> {
    world.get::<Slots>(player).unwrap().get(0)
}

pub(super) fn set_held(server: &PlayServer, placer: &Placer, held: impl Bundle) {
    let player = placer.player;
    server.at_tick_start(move |world| {
        let stack = held_stack(world, player).unwrap();
        world.entity_mut(stack).insert(held);
    });
}

fn survive_with(server: &PlayServer, placer: &Placer, held: impl Bundle) {
    let player = placer.player;
    server.at_tick_start(move |world| {
        world.get_mut::<PlayerGameMode>(player).unwrap().0 = GameMode::Survival;
    });
    set_held(server, placer, held);
}

pub(super) fn use_on(pos: BlockPos, face: Direction, sequence: i32) -> ServerboundUseItemOn {
    let cursor = Vec3::splat(0.5) + face.normal().as_vec3() * 0.5;
    ServerboundUseItemOn {
        hand: Hand::Main,
        block_pos: pos,
        face,
        cursor_x: cursor.x,
        cursor_y: cursor.y,
        cursor_z: cursor.z,
        inside_block: false,
        world_border_hit: false,
        sequence: VarInt(sequence),
    }
}

fn describe(payload: &PacketPayload) -> Option<String> {
    match payload {
        PacketPayload::BlockUpdate(update) => Some(format!(
            "block_update {} {}",
            update.block_pos.y, update.block_state_id.0
        )),
        PacketPayload::SystemChat { overlay, .. } => {
            let text = chats(std::slice::from_ref(payload)).pop()?;
            let TextContent::Translate { translate, .. } = &text.content else {
                return None;
            };
            Some(format!("system_chat {translate} overlay {overlay}"))
        }
        _ => None,
    }
}

struct Answer {
    placer: Vec<String>,
    watcher: Vec<String>,
}

fn send(server: &mut PlayServer, placer: &Placer, packet: &ServerboundUseItemOn) -> Answer {
    server.queue(placer.anchor, packet);
    let out = ticks(server, 2);
    let placer_gets = |out: &Out| match out {
        Out::Packet(packet) if matches!(packet.target, PacketTarget::SinglePlayer(target) if target == placer.session) => {
            describe(&packet.data)
        }
        Out::Change(change) if hears(placer.session, change) => describe(&change.payload),
        Out::Ack(ack) if ack.session == placer.session => Some(format!("ack {}", ack.sequence)),
        _ => None,
    };
    let watcher_gets = |out: &Out| match out {
        Out::Change(change) if hears(WATCHER, change) => describe(&change.payload),
        _ => None,
    };
    Answer {
        placer: out.iter().filter_map(placer_gets).collect(),
        watcher: out.iter().filter_map(watcher_gets).collect(),
    }
}

pub(super) fn on_the_ground(_: &DimensionTypeConfig) -> BlockPos {
    BlockPos::new(10, 64, 8)
}

fn at_the_top(config: &DimensionTypeConfig) -> BlockPos {
    BlockPos::new(10, config.min_y + config.height as i32 - 1, 8)
}

#[test]
fn plc_prt_001_a_door_across_sections_uses_one_item_only_when_both_parts_fit() {
    use super::block_break::part_state;
    use super::block_support::block_at;
    for blocked in [true, false] {
        let (mut server, placer, ground) = placer_in(placing_app_with(test_item_table()), |_| {
            BlockPos::new(10, 62, 8)
        });
        let lower = ground + IVec3::Y;
        let upper = lower + IVec3::Y;
        let dimension = placer.dimension;
        server.at_tick_start(move |world| add_section(world, dimension, upper));
        let stone = stone();
        if blocked {
            server.at_tick_start(move |world| {
                write_block(world, upper, stone, BlockUpdateFlags::ALL);
            });
            ticks(&mut server, 2);
        }
        survive_with(
            &server,
            &placer,
            (Kind(Item::OakDoor.id().number()), Count::new(2).unwrap()),
        );
        let player = placer.player;
        let (_, stack) = server.ticks_all_to(1, move |world| held_stack(world, player).unwrap());
        send(&mut server, &placer, &use_on(ground, Direction::Up, 1));
        let door = |half| part_state("minecraft:oak_door", &[("half", half), ("facing", "south")]);
        let expected = if blocked {
            [BlockStateId::AIR, stone]
        } else {
            [door("lower"), door("upper")]
        };
        assert_eq!(
            [lower, upper].map(|pos| block_at(&mut server, dimension, pos)),
            expected
        );
        let (_, count) = server.ticks_all_to(1, move |world| world.get::<Count>(stack).copied());
        assert_eq!(count, Count::new(if blocked { 2 } else { 1 }));
    }
}

#[test]
fn a_write_reaches_the_holders_only_when_its_flags_name_the_clients() {
    let cases = [
        (BlockUpdateFlags::CLIENTS, ColumnAudience::Everyone),
        (BlockUpdateFlags::empty(), ColumnAudience::Newcomers),
    ];
    for (flags, audience) in cases {
        let (mut server, _, ground) = placer_beside(|_| BlockPos::new(8, 64, 8));
        server.at_tick_start(move |world| {
            write_block(world, ground, BlockStateId::AIR, flags);
        });
        let heard: Vec<ColumnAudience> = ticks(&mut server, 2)
            .iter()
            .filter_map(|out| match out {
                Out::Change(change) if matches!(change.payload, PacketPayload::BlockUpdate(_)) => {
                    Some(change.audience)
                }
                _ => None,
            })
            .collect();
        assert_eq!(heard, [audience], "{flags:?}");
    }
}

fn plc_pla_001_a_creative_placer_gets_the_refresh_the_new_state_and_then_the_ack() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone().number();

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 7));

    assert_eq!(
        answer.placer,
        [
            format!("block_update 64 {stone}"),
            format!("block_update 65 {stone}"),
            format!("block_update 65 {stone}"),
            "ack 7".to_owned(),
        ]
    );
    assert_eq!(answer.watcher, [format!("block_update 65 {stone}")]);
}

fn plc_hgt_001_a_click_above_the_height_limit_gets_the_message_and_then_the_ack() {
    let (mut server, placer, ground) = placer_beside(at_the_top);
    let above = ground + IVec3::Y;

    let answer = send(&mut server, &placer, &use_on(above, Direction::Up, 3));

    assert_eq!(
        answer.placer,
        ["system_chat build.tooHigh overlay true", "ack 3"]
    );
    assert_eq!(answer.watcher, Vec::<String>::new());
}

fn plc_hgt_002_stone_at_the_top_refreshes_with_void_air_above_it() {
    let (mut server, placer, ground) = placer_beside(at_the_top);
    let stone = stone().number();
    let void_air = standalone_corpus()
        .0
        .default_state("minecraft:void_air")
        .unwrap()
        .number();

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 4));

    assert_eq!(
        answer.placer,
        [
            "system_chat build.tooHigh overlay true".to_owned(),
            format!("block_update {} {stone}", ground.y),
            format!("block_update {} {void_air}", ground.y + 1),
            "ack 4".to_owned(),
        ]
    );
    assert_eq!(answer.watcher, Vec::<String>::new());
}

fn assert_refused_with_a_refresh(answer: &Answer, stone: u16, sequence: i32) {
    assert_eq!(
        answer.placer,
        [
            format!("block_update 64 {stone}"),
            "block_update 65 0".to_owned(),
            format!("ack {sequence}"),
        ]
    );
    assert_eq!(answer.watcher, Vec::<String>::new());
}

fn plc_ent_002_the_placer_blocks_a_block_in_its_own_box() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone().number();
    move_to(
        &mut server,
        &placer,
        (ground + IVec3::Y).as_dvec3() + DVec3::new(0.5, 0.0, 0.5),
    );

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 9));

    assert_refused_with_a_refresh(&answer, stone, 9);
}

fn plc_ent_001_a_mob_blocks_a_block_only_while_it_has_the_marker() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone().number();
    let pig = server.at_tick_start(move |world| {
        let pig = world
            .commands()
            .spawn((
                Mob,
                EntityType::Pig,
                EntityUuid::from_u128(2),
                Transform {
                    translation: (ground + IVec3::Y).as_dvec3() + DVec3::new(0.5, 0.0, 0.5),
                    ..Transform::IDENTITY
                },
                NoAi(true),
                OnGround(true),
            ))
            .id();
        world.flush();
        pig
    });
    ticks(&mut server, 2);

    let refused = send(&mut server, &placer, &use_on(ground, Direction::Up, 13));
    assert_refused_with_a_refresh(&refused, stone, 13);

    let pig = pig.take().unwrap();
    server.at_tick_start(move |world| {
        world.entity_mut(pig).remove::<BlocksPlacement>();
    });
    let placed = send(&mut server, &placer, &use_on(ground, Direction::Up, 14));
    assert_eq!(placed.watcher, [format!("block_update 65 {stone}")]);
}

fn plc_tel_001_an_open_teleport_refuses_with_a_refresh() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone().number();
    place_player(
        &server,
        &placer,
        ground.as_dvec3() + DVec3::new(0.5, 0.0, -2.5),
    );
    ticks(&mut server, 2);

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 11));

    assert_refused_with_a_refresh(&answer, stone, 11);
}

fn plc_tck_005_a_place_that_no_block_rules_write_is_answered_as_refused() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone().number();
    server.at_tick_start(|world| {
        world.remove_resource::<Baked<BlockRules<SupportAndConnections>>>();
    });

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 5));

    assert_refused_with_a_refresh(&answer, stone, 5);
}

fn plc_inv_006_a_survival_placer_spends_its_last_block_once() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    let stone = stone().number();
    survive_with(&server, &placer, Count::new(1).unwrap());
    let above = ground + IVec3::Y;
    server.queue(placer.anchor, &use_on(ground, Direction::Up, 1));

    let answer = send(&mut server, &placer, &use_on(above, Direction::Up, 2));

    assert_eq!(
        answer.watcher,
        [format!("block_update 65 {stone}")],
        "only the first request places"
    );
    let player = placer.player;
    let (_, held) = server.ticks_all_to(1, move |world| held_stack(world, player));
    assert_eq!(held, None);
}

fn plc_tck_007_two_placements_refused_at_their_turn_return_both_items_to_the_hand_slot() {
    let (mut server, placer, ground) = placer_beside(on_the_ground);
    survive_with(&server, &placer, Count::new(2).unwrap());
    move_to(
        &mut server,
        &placer,
        (ground + IVec3::Y).as_dvec3() + DVec3::new(0.5, 0.0, 0.5),
    );
    server.queue(placer.anchor, &use_on(ground, Direction::Up, 1));

    send(&mut server, &placer, &use_on(ground, Direction::Up, 2));

    let player = placer.player;
    let (_, count) = server.ticks_all_to(1, move |world| {
        let held = held_stack(world, player).expect("the hand slot holds the returned items");
        world.get::<Count>(held).copied()
    });
    assert_eq!(count, Count::new(2));
}

fn plc_sup_001_a_poppy_is_placed_only_where_it_can_stay() {
    let (mut server, placer, ground) =
        placer_in(placing_app_with(test_item_table()), on_the_ground);
    let stone = stone().number();
    let blocks = &standalone_corpus().0;
    let dirt = blocks.default_state("minecraft:dirt").unwrap();
    let poppy = blocks.default_state("minecraft:poppy").unwrap().number();
    set_held(&server, &placer, Kind(Item::Poppy.id().number()));

    let refused = send(&mut server, &placer, &use_on(ground, Direction::Up, 3));
    assert_refused_with_a_refresh(&refused, stone, 3);

    server.at_tick_start(move |world| {
        write_block(world, ground, dirt, BlockUpdateFlags::all());
    });
    ticks(&mut server, 2);
    let placed = send(&mut server, &placer, &use_on(ground, Direction::Up, 4));
    assert_eq!(placed.watcher, [format!("block_update 65 {poppy}")]);
}

fn plc_rep_001_a_server_without_the_placement_plugin_places_nothing() {
    let mut app = host_app::make_host_app();
    app.insert_resource(stone_items());
    app.add_plugins((
        VanillaBlocksPlugin,
        VanillaEntityPhysicsPlugin,
        VanillaItemEntityPlugin,
    ));
    let (mut server, placer, ground) = placer_in(app, on_the_ground);
    let dimension = placer.dimension;
    let above = ground.offset(0, 1, 0);

    let answer = send(&mut server, &placer, &use_on(ground, Direction::Up, 1));

    assert!(answer.watcher.is_empty());
    let air = super::block_support::block_at(&mut server, dimension, above);
    assert_eq!(air, BlockStateId::AIR);
}

#[test]
fn placement_answers() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        plc_pla_001_a_creative_placer_gets_the_refresh_the_new_state_and_then_the_ack,
    );
    run_case(
        &mut failed,
        plc_hgt_001_a_click_above_the_height_limit_gets_the_message_and_then_the_ack,
    );
    run_case(
        &mut failed,
        plc_hgt_002_stone_at_the_top_refreshes_with_void_air_above_it,
    );
    run_case(
        &mut failed,
        plc_ent_002_the_placer_blocks_a_block_in_its_own_box,
    );
    run_case(
        &mut failed,
        plc_tel_001_an_open_teleport_refuses_with_a_refresh,
    );
    run_case(
        &mut failed,
        plc_ent_001_a_mob_blocks_a_block_only_while_it_has_the_marker,
    );
    run_case(
        &mut failed,
        plc_tck_005_a_place_that_no_block_rules_write_is_answered_as_refused,
    );
    run_case(
        &mut failed,
        plc_inv_006_a_survival_placer_spends_its_last_block_once,
    );
    run_case(
        &mut failed,
        plc_tck_007_two_placements_refused_at_their_turn_return_both_items_to_the_hand_slot,
    );
    run_case(
        &mut failed,
        plc_sup_001_a_poppy_is_placed_only_where_it_can_stay,
    );
    run_case(
        &mut failed,
        plc_rep_001_a_server_without_the_placement_plugin_places_nothing,
    );
    rows_hold(failed);
}
