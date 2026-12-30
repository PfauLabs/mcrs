use mcrs_minecraft_worldgen_density_router::NoiseRouter;
use mcrs_voxel::BlockPos;

#[must_use]
pub fn climate_position(_: &NoiseRouter) -> BlockPos {
    BlockPos::new(0, 0, 0)
}
