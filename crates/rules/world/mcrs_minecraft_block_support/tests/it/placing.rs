use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_behaviour::{
    BlockBehaviour, PlaceRequest, PlacedCell, Placement, WorldKinds, WriteRefusal,
};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_support::{BlockConnections, BlockPlacing, Spot, SupportAndConnections};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_registry_fixtures::test_registries_with;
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

fn plc_prt_004_support_and_005_hinge() {
    assert_eq!(
        placed("tall_grass", up(0.0)),
        Err(WriteRefusal::Unsupported)
    );
    let target = P + Direction::Up.normal();
    let request = PlaceRequest {
        clicked: P,
        face: Direction::Up,
        cursor: [0.5, 1.0, 0.2],
        yaw: 90.0,
        pitch: 0.0,
        sneaking: false,
        held: state("oak_door", &[]),
    };
    for wet in [target, target + Direction::Up.normal()] {
        let plant = PlaceRequest {
            held: state("small_dripleaf", &[]),
            ..request
        };
        let placement = BlockBehaviour::<WorldKinds>::place(&RULES.1, &plant, |pos| {
            Ok(if pos == P {
                state("clay", &[])
            } else if pos == wet {
                state("water", &[])
            } else {
                BlockStateId::AIR
            })
        })
        .unwrap();
        let PlacedCell {
            pos: upper,
            state: top,
        } = placement.additional.unwrap();
        for (pos, part) in [(target, placement.state), (upper, top)] {
            let entry = blocks().owner(part).unwrap();
            let water = if pos == wet { "true" } else { "false" };
            assert_eq!(entry.with_text(part, "waterlogged", water), Some(part));
        }
    }
    for (beside, hinge) in [("air", "right"), ("stone", "left"), ("oak_door", "right")] {
        let result = BlockBehaviour::<WorldKinds>::place(&RULES.1, &request, |pos| {
            Ok(if pos == P {
                state("stone", &[])
            } else if pos == target + Direction::South.normal() {
                state(beside, &[])
            } else {
                BlockStateId::AIR
            })
        });
        let part = |half| {
            state(
                "oak_door",
                &[("half", half), ("facing", "west"), ("hinge", hinge)],
            )
        };
        assert_eq!(
            result,
            Ok(Placement {
                target,
                state: part("lower"),
                additional: Some(PlacedCell {
                    pos: target + Direction::Up.normal(),
                    state: part("upper")
                })
            }),
            "{beside}"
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
    plc_prt_004_support_and_005_hinge();
    plc_tgt_002_the_replaceable_blocks_of_result_r13();
}

#[test]
fn plc_prt_005_rotating_the_click_rotates_both_door_halves() {
    let target = P + Direction::Up.normal();
    for (yaw, facing, right_x, right_z) in [
        (0.0, "south", 0.25, 0.5),
        (90.0, "west", 0.5, 0.25),
        (180.0, "north", 0.75, 0.5),
        (-90.0, "east", 0.5, 0.75),
    ] {
        for (x, z, hinge) in [
            (right_x, right_z, "right"),
            (1.0 - right_x, 1.0 - right_z, "left"),
        ] {
            let request = PlaceRequest {
                clicked: P,
                face: Direction::Up,
                cursor: [x, 1.0, z],
                yaw,
                pitch: 0.0,
                sneaking: false,
                held: state("oak_door", &[]),
            };
            let result = BlockBehaviour::<WorldKinds>::place(&RULES.1, &request, |pos| {
                Ok(if pos == P {
                    state("stone", &[])
                } else {
                    BlockStateId::AIR
                })
            });
            let door = |half| {
                state(
                    "oak_door",
                    &[("facing", facing), ("hinge", hinge), ("half", half)],
                )
            };
            assert_eq!(
                result,
                Ok(Placement {
                    target,
                    state: door("lower"),
                    additional: Some(PlacedCell {
                        pos: target + Direction::Up.normal(),
                        state: door("upper")
                    })
                })
            );
        }
    }
}

#[test]
fn plc_prt_005_side_face_cursor_and_door_balance() {
    let target = P + Direction::Up.normal();
    let right = target + Direction::East.normal();
    let left = target + Direction::West.normal();
    let upper_right = right + Direction::Up.normal();
    for (clicked, face, cursor, neighbours) in [
        (
            right,
            Direction::West,
            [0.0, 0.25, 0.5],
            [(right, state("oak_slab", &[])); 3],
        ),
        (
            P,
            Direction::Up,
            [0.25, 1.0, 0.5],
            [
                (right, state("oak_door", &[("half", "lower")])),
                (upper_right, state("stone", &[])),
                (left, BlockStateId::AIR),
            ],
        ),
    ] {
        let request = PlaceRequest {
            clicked,
            face,
            cursor,
            yaw: 180.0,
            pitch: 0.0,
            sneaking: false,
            held: state("oak_door", &[]),
        };
        let placement = BlockBehaviour::<WorldKinds>::place(&RULES.1, &request, |pos| {
            Ok(if pos == P {
                state("stone", &[])
            } else {
                neighbours
                    .iter()
                    .find(|(at, _)| *at == pos)
                    .map_or(BlockStateId::AIR, |(_, state)| *state)
            })
        })
        .unwrap();
        let door = |half| {
            state(
                "oak_door",
                &[("half", half), ("facing", "north"), ("hinge", "right")],
            )
        };
        assert_eq!(
            placement,
            Placement {
                target,
                state: door("lower"),
                additional: Some(PlacedCell {
                    pos: target + Direction::Up.normal(),
                    state: door("upper"),
                })
            }
        );
    }
}

#[test]
fn chp_plc_005_the_read_positions_do_not_depend_on_a_result() {
    let east = P + Direction::East.normal();
    let west = P + Direction::West.normal();
    let chest = state("chest", &[]);
    for (face, sneaking, expected) in [
        (Direction::Up, false, &[P, east, west][..]),
        (Direction::West, false, &[P, east, west]),
        (Direction::West, true, &[P, east]),
        (Direction::East, true, &[P, west]),
        (Direction::Up, true, &[P]),
        (Direction::Down, true, &[P]),
    ] {
        for found in [BlockStateId::AIR, chest] {
            let request = PlaceRequest {
                clicked: P,
                face,
                cursor: [0.5, 0.5, 0.5],
                yaw: 0.0,
                pitch: 0.0,
                sneaking,
                held: chest,
            };
            let mut read = Vec::new();
            let placed = BlockBehaviour::<WorldKinds>::place(&RULES.1, &request, |pos| {
                read.push(pos);
                Ok(if pos == P { BlockStateId::AIR } else { found })
            });
            assert!(placed.is_ok(), "{face:?}: {placed:?}");
            read.sort_by_key(|pos| (pos.x, pos.y, pos.z));
            read.dedup();
            let mut expected = expected.to_vec();
            expected.sort_by_key(|pos| (pos.x, pos.y, pos.z));
            assert_eq!(read, expected, "{face:?}, sneak {sneaking}, {found:?}");
        }
    }
}

fn only_two_copper_chests() -> Registries {
    test_registries_with(|additions| {
        additions.files.insert(
            "two_copper_chests",
            "data/minecraft/tags/block/copper_chests.json",
            r#"{"replace":true,"values":["minecraft:waxed_copper_chest","minecraft:exposed_copper_chest"]}"#,
        );
        additions
            .embedded_packs
            .push("two_copper_chests".to_owned());
    })
}

#[test]
fn chp_plc_003_no_pair_when_the_merged_block_is_outside_the_tag() {
    let connections = BlockConnections::bake(blocks(), &only_two_copper_chests());
    let rules = SupportAndConnections {
        connections,
        ..RULES.1.clone()
    };
    let held = state("waxed_copper_chest", &[]);
    let exposed = state("exposed_copper_chest", &[]);
    let east = P + Direction::East.normal();
    let west = P + Direction::West.normal();
    for (at_west, kind) in [(held, "right"), (BlockStateId::AIR, "single")] {
        let request = PlaceRequest {
            clicked: P,
            face: Direction::Up,
            cursor: [0.5, 0.5, 0.5],
            yaw: 0.0,
            pitch: 0.0,
            sneaking: false,
            held,
        };
        let placed = BlockBehaviour::<WorldKinds>::place(&rules, &request, |pos| {
            Ok(match pos {
                pos if pos == east => exposed,
                pos if pos == west => at_west,
                _ => BlockStateId::AIR,
            })
        })
        .map(|placement| placement.state);
        assert_eq!(placed, Ok(state("waxed_copper_chest", &[("type", kind)])));
    }
}
