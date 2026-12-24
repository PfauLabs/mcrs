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
