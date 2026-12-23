use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_behaviour::{BlockBehaviour, PlaceRequest, WorldKinds, WriteRefusal};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_support::{BlockPlacing, Spot};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_resource_id::Id;
use mcrs_voxel::{BlockPos, BlockStateId};

use crate::P;
use crate::connections::RULES;

fn blocks() -> &'static BlockDefinitions {
    RULES.0
}

fn block(name: &str) -> Id<Block> {
    let blocks = blocks();
    blocks
        .block_index(blocks.default_state(&format!("minecraft:{name}")).unwrap())
        .unwrap()
}

fn state(name: &str, values: &[(&str, &str)]) -> BlockStateId {
    let entry = blocks().block(&format!("minecraft:{name}")).unwrap();
    values
        .iter()
        .fold(entry.default_state_id, |state, (property, value)| {
            entry.with_text(state, property, value).unwrap()
        })
}

#[derive(Clone, Copy, Debug)]
struct Click {
    face: Direction,
    cursor_y: f32,
    yaw: f32,
    pitch: f32,
}

fn click(face: Direction, cursor_y: f32, yaw: f32, pitch: f32) -> Click {
    Click {
        face,
        cursor_y,
        yaw,
        pitch,
    }
}

fn up(yaw: f32) -> Click {
    click(Direction::Up, 1.0, yaw, 0.0)
}

fn place_into(
    name: &str,
    click: Click,
    replaced: BlockStateId,
) -> Result<BlockStateId, WriteRefusal> {
    let request = PlaceRequest {
        clicked: P,
        face: click.face,
        cursor: [0.5, click.cursor_y, 0.5],
        yaw: click.yaw,
        pitch: click.pitch,
        sneaking: false,
        held: blocks()
            .default_state(&format!("minecraft:{name}"))
            .unwrap(),
    };
    let stone = state("stone", &[]);
    let target: BlockPos = P + click.face.normal();
    let placement = BlockBehaviour::<WorldKinds>::place(&RULES.1, &request, |pos| {
        Ok(match pos {
            pos if pos == P => stone,
            pos if pos == target => replaced,
            _ => BlockStateId::AIR,
        })
    })?;
    assert_eq!(placement.target, target, "{name} {click:?}");
    Ok(placement.state)
}

fn placed(name: &str, click: Click) -> Result<BlockStateId, WriteRefusal> {
    place_into(name, click, BlockStateId::AIR)
}

fn plc_sta_the_placed_states_of_result_r36() {
    let west = |cursor_y| click(Direction::West, cursor_y, 0.0, 0.0);
    let pitched = |pitch| click(Direction::Up, 1.0, -90.0, pitch);
    let cases: &[(&str, Click, &[(&str, &str)])] = &[
        ("oak_slab", west(0.5), &[("type", "bottom")]),
        ("oak_slab", west(0.51), &[("type", "top")]),
        (
            "oak_slab",
            click(Direction::Down, 0.0, 0.0, 0.0),
            &[("type", "top")],
        ),
        ("oak_slab", up(0.0), &[("type", "bottom")]),
        (
            "oak_stairs",
            west(0.6),
            &[("half", "top"), ("facing", "south")],
        ),
        (
            "oak_stairs",
            up(180.0),
            &[("half", "bottom"), ("facing", "north")],
        ),
        ("oak_fence_gate", up(90.0), &[("facing", "west")]),
        ("furnace", up(0.0), &[("facing", "north")]),
        ("white_glazed_terracotta", up(-90.0), &[("facing", "west")]),
        ("anvil", up(0.0), &[("facing", "west")]),
        ("anvil", up(-90.0), &[("facing", "south")]),
        (
            "oak_log",
            click(Direction::North, 0.5, 0.0, 0.0),
            &[("axis", "z")],
        ),
        (
            "oak_log",
            click(Direction::East, 0.5, 0.0, 0.0),
            &[("axis", "x")],
        ),
        ("oak_log", up(0.0), &[("axis", "y")]),
        ("piston", pitched(-46.0), &[("facing", "down")]),
        ("piston", pitched(-44.0), &[("facing", "west")]),
        ("piston", pitched(46.0), &[("facing", "up")]),
        ("observer", pitched(-46.0), &[("facing", "up")]),
        ("observer", pitched(0.0), &[("facing", "east")]),
        (
            "end_rod",
            click(Direction::South, 0.5, 0.0, 0.0),
            &[("facing", "south")],
        ),
        ("hopper", up(0.0), &[("facing", "down")]),
        (
            "hopper",
            click(Direction::East, 0.5, 0.0, 0.0),
            &[("facing", "west")],
        ),
    ];
    for (name, click, values) in cases {
        assert_eq!(
            placed(name, *click),
            Ok(state(name, values)),
            "{name} {click:?}"
        );
    }
}

fn plc_sta_005_only_a_water_source_makes_the_placed_state_hold_water() {
    let in_water =
        |level: &str| place_into("oak_slab", up(0.0), state("water", &[("level", level)]));

    assert_eq!(
        in_water("0"),
        Ok(state("oak_slab", &[("waterlogged", "true")]))
    );
    assert_eq!(in_water("4"), Ok(state("oak_slab", &[])));
    assert_eq!(
        placed("conduit", up(0.0)),
        Ok(state("conduit", &[("waterlogged", "false")]))
    );
}

fn a_block_of_two_parts_is_not_placed_yet() {
    for name in ["oak_door", "red_bed", "tall_grass"] {
        assert_eq!(
            placed(name, up(0.0)),
            Err(WriteRefusal::NotPlaceable),
            "{name}"
        );
    }
}

fn plc_tgt_002_the_replaceable_blocks_of_result_r13() {
    let dirt = block("dirt");
    let cases: &[(BlockStateId, Id<Block>, Spot, bool)] = &[
        (BlockStateId::AIR, dirt, Spot::Clicked, true),
        (state("short_grass", &[]), dirt, Spot::Clicked, true),
        (state("water", &[("level", "4")]), dirt, Spot::Clicked, true),
        (state("lava", &[]), dirt, Spot::Clicked, true),
        (state("snow", &[("layers", "1")]), dirt, Spot::Clicked, true),
        (
            state("snow", &[("layers", "2")]),
            dirt,
            Spot::Adjacent,
            false,
        ),
        (state("light", &[]), dirt, Spot::Clicked, false),
        (state("light", &[]), dirt, Spot::Adjacent, true),
        (state("sculk_vein", &[]), dirt, Spot::Clicked, true),
        (state("dandelion", &[]), dirt, Spot::Clicked, false),
        (state("torch", &[]), dirt, Spot::Clicked, false),
        (state("stone", &[]), dirt, Spot::Adjacent, false),
        (state("fern", &[]), block("fern"), Spot::Clicked, false),
    ];
    let placing = BlockPlacing::bake(blocks());
    for (target, held, spot, expected) in cases {
        assert_eq!(
            placing.replaceable(*target, *held, *spot),
            *expected,
            "{target:?} {spot:?}"
        );
    }
}

#[test]
fn a_click_places_the_state_and_replaces_the_blocks_the_game_does() {
    plc_sta_the_placed_states_of_result_r36();
    plc_sta_005_only_a_water_source_makes_the_placed_state_hold_water();
    a_block_of_two_parts_is_not_placed_yet();
    plc_tgt_002_the_replaceable_blocks_of_result_r13();
}
