use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_voxel::BlockPos;

#[derive(Clone, Debug)]
pub struct CompiledFillLayer {
    pub height: i32,
    pub state: VoxelId,
}

pub fn place_fill_layer<W: WorldGenVolume>(
    cfg: &CompiledFillLayer,
    site: &mut Site<'_, W>,
    at: BlockPos,
) -> bool {
    let y = site.volume.extent().min_y + cfg.height;
    for dx in 0..16 {
        for dz in 0..16 {
            let pos = BlockPos::new(at.x + dx, y, at.z + dz);
            if site.is_air(pos) {
                site.set(pos, cfg.state);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;
    use mcrs_minecraft_worldgen_feature::placer::{DeniedAccesses, WorldStates, mask_of};
    use mcrs_minecraft_worldgen_fixtures::BoxRegion;

    const AIR: VoxelId = VoxelId(0);
    const STONE: VoxelId = VoxelId(1);
    const SNOW: VoxelId = VoxelId(2);

    fn volume() -> BoxRegion {
        let mut volume = BoxRegion::new(BlockPos::new(0, -64, 0), BlockPos::new(31, -50, 31), AIR);
        volume.world = WorldStates {
            air_states: mask_of([AIR]),
            ..WorldStates::default()
        };
        volume
    }

    fn place(cfg: &CompiledFillLayer, volume: &mut BoxRegion, at: BlockPos) -> bool {
        let states = volume.world.clone();
        let mut denied = DeniedAccesses::default();
        let mut rng = WorldgenRandom::new(0);
        place_fill_layer(
            cfg,
            &mut Site {
                volume,
                states: &states,
                denied: &mut denied,
                rng: &mut rng,
            },
            at,
        )
    }

    #[test]
    fn it_fills_one_chunk_square_at_one_height_and_only_over_air() {
        let mut volume = volume();
        volume.seed(BlockPos::new(3, -60, 4), STONE);

        let cfg = CompiledFillLayer {
            height: 4,
            state: SNOW,
        };
        assert!(place(&cfg, &mut volume, BlockPos::new(0, 0, 0)));

        assert_eq!(volume.voxel_in_area(BlockPos::new(0, -60, 0)), SNOW);
        assert_eq!(volume.voxel_in_area(BlockPos::new(15, -60, 15)), SNOW);
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(3, -60, 4)),
            STONE,
            "a filled cell is left alone"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(16, -60, 0)),
            AIR,
            "the square stops at sixteen"
        );
        assert_eq!(
            volume.voxel_in_area(BlockPos::new(0, -59, 0)),
            AIR,
            "one height, not a column"
        );
    }

    #[test]
    fn the_height_counts_from_the_window_floor() {
        let mut volume = volume();
        let cfg = CompiledFillLayer {
            height: 0,
            state: SNOW,
        };
        place(&cfg, &mut volume, BlockPos::new(0, 0, 0));
        assert_eq!(volume.voxel_in_area(BlockPos::new(0, -64, 0)), SNOW);
    }
}
