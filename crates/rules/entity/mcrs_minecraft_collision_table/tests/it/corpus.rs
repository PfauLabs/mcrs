use mcrs_minecraft_collision_shape::Axis;
use mcrs_minecraft_collision_shape::BlockFlags;
use mcrs_minecraft_collision_shape::BubbleColumnKind;
use mcrs_minecraft_collision_shape::FluidKind;
use mcrs_minecraft_collision_shape::InsideShape;
use mcrs_minecraft_collision_shape::ShapeClass;
use mcrs_voxel::BlockStateId;

use crate::common;

use common::definitions;
use common::table;

fn state(name: &str) -> BlockStateId {
    definitions().default_state(name).unwrap()
}

#[test]
fn every_corpus_coordinate_is_on_the_half_pixel_grid() {
    let definitions = definitions();
    let mut checked = 0;
    for id in definitions.states() {
        for bounds in definitions.shape(definitions.state(id).collision_shape) {
            for value in bounds
                .min
                .to_array()
                .into_iter()
                .chain(bounds.max.to_array())
            {
                assert_eq!(
                    (value * 32.0).fract(),
                    0.0,
                    "{value} is off the half-pixel grid"
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 90_000, "only {checked} coordinates");
}

#[test]
fn every_corpus_state_round_trips() {
    let definitions = definitions();
    let table = table();
    assert_eq!(table.len(), definitions.state_count());
    for id in definitions.states() {
        let boxes: Vec<[f64; 6]> = definitions
            .shape(definitions.state(id).collision_shape)
            .iter()
            .map(|bounds| {
                let [a, b, c] = bounds.min.to_array().map(f64::from);
                let [d, e, f] = bounds.max.to_array().map(f64::from);
                [a, b, c, d, e, f]
            })
            .collect();
        let class = table.state(id).class;
        let shape = match class {
            ShapeClass::Scaffolding { .. } | ShapeClass::PowderSnow => continue,
            ShapeClass::Empty => {
                assert!(boxes.is_empty(), "state {id:?} lost its boxes");
                continue;
            }
            ShapeClass::FullCube => table.shape(table.full_cube()).unwrap(),
            ShapeClass::OneBox(shape) | ShapeClass::Compound(shape) => table.shape(shape).unwrap(),
        };
        assert_eq!(
            matches!(class, ShapeClass::OneBox(_) | ShapeClass::FullCube),
            boxes.len() == 1
        );
        for bounds in &boxes {
            for axis in Axis::ALL {
                for face in [bounds[axis.index()], bounds[axis.index() + 3]] {
                    let lines = shape.lines(axis);
                    assert!(
                        lines.iter().any(|line| (line - face).abs() < 1.0e-7),
                        "state {id:?}: face {face} is not a line of {lines:?}"
                    );
                }
            }
        }
        let [xs, ys, zs] = Axis::ALL.map(|axis| shape.lines(axis));
        for (x, pair_x) in xs.windows(2).enumerate() {
            for (y, pair_y) in ys.windows(2).enumerate() {
                for (z, pair_z) in zs.windows(2).enumerate() {
                    let middle = [
                        (pair_x[0] + pair_x[1]) / 2.0,
                        (pair_y[0] + pair_y[1]) / 2.0,
                        (pair_z[0] + pair_z[1]) / 2.0,
                    ];
                    let inside = boxes.iter().any(|bounds| contains(bounds, middle));
                    assert_eq!(
                        shape.is_solid(x, y, z),
                        inside,
                        "state {id:?}, cell ({x}, {y}, {z})"
                    );
                }
            }
        }
    }
}

#[test]
fn friction_is_the_corpus_value_with_the_default_of_0_6f() {
    let table = table();
    assert_eq!(
        table.state(state("minecraft:stone")).motion.friction,
        0.6_f32
    );
    assert_eq!(table.state(BlockStateId::AIR).motion.friction, 0.6_f32);
    assert_eq!(
        table.state(state("minecraft:ice")).motion.friction,
        0.98_f32
    );
    assert_eq!(
        table.state(state("minecraft:blue_ice")).motion.friction,
        0.989_f32
    );
    assert_eq!(
        table.state(state("minecraft:slime_block")).motion.friction,
        0.8_f32
    );
}

#[test]
fn the_tags_and_names_set_their_flags_and_motion() {
    let table = table();
    let fence = table.state(state("minecraft:oak_fence"));
    assert!(fence.flags.contains(BlockFlags::FENCE | BlockFlags::LARGE));
    assert!(
        table
            .state(state("minecraft:cobblestone_wall"))
            .flags
            .contains(BlockFlags::WALL)
    );
    assert!(
        table
            .state(state("minecraft:oak_fence_gate"))
            .flags
            .contains(BlockFlags::FENCE_GATE)
    );
    assert!(
        table
            .state(state("minecraft:ladder"))
            .flags
            .contains(BlockFlags::CLIMBABLE)
    );
    let honey = table.state(state("minecraft:honey_block"));
    assert!(honey.flags.contains(BlockFlags::SUPPRESSES_BOUNCE));
    assert_eq!(
        (honey.motion.speed_factor, honey.motion.jump_factor),
        (0.4, 0.5)
    );
    assert_eq!(table.state(state("minecraft:red_bed")).motion.bounce, 0.75);
    assert_eq!(
        table.state(state("minecraft:slime_block")).motion.bounce,
        1.0
    );
    assert_eq!(
        table
            .state(state("minecraft:soul_sand"))
            .motion
            .speed_factor,
        0.4
    );
    let water = table.state(state("minecraft:water"));
    assert!(
        water
            .flags
            .contains(BlockFlags::FLUID | BlockFlags::OWN_SPEED_FACTOR)
    );
    assert!(
        table
            .state(state("minecraft:moving_piston"))
            .flags
            .contains(BlockFlags::MOVING_PISTON)
    );
    assert_eq!(
        table.state(state("minecraft:powder_snow")).class,
        ShapeClass::PowderSnow
    );
}

#[test]
fn rch_007_marks_exactly_the_blocks_with_an_inside_action() {
    let table = table();
    let marked = |name: &str| {
        table
            .state(state(name))
            .flags
            .contains(BlockFlags::INSIDE_ACTION)
    };
    for name in [
        "minecraft:wheat",
        "minecraft:pitcher_crop",
        "minecraft:water_cauldron",
        "minecraft:lava_cauldron",
        "minecraft:soul_fire",
        "minecraft:soul_campfire",
        "minecraft:cactus",
        "minecraft:open_eyeblossom",
        "minecraft:bubble_column",
        "minecraft:oak_pressure_plate",
        "minecraft:ladder",
    ] {
        assert!(marked(name), "{name} has an inside action");
    }
    for name in [
        "minecraft:pumpkin_stem",
        "minecraft:melon_stem",
        "minecraft:cauldron",
        "minecraft:stone",
    ] {
        assert!(!marked(name), "{name} has no inside action");
    }
}

#[test]
fn inp_021_marks_the_states_that_cause_suffocation() {
    let definitions = definitions();
    let table = table();
    let suffocates = |id: BlockStateId| table.state(id).flags.contains(BlockFlags::SUFFOCATES);
    for name in [
        "minecraft:stone",
        "minecraft:farmland",
        "minecraft:dirt_path",
        "minecraft:soul_sand",
        "minecraft:piston",
    ] {
        assert!(suffocates(state(name)), "{name} causes suffocation");
    }
    for name in [
        "minecraft:shulker_box",
        "minecraft:oak_leaves",
        "minecraft:glass",
        "minecraft:white_stained_glass",
        "minecraft:waxed_oxidized_copper_grate",
        "minecraft:mangrove_roots",
        "minecraft:stone_slab",
        "minecraft:air",
    ] {
        assert!(
            !suffocates(state(name)),
            "{name} does not cause suffocation"
        );
    }
    let piston = definitions.block("minecraft:piston").unwrap();
    for offset in 0..piston.state_count {
        let id = piston.state_at(offset).unwrap();
        let extended = piston.value_of(id, "extended").unwrap().to_string() == "true";
        assert_eq!(suffocates(id), !extended);
    }
}

#[test]
fn rch_008_gives_the_inside_shapes_of_the_table() {
    let table = table();
    let shape = |name: &str| table.state(state(name)).inside_shape;
    assert_eq!(shape("minecraft:stone"), InsideShape::FullCube);
    assert_eq!(shape("minecraft:powder_snow"), InsideShape::Collision);
    let InsideShape::Boxes(range) = shape("minecraft:lava_cauldron") else {
        panic!("a lava cauldron has boxes");
    };
    let top = table
        .inside_boxes(range)
        .iter()
        .map(|bounds| bounds.max.y)
        .fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(top, 1.0, "the cauldron walls reach the top");
    let InsideShape::Boxes(range) = shape("minecraft:end_portal") else {
        panic!("an end portal has a box");
    };
    let [portal] = table.inside_boxes(range) else {
        panic!("an end portal has one box");
    };
    assert_eq!((portal.min.y, portal.max.y), (6.0 / 16.0, 12.0 / 16.0));
}

#[test]
fn scaffolding_gives_the_bottom_slab_only_with_distance_and_bottom() {
    let definitions = definitions();
    let table = table();
    let block = definitions.block("minecraft:scaffolding").unwrap();
    for offset in 0..block.state_count {
        let id = block.state_at(offset).unwrap();
        let distance = block.value_of(id, "distance").unwrap().to_string();
        let bottom = block.value_of(id, "bottom").unwrap().to_string();
        let expected = distance != "0" && bottom == "true";
        assert_eq!(
            table.state(id).class,
            ShapeClass::Scaffolding { bottom: expected }
        );
    }
}

fn contains(bounds: &[f64; 6], point: [f64; 3]) -> bool {
    let [x0, y0, z0, x1, y1, z1] = *bounds;
    let [x, y, z] = point;
    x0 < x && x < x1 && y0 < y && y < y1 && z0 < z && z < z1
}

#[test]
fn corpus_fluid_states_cover_water_lava_waterlogged_and_bubble_columns() {
    let definitions = definitions();
    let table = table();

    let water_block = definitions.block("minecraft:water").unwrap();
    let water_src = table.state(water_block.state_at(0).unwrap()).fluid;
    assert_eq!(water_src.kind(), Some(FluidKind::Water));
    assert_eq!(water_src.level(), 8);
    assert!(water_src.is_source());
    assert_eq!(water_src.bubble_column(), None);

    let water_flow_1 = table.state(water_block.state_at(1).unwrap()).fluid;
    assert_eq!(water_flow_1.kind(), Some(FluidKind::Water));
    assert_eq!(water_flow_1.level(), 7);
    assert!(!water_flow_1.is_source());

    let water_falling = table.state(water_block.state_at(8).unwrap()).fluid;
    assert_eq!(water_falling.kind(), Some(FluidKind::Water));
    assert_eq!(water_falling.level(), 8);
    assert!(!water_falling.is_source());

    let lava_src = table.state(state("minecraft:lava")).fluid;
    assert_eq!(lava_src.kind(), Some(FluidKind::Lava));
    assert_eq!(lava_src.level(), 8);
    assert!(lava_src.is_source());

    let slab_block = definitions.block("minecraft:oak_slab").unwrap();
    let mut found_waterlogged_slab = false;
    let mut found_dry_slab = false;
    for offset in 0..slab_block.state_count {
        let id = slab_block.state_at(offset).unwrap();
        let waterlogged = slab_block.value_of(id, "waterlogged").unwrap().to_string() == "true";
        let fluid = table.state(id).fluid;
        if waterlogged {
            found_waterlogged_slab = true;
            assert_eq!(fluid.kind(), Some(FluidKind::Water));
            assert_eq!(fluid.level(), 8);
            assert!(fluid.is_source());
        } else {
            found_dry_slab = true;
            assert!(fluid.is_empty());
        }
    }
    assert!(found_waterlogged_slab && found_dry_slab);

    let bubble_block = definitions.block("minecraft:bubble_column").unwrap();
    let mut found_up = false;
    let mut found_drag = false;
    for offset in 0..bubble_block.state_count {
        let id = bubble_block.state_at(offset).unwrap();
        let drag = bubble_block.value_of(id, "drag").unwrap().to_string() == "true";
        let fluid = table.state(id).fluid;
        assert_eq!(fluid.kind(), Some(FluidKind::Water));
        assert_eq!(fluid.level(), 8);
        assert!(fluid.is_source());
        if drag {
            found_drag = true;
            assert_eq!(fluid.bubble_column(), Some(BubbleColumnKind::DragDown));
        } else {
            found_up = true;
            assert_eq!(fluid.bubble_column(), Some(BubbleColumnKind::Up));
        }
    }
    assert!(found_up && found_drag);
}
