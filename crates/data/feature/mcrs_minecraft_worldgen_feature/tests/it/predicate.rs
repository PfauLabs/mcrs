use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, Predicate, Site};
use mcrs_minecraft_worldgen_fixtures::BoxRegion;
use mcrs_voxel::BlockPos;

#[test]
fn below_heightmap_is_true_under_the_height_and_false_at_it() {
    let mut volume = BoxRegion::new(BlockPos::new(0, 60, 0), BlockPos::new(0, 70, 0), VoxelId(0))
        .floor(64, VoxelId(1))
        .with_height(|_, _, _, _| 65);
    let predicate = Predicate::BelowHeightmap(HeightmapName::MotionBlocking);
    let world = volume.world.clone();
    let mut denied = DeniedAccesses::default();
    let mut rng = WorldgenRandom::new(0);
    let mut site = Site {
        volume: &mut volume,
        states: &world,
        denied: &mut denied,
        rng: &mut rng,
    };
    assert!(predicate.test(&mut site, BlockPos::new(0, 64, 0)));
    assert!(!predicate.test(&mut site, BlockPos::new(0, 65, 0)));
    assert!(!predicate.test(&mut site, BlockPos::new(0, 66, 0)));
}
