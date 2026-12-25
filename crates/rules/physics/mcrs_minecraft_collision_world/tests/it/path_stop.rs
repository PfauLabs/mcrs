use glam::DVec3;
use mcrs_minecraft_collision_shape::Axis;
use mcrs_minecraft_collision_world::{BlockHit, PathStop, path_stop};
use mcrs_minecraft_physics_fixtures::{TestBlocks, TestWorld};
use mcrs_voxel::BlockPos;

#[test]
fn a_path_stops_at_the_first_collider_or_at_an_unloaded_chunk() {
    let blocks = TestBlocks::new();
    let mut world = TestWorld::new();
    world.set(BlockPos::new(5, 0, 0), blocks.bottom_slab);
    world.set(BlockPos::new(8, 0, 0), blocks.stone);
    world.unload_chunk(-1, 0);
    let stop = |from: DVec3, to: DVec3| path_stop(&world, &blocks.table, from, to);
    let hit = |block, point, axis| {
        Some(PathStop::Block(BlockHit {
            block,
            point,
            axis: Some(axis),
        }))
    };
    let start = DVec3::new(1.0, 0.75, 0.5);
    assert_eq!(
        stop(start, start + DVec3::X * 64.0),
        hit(BlockPos::new(8, 0, 0), DVec3::new(8.0, 0.75, 0.5), Axis::X),
        "over the slab"
    );
    assert_eq!(
        stop(DVec3::new(5.5, 40.5, 0.5), DVec3::new(5.5, -39.5, 0.5)),
        hit(BlockPos::new(5, 0, 0), DVec3::new(5.5, 0.5, 0.5), Axis::Y),
        "the top of the slab"
    );
    assert_eq!(
        stop(start, start + DVec3::X * 6.0),
        None,
        "short of the stone"
    );
    assert_eq!(
        stop(start, start - DVec3::X * 4.0),
        Some(PathStop::Unloaded(DVec3::new(0.0, 0.75, 0.5))),
        "an unloaded chunk"
    );
    let inside = DVec3::new(8.5, 0.5, 0.5);
    assert_eq!(
        stop(inside, inside + DVec3::X),
        Some(PathStop::Block(BlockHit {
            block: BlockPos::new(8, 0, 0),
            point: inside,
            axis: None,
        })),
        "a start inside a block"
    );
}

#[test]
fn a_path_that_starts_on_a_face_stops_only_when_it_enters_the_block() {
    let blocks = TestBlocks::new();
    let mut world = TestWorld::new();
    let slab = BlockPos::new(5, 0, 0);
    let stone = BlockPos::new(8, 0, 0);
    world.set(slab, blocks.bottom_slab);
    world.set(stone, blocks.stone);
    for (start, into, block, axis) in [
        (DVec3::new(8.0, 0.5, 0.5), DVec3::X, stone, Axis::X),
        (DVec3::new(9.0, 0.5, 0.5), DVec3::NEG_X, stone, Axis::X),
        (DVec3::new(8.5, 0.5, 0.0), DVec3::Z, stone, Axis::Z),
        (DVec3::new(5.5, 0.5, 0.5), DVec3::NEG_Y, slab, Axis::Y),
    ] {
        let stop = |to| path_stop(&world, &blocks.table, start, to);
        let entered = PathStop::Block(BlockHit {
            block,
            point: start,
            axis: Some(axis),
        });
        assert_eq!(stop(start + into * 0.4), Some(entered), "into {start}");
        assert_eq!(stop(start - into * 0.4), None, "away from {start}");
    }
}

#[test]
fn a_path_stops_exactly_on_the_face_of_a_block() {
    let blocks = TestBlocks::new();
    let mut world = TestWorld::new();
    world.fill(
        BlockPos::new(8, -4, -4),
        BlockPos::new(8, 4, 4),
        blocks.stone,
    );
    for step in 1..200 {
        let from = DVec3::new(f64::from(step) * 0.037, 0.3, 0.3);
        let to = from + DVec3::new(9.1, 0.7, 0.9);
        let Some(PathStop::Block(hit)) = path_stop(&world, &blocks.table, from, to) else {
            panic!("the wall stops the path from {from}");
        };
        assert_eq!(hit.point.x, 8.0, "from {from}");
    }
}

#[test]
fn a_path_outside_the_numbers_of_the_world_has_no_stop() {
    let blocks = TestBlocks::new();
    let mut world = TestWorld::new();
    world.set(BlockPos::new(0, 0, 0), blocks.stone);
    let middle = DVec3::splat(0.5);
    let far = DVec3::new(1.5E9, 1.5E9, 0.5);
    for (from, to) in [
        (DVec3::NAN, middle),
        (middle, DVec3::NAN),
        (middle, DVec3::INFINITY),
        (far - DVec3::X, -far),
    ] {
        let start = std::panic::catch_unwind(|| path_stop(&world, &blocks.table, from, to));
        assert_eq!(start.ok(), Some(None), "{from} to {to}");
    }
}
