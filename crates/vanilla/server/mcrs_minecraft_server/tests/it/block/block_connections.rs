use bevy_app::App;
use bevy_ecs::entity::Entity;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_behaviour::WriteKind;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_block::{BlockCommandsExt, BlockTurn};
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_registries::install_registries;
use mcrs_minecraft_engine_section::SectionIndex;
use mcrs_minecraft_engine_slots::Slots;
use mcrs_minecraft_item::Text;
use mcrs_minecraft_item_key::item_keys::Item;
use mcrs_minecraft_item_stack::Kind;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_registry_fixtures::{test_item_table, test_registries_with};
use mcrs_minecraft_registry_load::RegistryAdditions;
use mcrs_minecraft_simulation::CellWrite;
use mcrs_voxel::{BlockPos, BlockStateId, SectionPos};

use super::block_place::{Placer, on_the_ground, placer_in, use_on};
use super::block_support::{KEEP_SHAPE, P, World, block_at};
use crate::host_app::PlayServer;
use crate::support::{
    failed, loot_registries, placing_app_with, rows_hold, run_case, standalone_corpus, ticks,
    write_block,
};

fn fence_placer(
    ground: impl Fn(&DimensionTypeConfig) -> BlockPos,
) -> (PlayServer, Placer, BlockPos, Entity) {
    fence_placer_in(placing_app_with(test_item_table()), ground)
}

fn fence_placer_in(
    app: App,
    ground: impl Fn(&DimensionTypeConfig) -> BlockPos,
) -> (PlayServer, Placer, BlockPos, Entity) {
    let (mut server, placer, ground) = placer_in(app, ground);
    let world = server.world();
    let dimension = world.get::<InDimension>(placer.player).unwrap().0;
    let stack = world.get::<Slots>(placer.player).unwrap().get(0).unwrap();
    world
        .entity_mut(stack)
        .insert(Kind(Item::OakFence.id().number()));
    (server, placer, ground, dimension)
}

fn block_connections_update_fences_panes_walls_and_gates_on_neighbour_changes() {
    let mut world = World::new();
    let stone = world.state("minecraft:stone", &[]);
    let leaves = world.state("minecraft:oak_leaves", &[]);
    let fence = world.state("minecraft:oak_fence", &[]);
    let fence_east = world.state("minecraft:oak_fence", &[("east", "true")]);
    let pane = world.state("minecraft:glass_pane", &[]);
    let pane_east = world.state("minecraft:glass_pane", &[("east", "true")]);
    let bars = world.state("minecraft:iron_bars", &[]);
    let east = P + Direction::East.normal();
    let west = P + Direction::West.normal();
    let up = P + Direction::Up.normal();

    world.set(P, fence, BlockUpdateFlags::ALL);
    world.set(east, stone, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), fence_east);

    world.set(east, BlockStateId::AIR, KEEP_SHAPE);
    assert_eq!(world.block_at(P), fence_east);

    world.set(east, stone, BlockUpdateFlags::ALL);
    world.set(east, leaves, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), fence);

    world.set(P, pane, BlockUpdateFlags::ALL);
    world.set(east, bars, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), pane_east);

    world.set(east, BlockStateId::AIR, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), pane);

    let wall = world.state("minecraft:cobblestone_wall", &[]);
    let wall_low = world.state(
        "minecraft:cobblestone_wall",
        &[("east", "low"), ("west", "low"), ("up", "false")],
    );
    let wall_tall = world.state(
        "minecraft:cobblestone_wall",
        &[("east", "tall"), ("west", "tall"), ("up", "false")],
    );
    world.set(P, wall, BlockUpdateFlags::ALL);
    world.set(west, wall, BlockUpdateFlags::ALL);
    world.set(east, wall, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), wall_low);

    world.set(up, stone, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), wall_tall);

    world.set(up, BlockStateId::AIR, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), wall_low);

    let gate = world.state("minecraft:oak_fence_gate", &[("facing", "north")]);
    let gate_in_wall = world.state(
        "minecraft:oak_fence_gate",
        &[("facing", "north"), ("in_wall", "true")],
    );
    world.set(P, gate, BlockUpdateFlags::ALL);
    world.set(east, wall, BlockUpdateFlags::ALL);
    world.set(west, BlockStateId::AIR, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), gate_in_wall);

    world.set(east, BlockStateId::AIR, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), gate);
}

fn wall_above_honey_block_and_e8_stacked_wall_with_post() {
    let mut world = World::new();
    let wall = world.state("minecraft:cobblestone_wall", &[]);
    let honey = world.state("minecraft:honey_block", &[]);
    let torch = world.state("minecraft:torch", &[]);
    let wall_tall = world.state(
        "minecraft:cobblestone_wall",
        &[("east", "tall"), ("west", "tall"), ("up", "false")],
    );
    let wall_tall_post = world.state(
        "minecraft:cobblestone_wall",
        &[("east", "tall"), ("west", "tall"), ("up", "true")],
    );
    let east = P + Direction::East.normal();
    let west = P + Direction::West.normal();
    let up = P + Direction::Up.normal();

    world.set(P, wall, BlockUpdateFlags::ALL);
    world.set(west, wall, BlockUpdateFlags::ALL);
    world.set(east, wall, BlockUpdateFlags::ALL);

    world.set(up, honey, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), wall_tall);

    world.set(up, wall, BlockUpdateFlags::ALL);
    world.set(up + Direction::West.normal(), wall, BlockUpdateFlags::ALL);
    world.set(up + Direction::East.normal(), wall, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(P), wall_tall);

    let upper_post = world.state(
        "minecraft:cobblestone_wall",
        &[("east", "low"), ("west", "low"), ("up", "true")],
    );
    world.set(up + Direction::Up.normal(), torch, BlockUpdateFlags::ALL);
    assert_eq!(world.block_at(up), upper_post);
    assert_eq!(world.block_at(P), wall_tall_post);
}

fn nether_fences_are_wooden(additions: &mut RegistryAdditions) {
    additions.files.insert(
        "nether_fences",
        "data/minecraft/tags/block/wooden_fences.json",
        r#"{"values":["minecraft:nether_brick_fence"]}"#,
    );
    additions.embedded_packs.push("nether_fences".to_owned());
}

fn con_data_002_a_block_tag_of_a_pack_present_at_start_changes_the_fence_connections() {
    for (registries, connects) in [
        (test_registries_with(nether_fences_are_wooden), true),
        (loot_registries().clone(), false),
    ] {
        let mut app = placing_app_with(test_item_table());
        let (blocks, items) = standalone_corpus();
        install_registries(app.world_mut(), registries, blocks.clone(), items.clone()).unwrap();
        let (mut server, placer, ground, dimension) = fence_placer_in(app, on_the_ground);
        let blocks = server.world().resource::<Blocks>();
        let nether_fence = blocks
            .default_state("minecraft:nether_brick_fence")
            .unwrap();
        let entry = blocks.block("minecraft:oak_fence").unwrap();
        let fence = entry
            .with_text(
                entry.default_state_id,
                "east",
                if connects { "true" } else { "false" },
            )
            .unwrap();
        let target = ground + Direction::Up.normal();
        let east = target + Direction::East.normal();
        write_block(&mut server, dimension, east, nether_fence, KEEP_SHAPE);
        ticks(&mut server, 2);
        server.queue(placer.anchor, &use_on(east, Direction::West, 1));
        ticks(&mut server, 2);
        assert_eq!(block_at(&mut server, dimension, target), fence);
    }
}

fn plc_tck_002_a_fence_placed_beside_snow_whose_support_breaks_in_the_same_tick_has_no_connection()
{
    let (mut server, placer, ground, dimension) = fence_placer(on_the_ground);
    let blocks = server.world().resource::<Blocks>();
    let stone = blocks.default_state("minecraft:stone").unwrap();
    let fence = blocks.default_state("minecraft:oak_fence").unwrap();
    let snow_entry = blocks.block("minecraft:snow").unwrap();
    let snow = snow_entry
        .with_text(snow_entry.default_state_id, "layers", "8")
        .unwrap();
    let target = ground + Direction::Up.normal();
    let support = ground + Direction::East.normal();
    write_block(&mut server, dimension, support, stone, KEEP_SHAPE);
    write_block(
        &mut server,
        dimension,
        support + Direction::Up.normal(),
        snow,
        KEEP_SHAPE,
    );
    ticks(&mut server, 2);

    let world = server.world();
    let removal = CellWrite {
        pos: support,
        state: BlockStateId::AIR,
        kind: WriteKind::Set,
        flags: BlockUpdateFlags::ALL,
    };
    world
        .commands()
        .apply_blocks(BlockTurn::Write(vec![removal]));
    world.flush();
    server.queue(placer.anchor, &use_on(ground, Direction::Up, 1));
    ticks(&mut server, 1);

    assert_eq!(
        block_at(&mut server, dimension, support + Direction::Up.normal()),
        BlockStateId::AIR
    );
    assert_eq!(block_at(&mut server, dimension, target), fence);
}

fn block_place_rejects_fence_next_to_an_unloaded_horizontal_neighbour() {
    let (mut server, placer, ground, dimension) =
        fence_placer(|cfg| BlockPos::new(15, cfg.min_y + 1, 8));
    let target = ground + Direction::Up.normal();
    let east = target + Direction::East.normal();
    for loaded_dir in [Direction::North, Direction::South, Direction::West] {
        assert!(
            server
                .world()
                .get::<SectionIndex>(dimension)
                .unwrap()
                .blocks(SectionPos::from(target + loaded_dir.normal()))
                .is_some(),
            "{loaded_dir:?} neighbour section must be loaded"
        );
    }
    assert!(
        server
            .world()
            .get::<SectionIndex>(dimension)
            .unwrap()
            .blocks(SectionPos::from(east))
            .is_none(),
        "east neighbour section must be unloaded"
    );
    server.queue(placer.anchor, &use_on(ground, Direction::Up, 1));
    ticks(&mut server, 2);
    let actual = block_at(&mut server, dimension, target);
    assert_eq!(actual, BlockStateId::AIR);

    let loaded_ground = BlockPos::new(14, ground.y, 8);
    let loaded_target = loaded_ground + Direction::Up.normal();
    let loaded_east = loaded_target + Direction::East.normal();
    let blocks = server.world().resource::<Blocks>();
    let stone = blocks.default_state("minecraft:stone").unwrap();
    let fence = blocks.default_state("minecraft:oak_fence").unwrap();
    write_block(&mut server, dimension, loaded_ground, stone, KEEP_SHAPE);
    ticks(&mut server, 2);
    assert!(
        server
            .world()
            .get::<SectionIndex>(dimension)
            .unwrap()
            .blocks(SectionPos::from(loaded_east))
            .is_some(),
        "east neighbour section must be loaded for the positive control"
    );
    server.queue(placer.anchor, &use_on(loaded_ground, Direction::Up, 2));
    ticks(&mut server, 2);
    let placed = block_at(&mut server, dimension, loaded_target);
    assert_eq!(placed, fence);
}

fn a_plain_write_into_an_unloaded_section_does_not_make_it_readable_to_a_placement_in_the_same_tick()
 {
    let (mut server, placer, ground, dimension) =
        fence_placer(|cfg| BlockPos::new(15, cfg.min_y + 1, 8));
    let target = ground + Direction::Up.normal();
    let east = target + Direction::East.normal();
    let stone = server
        .world()
        .resource::<Blocks>()
        .default_state("minecraft:stone")
        .unwrap();
    write_block(&mut server, dimension, east, stone, KEEP_SHAPE);
    server.queue(placer.anchor, &use_on(ground, Direction::Up, 1));
    ticks(&mut server, 2);
    assert_eq!(block_at(&mut server, dimension, target), BlockStateId::AIR);
}

fn a_placement_reads_the_break_of_the_same_tick() {
    let (mut server, placer, ground, dimension) = fence_placer(on_the_ground);
    let blocks = server.world().resource::<Blocks>();
    let stone = blocks.default_state("minecraft:stone").unwrap();
    let fence = blocks.default_state("minecraft:oak_fence").unwrap();
    let target = ground + Direction::Up.normal();
    let east = target + Direction::East.normal();
    write_block(&mut server, dimension, east, stone, KEEP_SHAPE);
    ticks(&mut server, 2);
    server.queue(
        placer.anchor,
        &ServerboundPlayerAction {
            action: PlayerAction::StartDestroyBlock,
            pos: east,
            direction: Direction::Up,
            sequence: VarInt(1),
        },
    );
    server.queue(placer.anchor, &use_on(ground, Direction::Up, 2));
    ticks(&mut server, 2);
    assert_eq!(block_at(&mut server, dimension, east), BlockStateId::AIR);
    assert_eq!(block_at(&mut server, dimension, target), fence);
}

fn con_run_001_a_fill_keeps_the_listed_side_and_calculates_the_others() {
    let mut world = World::with_commands();
    let stone = world.state("minecraft:stone", &[]);
    let east = P + Direction::East.normal();
    let west = P + Direction::West.normal();
    world.set(east, stone, BlockUpdateFlags::ALL);
    world.set(west, stone, BlockUpdateFlags::ALL);

    let replies = world.command("fill 10 64 8 10 64 8 minecraft:cobblestone_wall[east=none]");
    assert_eq!(replies, 1, "the command answers once");

    let wall = world.state(
        "minecraft:cobblestone_wall",
        &[("east", "none"), ("west", "low"), ("up", "false")],
    );
    assert_eq!(world.block_at(P), wall);
}

fn connected(world: &mut World, pos: BlockPos, side: &str) -> bool {
    let state = world.block_at(pos);
    world.state("minecraft:oak_fence", &[(side, "true")]) == state
}

fn two_unconnected_fences(world: &mut World) -> BlockPos {
    let fence = world.state("minecraft:oak_fence", &[]);
    let east = P + Direction::East.normal();
    world.set(P, fence, KEEP_SHAPE);
    world.set(east, fence, KEEP_SHAPE);
    east
}

fn success(count: i32) -> Text<Named> {
    Text::translate_args("commands.fill.success", vec![count.into()])
}

fn cmd_fill_004_a_fill_over_two_fences_connects_both_and_counts_one() {
    let mut world = World::with_commands();
    let east = two_unconnected_fences(&mut world);
    let line = "fill 10 64 8 11 64 8 minecraft:oak_fence";
    assert_eq!(world.command_replies(line), [success(1)]);
    assert!(connected(&mut world, P, "east"));
    assert!(connected(&mut world, east, "west"));

    assert_eq!(
        world.command_replies(line),
        [failed("commands.fill.failed")]
    );
}

fn cmd_fill_007_a_strict_fill_over_air_counts_each_position_and_connects_nothing() {
    let mut world = World::with_commands();
    let east = P + Direction::East.normal();
    let fence = world.state("minecraft:oak_fence", &[]);

    let line = "fill 10 64 8 11 64 8 minecraft:oak_fence strict";
    assert_eq!(world.command_replies(line), [success(2)]);
    assert_eq!(world.block_at(P), fence);
    assert_eq!(world.block_at(east), fence);

    assert_eq!(
        world.command_replies(line),
        [failed("commands.fill.failed")]
    );
}

fn cmd_fill_004_a_fill_over_air_connects_the_fences_and_counts_each_position() {
    let mut world = World::with_commands();
    let east = P + Direction::East.normal();
    assert_eq!(
        world.command_replies("fill 10 64 8 11 64 8 minecraft:oak_fence"),
        [success(2)]
    );
    assert!(connected(&mut world, P, "east"));
    assert!(connected(&mut world, east, "west"));
}

#[test]
fn connections_on_place_and_change() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        block_connections_update_fences_panes_walls_and_gates_on_neighbour_changes,
    );
    run_case(
        &mut failed,
        wall_above_honey_block_and_e8_stacked_wall_with_post,
    );
    run_case(
        &mut failed,
        con_data_002_a_block_tag_of_a_pack_present_at_start_changes_the_fence_connections,
    );
    run_case(&mut failed, plc_tck_002_a_fence_placed_beside_snow_whose_support_breaks_in_the_same_tick_has_no_connection);
    run_case(
        &mut failed,
        block_place_rejects_fence_next_to_an_unloaded_horizontal_neighbour,
    );
    run_case(&mut failed, a_plain_write_into_an_unloaded_section_does_not_make_it_readable_to_a_placement_in_the_same_tick);
    run_case(&mut failed, a_placement_reads_the_break_of_the_same_tick);
    rows_hold(failed);
}

#[test]
fn fill_connections() {
    let mut failed = Vec::new();
    run_case(
        &mut failed,
        con_run_001_a_fill_keeps_the_listed_side_and_calculates_the_others,
    );
    run_case(
        &mut failed,
        cmd_fill_004_a_fill_over_two_fences_connects_both_and_counts_one,
    );
    run_case(
        &mut failed,
        cmd_fill_004_a_fill_over_air_connects_the_fences_and_counts_each_position,
    );
    run_case(
        &mut failed,
        cmd_fill_007_a_strict_fill_over_air_counts_each_position_and_connects_nothing,
    );
    rows_hold(failed);
}
